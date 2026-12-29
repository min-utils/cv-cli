use crate::converters::ConvertContext;
use crate::error::CvError;

pub async fn run_html_to_md(
    input: &str,
    output: &str,
    ctx: &ConvertContext,
) -> Result<(), CvError> {
    if ctx.dry_run {
        println!("[dry-run] (pure-rust) htmd html -> md: {input} -> {output}");
        return Ok(());
    }

    let html = tokio::fs::read_to_string(input).await?;
    let markdown = htmd::convert(&html)
        .map_err(|e| CvError::cli(format!("HTML to Markdown conversion failed: {e}")))?;
    tokio::fs::write(output, markdown).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn converts_basic_html_to_markdown() {
        let md = htmd::convert("<h1>Hello</h1><p>World <b>bold</b></p>").unwrap();
        assert!(md.contains("# Hello"));
        assert!(md.contains("**bold**"));
    }
}
