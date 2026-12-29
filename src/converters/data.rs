use std::io::Cursor;

use serde_json::{Map, Value};

use crate::converters::ConvertContext;
use crate::error::CvError;

pub async fn run_data_convert(
    input: &str,
    output: &str,
    in_fmt: &str,
    out_fmt: &str,
    ctx: &ConvertContext,
) -> Result<(), CvError> {
    if ctx.dry_run {
        println!("[dry-run] (pure-rust) convert {in_fmt} -> {out_fmt}: {input} -> {output}");
        return Ok(());
    }

    let raw = tokio::fs::read_to_string(input).await?;
    let value = parse_value(&raw, in_fmt)?;
    let encoded = serialize_value(&value, out_fmt)?;
    tokio::fs::write(output, encoded).await?;
    Ok(())
}

fn parse_value(raw: &str, fmt: &str) -> Result<Value, CvError> {
    match fmt {
        "json" => serde_json::from_str(raw).map_err(|e| CvError::cli(format!("JSON parse error: {e}"))),
        "yaml" => serde_yaml_ng::from_str(raw).map_err(|e| CvError::cli(format!("YAML parse error: {e}"))),
        "toml" => toml::from_str(raw).map_err(|e| CvError::cli(format!("TOML parse error: {e}"))),
        "xml" => quick_xml::de::from_str(raw).map_err(|e| CvError::cli(format!("XML parse error: {e}"))),
        "csv" => parse_csv(raw),
        _ => Err(CvError::cli(format!("Unsupported data input format: {fmt}"))),
    }
}

fn serialize_value(value: &Value, fmt: &str) -> Result<String, CvError> {
    match fmt {
        "json" => serde_json::to_string_pretty(value)
            .map(|s| format!("{s}\n"))
            .map_err(|e| CvError::cli(format!("JSON serialize error: {e}"))),
        "yaml" => serde_yaml_ng::to_string(value)
            .map_err(|e| CvError::cli(format!("YAML serialize error: {e}"))),
        "toml" => toml::to_string_pretty(value)
            .map_err(|e| CvError::cli(format!("TOML serialize error: {e}"))),
        "xml" => quick_xml::se::to_string_with_root("root", value)
            .map(|s| format!("{s}\n"))
            .map_err(|e| CvError::cli(format!("XML serialize error: {e}"))),
        "csv" => serialize_csv(value),
        _ => Err(CvError::cli(format!("Unsupported data output format: {fmt}"))),
    }
}

fn parse_csv(raw: &str) -> Result<Value, CvError> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(true)
        .from_reader(Cursor::new(raw.as_bytes()));
    let headers = reader
        .headers()
        .map_err(|e| CvError::cli(format!("CSV header error: {e}")))?
        .clone();
    let mut rows = Vec::new();
    for result in reader.records() {
        let record = result.map_err(|e| CvError::cli(format!("CSV record error: {e}")))?;
        let mut obj = Map::new();
        for (i, field) in record.iter().enumerate() {
            let key = headers.get(i).unwrap_or("").to_string();
            obj.insert(key, Value::String(field.to_string()));
        }
        rows.push(Value::Object(obj));
    }
    Ok(Value::Array(rows))
}

fn value_to_cell(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn serialize_csv(value: &Value) -> Result<String, CvError> {
    let rows: Vec<&Map<String, Value>> = match value {
        Value::Array(items) => items.iter().filter_map(Value::as_object).collect(),
        Value::Object(map) => vec![map],
        _ => {
            return Err(CvError::cli(
                "CSV output requires a JSON/YAML/TOML object or array of objects.",
            ));
        }
    };
    if rows.is_empty() {
        return Ok(String::new());
    }

    let mut headers: Vec<String> = Vec::new();
    for row in &rows {
        for key in row.keys() {
            if !headers.contains(key) {
                headers.push(key.clone());
            }
        }
    }

    let mut wtr = csv::Writer::from_writer(Vec::new());
    wtr.write_record(&headers)
        .map_err(|e| CvError::cli(format!("CSV write error: {e}")))?;
    for row in &rows {
        let record: Vec<String> = headers
            .iter()
            .map(|h| row.get(h).map(value_to_cell).unwrap_or_default())
            .collect();
        wtr.write_record(&record)
            .map_err(|e| CvError::cli(format!("CSV write error: {e}")))?;
    }
    let bytes = wtr
        .into_inner()
        .map_err(|e| CvError::cli(format!("CSV flush error: {e}")))?;
    String::from_utf8(bytes).map_err(|e| CvError::cli(format!("CSV UTF-8 error: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_json_yaml_toml_csv_roundtrip() {
        let json = r#"[{"name":"alice","age":30},{"name":"bob","age":25}]"#;
        let val = parse_value(json, "json").unwrap();
        let yaml = serialize_value(&val, "yaml").unwrap();
        assert!(yaml.contains("alice"));
        let csv = serialize_value(&val, "csv").unwrap();
        assert!(csv.contains("name,age"));
        assert!(csv.contains("alice,30"));
        let from_csv = parse_value(&csv, "csv").unwrap();
        assert_eq!(from_csv.as_array().unwrap().len(), 2);

        let toml_src = "title = \"hello\"\ncount = 42\n";
        let tv = parse_value(toml_src, "toml").unwrap();
        let out_toml = serialize_value(&tv, "toml").unwrap();
        assert!(out_toml.contains("title = \"hello\""));
    }
}
