use std::collections::BTreeSet;
use std::path::Path;

use crate::converters::data::run_data_convert;
use crate::converters::document::{
    epub_to_md, epub_to_pdf, md_to_epub, md_to_html, md_to_pdf, run_pdf_to_webp,
};
use crate::converters::html::run_html_to_md;
use crate::converters::image::{is_pure_rust_image_route, run_image_convert};
use crate::converters::spreadsheet::run_spreadsheet_to_csv;
use crate::converters::{
    run_ffmpeg, run_libreoffice, run_mhtml_to_image, run_pandoc, run_pdftoppm,
    sanitize_image_paths, strip_ext, ConvertContext,
};
use crate::error::CvError;

const IMAGE_BIDIR: &[&str] = &["png", "jpg", "webp", "avif", "bmp", "tiff", "heic", "icns"];
const IMAGE_SVG_OUT: &[&str] = &["png", "jpg", "webp", "avif"];
const VIDEO_FMTS: &[&str] = &["mp4", "mkv", "mov", "avi", "webm", "flv"];
const AUDIO_FMTS: &[&str] = &["mp3", "wav", "flac", "m4a", "ogg"];
const DATA_FMTS: &[&str] = &["json", "yaml", "toml", "xml", "csv"];
const OFFICE_WORD: &[&str] = &["doc", "docx", "odt"];
const OFFICE_SHEET: &[&str] = &["xls", "xlsx", "ods"];
const OFFICE_SLIDE: &[&str] = &["ppt", "pptx", "odp"];

const EXPLICIT_ROUTES: &[&str] = &[
    "dir:epub", "doc:md", "docx:epub", "docx:html", "docx:md", "docx:txt", "epub:docx",
    "epub:html", "epub:md", "epub:pdf", "epub:txt", "html:md", "html:txt", "md:doc", "md:docx",
    "md:epub", "md:html", "md:pdf", "md:rst", "md:txt", "mhtml:jpg", "mhtml:png", "mhtml:webp",
    "pdf:jpg", "pdf:png", "pdf:webp", "rst:md", "txt:md",
];

pub fn normalize_ext(ext: &str) -> &str {
    match ext {
        "jpeg" => "jpg",
        "markdown" => "md",
        "yml" => "yaml",
        "htm" => "html",
        "tif" => "tiff",
        _ => ext,
    }
}

fn is_pair_in(src: &str, dst: &str, list: &[&str]) -> bool {
    src != dst && list.contains(&src) && list.contains(&dst)
}

fn push_pairs(set: &mut BTreeSet<String>, list: &[&str]) {
    for &src in list {
        for &dst in list {
            if src != dst {
                set.insert(format!("{src}:{dst}"));
            }
        }
    }
}

pub fn supported_routes() -> Vec<String> {
    let mut set = BTreeSet::new();
    push_pairs(&mut set, IMAGE_BIDIR);
    for &dst in IMAGE_SVG_OUT {
        set.insert(format!("svg:{dst}"));
    }
    push_pairs(&mut set, VIDEO_FMTS);
    push_pairs(&mut set, AUDIO_FMTS);
    for &v in VIDEO_FMTS {
        for &a in AUDIO_FMTS {
            set.insert(format!("{v}:{a}"));
        }
        set.insert(format!("{v}:gif"));
        set.insert(format!("gif:{v}"));
    }
    push_pairs(&mut set, DATA_FMTS);
    for group in [OFFICE_WORD, OFFICE_SHEET, OFFICE_SLIDE] {
        push_pairs(&mut set, group);
        for &fmt in group {
            set.insert(format!("{fmt}:pdf"));
        }
    }
    for &fmt in OFFICE_SHEET {
        set.insert(format!("{fmt}:csv"));
    }
    for &r in EXPLICIT_ROUTES {
        set.insert(r.to_string());
    }
    set.into_iter().collect()
}

pub fn is_supported(route: &str) -> bool {
    supported_routes().iter().any(|r| r == route)
}

pub fn supported_outputs_for(in_ext: &str) -> Vec<String> {
    let prefix = format!("{in_ext}:");
    supported_routes()
        .into_iter()
        .filter_map(|r| r.strip_prefix(&prefix).map(String::from))
        .collect()
}

