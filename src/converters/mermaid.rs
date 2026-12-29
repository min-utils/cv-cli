use base64::Engine;
use regex::Regex;
use serde_json::json;

use crate::core::command::run_command;
use crate::error::CvError;

pub fn has_mermaid_blocks(content: &str) -> bool {
    let re = Regex::new(r"(?im)^\s*```\s*mermaid\s*$").unwrap();
    re.is_match(content)
}

pub async fn try_preprocess_mermaid(content: &str, dry_run: bool) -> Result<String, CvError> {
    if !has_mermaid_blocks(content) || dry_run {
        return Ok(content.to_string());
    }

    if which::which("mmdr").is_err() {
        eprintln!("mmdr not found on PATH; skipping mermaid preprocessing");
        return Ok(content.to_string());
    }

    let tmp_dir = tempfile::Builder::new().prefix("cv-mermaid-").tempdir()?;
    let config_path = tmp_dir.path().join("mmdr-config.json");
    let mmd_path = tmp_dir.path().join("diagram.mmd");
    let img_path = tmp_dir.path().join("diagram.png");

    let cfg = json!({
        "themeVariables": {
            "backgroundColor": "white"
        }
    });
    tokio::fs::write(&config_path, serde_json::to_string_pretty(&cfg).unwrap_or_default()).await?;

    let re = Regex::new(r"(?m)```\s*mermaid\s*\n([\s\S]*?)```").unwrap();
    let mut result = String::with_capacity(content.len());
    let mut last_end = 0;

    for caps in re.captures_iter(content) {
        let full = caps.get(0).unwrap();
        let code = caps.get(1).unwrap().as_str().trim();
        result.push_str(&content[last_end..full.start()]);

        tokio::fs::write(&mmd_path, code).await?;
        let args = vec![
            "mmdr".to_string(),
            "-i".to_string(),
            mmd_path.to_string_lossy().into_owned(),
            "-o".to_string(),
            img_path.to_string_lossy().into_owned(),
            "-e".to_string(),
            "png".to_string(),
            "-t".to_string(),
            "default".to_string(),
            "-w".to_string(),
            "1200".to_string(),
            "-H".to_string(),
            "800".to_string(),
            "-c".to_string(),
            config_path.to_string_lossy().into_owned(),
        ];
        run_command(&args, false, false).await?;

        let img_bytes = tokio::fs::read(&img_path).await?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(img_bytes);
        result.push_str(&format!("![](data:image/png;base64,{b64})"));
        last_end = full.end();
    }

    result.push_str(&content[last_end..]);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_mermaid_fences() {
        assert!(has_mermaid_blocks("text\n```mermaid\ngraph TD\nA-->B\n```"));
        assert!(!has_mermaid_blocks("```rust\nfn main() {}\n```"));
    }
}
