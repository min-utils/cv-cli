use calamine::{open_workbook_auto, Data, Reader};

use crate::converters::ConvertContext;
use crate::error::CvError;

pub async fn run_spreadsheet_to_csv(
    input: &str,
    output: &str,
    ctx: &ConvertContext,
) -> Result<(), CvError> {
    if ctx.dry_run {
        println!("[dry-run] (pure-rust) calamine spreadsheet -> csv: {input} -> {output}");
        return Ok(());
    }

    let input_path = input.to_string();
    let output_path = output.to_string();
    tokio::task::spawn_blocking(move || convert_sync(&input_path, &output_path))
        .await
        .map_err(|e| CvError::cli(format!("Spreadsheet task failed: {e}")))?
}

fn cell_to_string(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.clone(),
        Data::Float(f) => {
            if f.fract() == 0.0 && f.abs() < 1e15 {
                format!("{:.0}", f)
            } else {
                f.to_string()
            }
        }
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => dt.to_string(),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Error(e) => format!("{e:?}"),
    }
}

fn convert_sync(input: &str, output: &str) -> Result<(), CvError> {
    let mut workbook = open_workbook_auto(input)
        .map_err(|e| CvError::cli(format!("Failed to open spreadsheet '{input}': {e}")))?;

    let first_sheet = workbook
        .sheet_names()
        .first()
        .cloned()
        .ok_or_else(|| CvError::cli(format!("Spreadsheet '{input}' has no sheets.")))?;

    let range = workbook
        .worksheet_range(&first_sheet)
        .map_err(|e| CvError::cli(format!("Failed to read sheet '{first_sheet}': {e}")))?;

    let mut wtr = csv::Writer::from_path(output)
        .map_err(|e| CvError::cli(format!("Failed to create CSV '{output}': {e}")))?;

    for row in range.rows() {
        let record: Vec<String> = row.iter().map(cell_to_string).collect();
        wtr.write_record(&record)
            .map_err(|e| CvError::cli(format!("Failed to write CSV row: {e}")))?;
    }
    wtr.flush()
        .map_err(|e| CvError::cli(format!("Failed to flush CSV '{output}': {e}")))?;
    Ok(())
}