pub fn required_tool(route: &str) -> Option<&'static str> {
    let (src, dst) = route.split_once(':')?;
    if src == dst {
        return None;
    }
    if is_pair_in(src, dst, IMAGE_BIDIR) || (src == "svg" && IMAGE_SVG_OUT.contains(&dst)) {
        return if is_pure_rust_image_route(src, dst) {
            None
        } else {
            Some("magick")
        };
    }
    if is_pair_in(src, dst, VIDEO_FMTS)
        || is_pair_in(src, dst, AUDIO_FMTS)
        || (VIDEO_FMTS.contains(&src) && AUDIO_FMTS.contains(&dst))
        || (VIDEO_FMTS.contains(&src) && dst == "gif")
        || (src == "gif" && VIDEO_FMTS.contains(&dst))
    {
        return Some("ffmpeg");
    }
    if is_pair_in(src, dst, DATA_FMTS) {
        return None;
    }
    if matches!(route, "xlsx:csv" | "xls:csv" | "ods:csv") {
        return None;
    }
    for group in [OFFICE_WORD, OFFICE_SHEET, OFFICE_SLIDE] {
        if is_pair_in(src, dst, group) || (group.contains(&src) && dst == "pdf") {
            return Some("soffice");
        }
    }
    match route {
        "mhtml:png" | "mhtml:jpg" | "mhtml:webp" => Some("chromium"),
        "html:md" => None,
        "pdf:png" | "pdf:jpg" | "pdf:webp" => Some("pdftoppm"),
        "dir:epub" | "doc:md" | "docx:epub" | "docx:html" | "docx:md" | "docx:txt"
        | "epub:docx" | "epub:html" | "epub:md" | "epub:pdf" | "epub:txt" | "html:txt"
        | "md:doc" | "md:docx" | "md:epub" | "md:html" | "md:pdf" | "md:rst" | "md:txt"
        | "rst:md" | "txt:md" => Some("pandoc"),
        _ => None,
    }
}

