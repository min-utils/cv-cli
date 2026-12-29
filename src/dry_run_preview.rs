use std::path::Path;

use crate::defaults_css::{BLUE, NC};

const MAX_DIR_ENTRIES: usize = 20;

fn strip_ext_case_insensitive<'a>(path: &'a str, ext: &str) -> &'a str {
    let suffix = format!(".{ext}");
    if path.to_ascii_lowercase().ends_with(&suffix) {
        &path[..path.len() - suffix.len()]
    } else {
        path
    }
}

pub fn format_dry_run_preview(
    route: &str,
    input: &str,
    output: &str,
    extract_media: Option<&str>,
) -> String {
    let mut lines = Vec::new();
    lines.push(format!("{BLUE}[dry-run preview]{NC}"));

    let input_path = Path::new(input);
    lines.push("Input:".to_string());
    if input_path.is_dir() {
        lines.push(format!("  {input}/"));
        if let Ok(read_dir) = std::fs::read_dir(input_path) {
            let mut entries: Vec<String> = read_dir
                .flatten()
                .map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    if e.path().is_dir() {
                        format!("{name}/")
                    } else {
                        name
                    }
                })
                .collect();
            entries.sort();
            let total = entries.len();
            let shown = total.min(MAX_DIR_ENTRIES);
            for (idx, name) in entries.into_iter().take(shown).enumerate() {
                let branch = if idx + 1 == shown && total == shown {
                    "└──"
                } else {
                    "├──"
                };
                lines.push(format!("  {branch} {name}"));
            }
            if total > shown {
                lines.push(format!("  └── ... (+{} more)", total - shown));
            }
        }
    } else {
        lines.push(format!("  └── {input}"));
    }

    lines.push("Planned output:".to_string());
    let out_parent = Path::new(output)
        .parent()
        .and_then(|p| p.to_str())
        .filter(|s| !s.is_empty());
    let out_dir_label = out_parent.unwrap_or(".");
    lines.push(format!("  {out_dir_label}/"));

    let mut planned: Vec<String> = Vec::new();
    match route {
        "pdf:png" | "pdf:jpg" | "pdf:webp" => {
            let ext = route.split_once(':').map(|(_, d)| d).unwrap_or("png");
            let file_name = Path::new(output)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(output);
            let prefix = strip_ext_case_insensitive(file_name, ext);
            planned.push(format!("{prefix}-1.{ext} [planned]"));
            planned.push(format!("{prefix}-2.{ext} [planned]"));
            planned.push(format!("{prefix}-N.{ext} [planned, one per page]"));
        }
        "doc:md" | "epub:md" => {
            let file_name = Path::new(output)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(output);
            let stem = strip_ext_case_insensitive(file_name, "md");
            planned.push(format!("{file_name} [planned]"));
            planned.push(format!("{stem}_media/ [planned]"));
        }
        _ => {
            let file_name = Path::new(output)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(output);
            planned.push(format!("{file_name} [planned]"));
        }
    }

    if let Some(media_dir) = extract_media {
        let dir_label = media_dir.trim_end_matches('/');
        planned.push(format!("{dir_label}/ [planned, extracted media]"));
    }

    let len = planned.len();
    for (idx, item) in planned.into_iter().enumerate() {
        let branch = if idx + 1 == len { "└──" } else { "├──" };
        lines.push(format!("  {branch} {item}"));
    }

    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_shows_multipage_pattern_for_pdf_to_images() {
        let out = format_dry_run_preview("pdf:png", "doc.pdf", "out/page.png", None);
        assert!(out.contains("out/"));
        assert!(out.contains("page-1.png [planned]"));
        assert!(out.contains("page-2.png [planned]"));
        assert!(out.contains("page-N.png [planned, one per page]"));
    }

    #[test]
    fn preview_includes_media_dir_for_doc_to_md() {
        let out = format_dry_run_preview("doc:md", "report.doc", "notes/report.md", None);
        assert!(out.contains("notes/"));
        assert!(out.contains("report.md [planned]"));
        assert!(out.contains("report_media/ [planned]"));
    }

    #[test]
    fn preview_includes_extract_media_when_specified() {
        let out = format_dry_run_preview("docx:md", "a.docx", "out/a.md", Some("assets/img"));
        assert!(out.contains("assets/img/ [planned, extracted media]"));
    }
}
