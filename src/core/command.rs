use std::process::Stdio;

use tokio::process::Command;

use crate::defaults_css::{NC, YELLOW};
use crate::error::CvError;

pub fn shell_escape(value: &str) -> String {
    let is_safe = !value.is_empty()
        && value.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '_' | '.' | '/' | ':' | '@' | '=' | '+' | '-')
        });
    if is_safe {
        value.to_string()
    } else {
        format!("'{}'", value.replace('\'', "'\\''"))
    }
}

pub fn format_command(parts: &[String]) -> String {
    parts
        .iter()
        .map(|s| shell_escape(s))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn short_stderr(stderr: &str, max_lines: usize, max_chars: usize) -> String {
    let trimmed = stderr.trim();
    if trimmed.is_empty() {
        return "(empty stderr)".to_string();
    }
    let lines = trimmed
        .lines()
        .take(max_lines)
        .collect::<Vec<_>>()
        .join("\n");
    if lines.chars().count() <= max_chars {
        lines
    } else {
        let truncated: String = lines.chars().take(max_chars).collect();
        format!("{truncated}...")
    }
}

pub async fn run_command(
    parts: &[String],
    dry_run: bool,
    capture_stdout: bool,
) -> Result<String, CvError> {
    let formatted = format_command(parts);
    if dry_run {
        println!("{YELLOW}[dry-run]{NC} {formatted}");
        return Ok(String::new());
    }
    println!("{YELLOW}[run]{NC} {formatted}");

    let mut cmd = Command::new(&parts[0]);
    cmd.args(&parts[1..])
        .stdin(Stdio::null())
        .stdout(if capture_stdout {
            Stdio::piped()
        } else {
            Stdio::inherit()
        })
        .stderr(Stdio::piped());

    let output = cmd
        .output()
        .await
        .map_err(|e| CvError::command(&formatted, e.to_string(), 1))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let code = output.status.code().unwrap_or(1);
        return Err(CvError::command(
            formatted,
            short_stderr(&stderr, 8, 700),
            code,
        ));
    }

    if capture_stdout {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Ok(String::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_escape_handles_spaces_and_quotes() {
        assert_eq!(shell_escape("pandoc"), "pandoc");
        assert_eq!(shell_escape("my file.md"), "'my file.md'");
        assert_eq!(shell_escape("it's"), "'it'\\''s'");
    }

    #[test]
    fn short_stderr_truncates_output() {
        assert_eq!(short_stderr("   ", 8, 700), "(empty stderr)");
        let many = (1..=10)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(short_stderr(&many, 2, 700), "line 1\nline 2");
        assert_eq!(short_stderr("abcdefghij", 8, 4), "abcd...");
    }
}