pub async fn dispatch(
    route: &str,
    input: &str,
    output: &str,
    ctx: &mut ConvertContext,
) -> Result<(), CvError> {
    let (src, dst) = route
        .split_once(':')
        .ok_or_else(|| CvError::cli(format!("Unsupported conversion: {route}")))?;
    if src == dst {
        return Err(CvError::cli(format!("Unsupported conversion: {route}")));
    }
    if is_pair_in(src, dst, IMAGE_BIDIR) || (src == "svg" && IMAGE_SVG_OUT.contains(&dst)) {
        return run_image_convert(input, output, src, dst, ctx).await;
    }
    if is_pair_in(src, dst, VIDEO_FMTS) {
        let args = if dst == "webm" {
            &["-c:v", "libvpx-vp9", "-c:a", "libopus"][..]
        } else {
            &["-c:v", "libx264", "-c:a", "aac"][..]
        };
        return run_ffmpeg(input, output, args, ctx).await;
    }
    if is_pair_in(src, dst, AUDIO_FMTS)
        || (VIDEO_FMTS.contains(&src) && AUDIO_FMTS.contains(&dst))
    {
        let args = if dst == "mp3" {
            &["-vn", "-b:a", "192k"][..]
        } else {
            &["-vn"][..]
        };
        return run_ffmpeg(input, output, args, ctx).await;
    }
    if VIDEO_FMTS.contains(&src) && dst == "gif" {
        return run_ffmpeg(input, output, &[], ctx).await;
    }
    if src == "gif" && VIDEO_FMTS.contains(&dst) {
        return run_ffmpeg(
            input,
            output,
            &["-movflags", "+faststart", "-pix_fmt", "yuv420p"],
            ctx,
        )
        .await;
    }
    if is_pair_in(src, dst, DATA_FMTS) {
        return run_data_convert(input, output, src, dst, ctx).await;
    }
    if matches!(route, "xlsx:csv" | "xls:csv" | "ods:csv") {
        return run_spreadsheet_to_csv(input, output, ctx).await;
    }
    for group in [OFFICE_WORD, OFFICE_SHEET, OFFICE_SLIDE] {
        if is_pair_in(src, dst, group) || (group.contains(&src) && dst == "pdf") {
            return run_libreoffice(input, output, dst, ctx).await;
        }
    }

    match route {
        "mhtml:png" => run_mhtml_to_image(input, output, "png", ctx).await,
        "mhtml:jpg" => run_mhtml_to_image(input, output, "jpg", ctx).await,
        "mhtml:webp" => run_mhtml_to_image(input, output, "webp", ctx).await,
        "md:pdf" => md_to_pdf(input, output, ctx).await,
        "md:docx" | "docx:md" | "txt:md" => run_pandoc(input, output, None, None, &[], ctx).await,
        "md:rst" => run_pandoc(input, output, Some("markdown"), Some("rst"), &[], ctx).await,
        "rst:md" => run_pandoc(input, output, Some("rst"), Some("markdown"), &[], ctx).await,
        "md:txt" => run_pandoc(input, output, Some("markdown"), Some("plain"), &[], ctx).await,
        "html:txt" => run_pandoc(input, output, Some("html"), Some("plain"), &[], ctx).await,
        "doc:md" => {
            let stem = Path::new(input)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("doc");
            let (_td, docx_path) = if ctx.dry_run {
                (None, std::env::temp_dir().join(format!("cv-doc-{stem}.docx")))
            } else {
                let td = tempfile::Builder::new().prefix("cv-doc-").tempdir()?;
                let p = td.path().join(format!("{stem}.docx"));
                (Some(td), p)
            };
            let docx_str = docx_path.to_string_lossy().into_owned();
            run_libreoffice(input, &docx_str, "docx", ctx).await?;
            run_pandoc(&docx_str, output, None, None, &[], ctx).await?;
            let media_dir = format!("{}_media/", strip_ext(output));
            sanitize_image_paths(output, Some(&media_dir), ctx.dry_run).await
        }
        "md:doc" => {
            let stem = Path::new(input)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("doc");
            let (_td, docx_path) = if ctx.dry_run {
                (
                    None,
                    std::env::temp_dir().join(format!("cv-md-doc-{stem}.docx")),
                )
            } else {
                let td = tempfile::Builder::new().prefix("cv-md-doc-").tempdir()?;
                let p = td.path().join(format!("{stem}.docx"));
                (Some(td), p)
            };
            let docx_str = docx_path.to_string_lossy().into_owned();
            run_pandoc(input, &docx_str, None, None, &[], ctx).await?;
            run_libreoffice(&docx_str, output, "doc", ctx).await
        }
        "md:html" => md_to_html(input, output, ctx).await,
        "html:md" => run_html_to_md(input, output, ctx).await,
        "docx:html" => run_pandoc(input, output, Some("docx"), Some("html"), &[], ctx).await,
        "md:epub" | "dir:epub" => md_to_epub(input, output, ctx).await,
        "docx:epub" => {
            let title = Path::new(output)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("book");
            let params = vec!["-M".to_string(), format!("title:{title}")];
            run_pandoc(input, output, Some("docx"), Some("epub"), &params, ctx).await
        }
        "epub:md" => epub_to_md(input, output, ctx).await,
        "epub:pdf" => epub_to_pdf(input, output, ctx).await,
        "epub:docx" => run_pandoc(input, output, Some("epub"), Some("docx"), &[], ctx).await,
        "epub:html" => run_pandoc(input, output, Some("epub"), Some("html"), &[], ctx).await,
        "epub:txt" => run_pandoc(input, output, Some("epub"), Some("plain"), &[], ctx).await,
        "docx:txt" => run_pandoc(input, output, Some("docx"), Some("plain"), &[], ctx).await,
        "pdf:png" => run_pdftoppm(input, output, "png", "png", ctx).await,
        "pdf:jpg" => run_pdftoppm(input, output, "jpeg", "jpg", ctx).await,
        "pdf:webp" => run_pdf_to_webp(input, output, ctx).await,
        _ => Err(CvError::cli(format!("Unsupported conversion: {route}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_common_extension_aliases() {
        assert_eq!(normalize_ext("jpeg"), "jpg");
        assert_eq!(normalize_ext("markdown"), "md");
        assert_eq!(normalize_ext("yml"), "yaml");
        assert_eq!(normalize_ext("htm"), "html");
        assert_eq!(normalize_ext("tif"), "tiff");
        assert_eq!(normalize_ext("png"), "png");
    }

    #[test]
    fn routes_are_sorted_unique_and_consistent_with_is_supported() {
        let routes = supported_routes();
        let mut sorted = routes.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(routes, sorted);
        for route in &routes {
            assert!(is_supported(route), "route not supported: {route}");
            let (src, dst) = route.split_once(':').unwrap();
            assert_ne!(src, dst, "identity route {route}");
        }
    }

    #[test]
    fn pure_rust_routes_require_no_external_tool() {
        for route in [
            "json:yaml", "yaml:json", "toml:json", "json:csv", "csv:json",
            "xlsx:csv", "xls:csv", "ods:csv", "html:md",
            "png:jpg", "jpg:webp", "svg:png", "tiff:png",
        ] {
            assert!(is_supported(route), "expected route {route}");
            assert_eq!(required_tool(route), None, "expected pure Rust for {route}");
        }
        assert_eq!(required_tool("heic:png"), Some("magick"));
        assert_eq!(required_tool("mp4:mkv"), Some("ffmpeg"));
    }

    #[test]
    fn key_bidirectional_routes_are_supported() {
        for route in [
            "heic:png", "png:heic", "tiff:webp", "webp:tiff", "mp4:mov", "mov:mp4", "mp4:gif",
            "gif:mp4", "mp3:flac", "flac:mp3", "wav:ogg", "ogg:wav", "mkv:mp3", "json:xml",
            "xml:json", "yaml:csv", "csv:yaml", "docx:odt", "odt:docx", "xlsx:ods", "ods:xlsx",
            "pptx:odp", "odp:pptx", "md:rst", "rst:md", "md:txt", "txt:md", "md:doc", "doc:md",
            "epub:docx", "docx:epub", "epub:html", "epub:txt", "html:txt",
        ] {
            assert!(is_supported(route), "expected route {route}");
        }
    }

    #[test]
    fn same_extension_is_rejected() {
        assert!(!is_supported("png:png"));
        assert!(!is_supported("mp4:mp4"));
        assert!(!is_supported("json:json"));
    }
}
