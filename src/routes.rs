use std::path::Path;

use crate::converters::document::{epub_to_md, epub_to_pdf, md_to_epub, md_to_html, md_to_pdf};
use crate::converters::{
    run_ffmpeg, run_libreoffice, run_magick, run_markitdown, run_mhtml_to_image, run_pandoc,
    run_pdftoppm, run_xlsx2csv, run_yq, sanitize_image_paths, strip_ext, ConvertContext,
};
use crate::error::CvError;

pub const SUPPORTED_ROUTES: &[&str] = &[
    "avi:mp4", "avif:jpg", "avif:png", "avif:webp", "bmp:png", "csv:json", "dir:epub", "doc:md",
    "doc:pdf", "docx:epub", "docx:html", "docx:md", "docx:pdf", "docx:txt", "epub:md", "epub:pdf",
    "flac:mp3", "flv:mp4", "gif:mp4", "heic:jpg", "html:md", "icns:png", "jpg:avif", "jpg:png",
    "jpg:webp", "json:csv", "json:toml", "json:yaml", "m4a:mp3", "md:docx", "md:epub", "md:html",
    "md:pdf", "mhtml:jpg", "mhtml:png", "mhtml:webp", "mkv:mp4", "mkv:webm", "mov:mp4", "mp3:ogg",
    "mp3:wav", "mp4:mkv", "mp4:mp3", "mp4:webm", "odp:pdf", "ods:pdf", "odt:pdf", "ogg:mp3",
    "pdf:jpg", "pdf:png", "pdf:webp", "png:avif", "png:jpg", "png:webp", "pptx:pdf", "ppt:pdf",
    "rst:md", "svg:png", "tiff:png", "toml:json", "toml:yaml", "txt:md", "wav:mp3", "webm:mp4",
    "webp:avif", "webp:jpg", "webp:png", "xls:pdf", "xlsx:csv", "xlsx:pdf", "xml:json",
    "yaml:json", "yaml:toml",
];

pub fn required_tool(route: &str) -> Option<&'static str> {
    match route {
        "mp4:mkv" | "mkv:mp4" | "mov:mp4" | "avi:mp4" | "webm:mp4" | "flv:mp4" | "mp4:webm"
        | "mkv:webm" | "mp4:mp3" | "wav:mp3" | "flac:mp3" | "m4a:mp3" | "ogg:mp3" | "mp3:wav"
        | "mp3:ogg" | "gif:mp4" => Some("ffmpeg"),
        "png:jpg" | "svg:png" | "jpg:png" | "webp:png" | "heic:jpg" | "png:webp" | "jpg:webp"
        | "webp:jpg" | "tiff:png" | "bmp:png" | "icns:png" | "avif:png" | "avif:jpg"
        | "avif:webp" | "png:avif" | "jpg:avif" | "webp:avif" => Some("magick"),
        "mhtml:png" | "mhtml:jpg" | "mhtml:webp" => Some("chromium"),
        "md:pdf" | "md:docx" | "doc:md" | "docx:md" | "md:html" | "docx:html" | "txt:md"
        | "rst:md" | "md:epub" | "dir:epub" | "docx:epub" | "epub:md" | "epub:pdf" | "docx:txt" => {
            Some("pandoc")
        }
        "html:md" => Some("markitdown"),
        "docx:pdf" | "xlsx:pdf" | "pptx:pdf" | "odt:pdf" | "ods:pdf" | "odp:pdf" | "doc:pdf"
        | "xls:pdf" | "ppt:pdf" => Some("soffice"),
        "xlsx:csv" => Some("xlsx2csv"),
        "pdf:png" | "pdf:jpg" | "pdf:webp" => Some("pdftoppm"),
        "json:yaml" | "yaml:json" | "toml:json" | "yaml:toml" | "toml:yaml" | "json:toml"
        | "json:csv" | "csv:json" | "xml:json" => Some("yq"),
        _ => None,
    }
}

pub async fn dispatch(
    route: &str,
    input: &str,
    output: &str,
    ctx: &mut ConvertContext,
) -> Result<(), CvError> {
    match route {
        "mp4:mkv" | "mkv:mp4" | "mov:mp4" | "avi:mp4" | "webm:mp4" | "flv:mp4" => {
            run_ffmpeg(input, output, &["-c:v", "libx264", "-c:a", "aac"], ctx).await
        }
        "mp4:webm" | "mkv:webm" => {
            run_ffmpeg(input, output, &["-c:v", "libvpx-vp9", "-c:a", "libopus"], ctx).await
        }
        "mp4:mp3" | "wav:mp3" | "flac:mp3" | "m4a:mp3" | "ogg:mp3" => {
            run_ffmpeg(input, output, &["-vn", "-b:a", "192k"], ctx).await
        }
        "mp3:wav" | "mp3:ogg" => run_ffmpeg(input, output, &["-vn"], ctx).await,
        "gif:mp4" => {
            run_ffmpeg(
                input,
                output,
                &["-movflags", "+faststart", "-pix_fmt", "yuv420p"],
                ctx,
            )
            .await
        }
        "png:jpg" | "svg:png" | "jpg:png" | "webp:png" | "heic:jpg" | "png:webp" | "jpg:webp"
        | "webp:jpg" | "tiff:png" | "bmp:png" | "icns:png" | "avif:png" | "avif:jpg"
        | "avif:webp" | "png:avif" | "jpg:avif" | "webp:avif" => run_magick(input, output, ctx).await,
        "mhtml:png" => run_mhtml_to_image(input, output, "png", ctx).await,
        "mhtml:jpg" => run_mhtml_to_image(input, output, "jpg", ctx).await,
        "mhtml:webp" => run_mhtml_to_image(input, output, "webp", ctx).await,
        "md:pdf" => md_to_pdf(input, output, ctx).await,
        "md:docx" | "docx:md" | "txt:md" => run_pandoc(input, output, None, None, &[], ctx).await,
        "doc:md" => {
            let td = tempfile::Builder::new().prefix("cv-doc-").tempdir()?;
            let stem = Path::new(input)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("doc");
            let docx_path = td.path().join(format!("{stem}.docx"));
            let docx_str = docx_path.to_string_lossy().into_owned();
            run_libreoffice(input, &docx_str, "docx", ctx).await?;
            run_pandoc(&docx_str, output, None, None, &[], ctx).await?;
            let media_dir = format!("{}_media/", strip_ext(output));
            sanitize_image_paths(output, Some(&media_dir), ctx.dry_run).await
        }
        "md:html" => md_to_html(input, output, ctx).await,
        "html:md" => run_markitdown(input, output, ctx).await,
        "docx:html" => run_pandoc(input, output, Some("docx"), Some("html"), &[], ctx).await,
        "rst:md" => run_pandoc(input, output, Some("rst"), Some("markdown"), &[], ctx).await,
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
        "docx:pdf" | "xlsx:pdf" | "pptx:pdf" | "odt:pdf" | "ods:pdf" | "odp:pdf" | "doc:pdf"
        | "xls:pdf" | "ppt:pdf" => run_libreoffice(input, output, "pdf", ctx).await,
        "docx:txt" => run_pandoc(input, output, Some("docx"), Some("plain"), &[], ctx).await,
        "xlsx:csv" => run_xlsx2csv(input, output, ctx).await,
        "pdf:png" => run_pdftoppm(input, output, "png", "png", ctx).await,
        "pdf:jpg" => run_pdftoppm(input, output, "jpeg", "jpg", ctx).await,
        "pdf:webp" => run_pdftoppm(input, output, "png", "webp", ctx).await,
        "json:yaml" => run_yq(input, output, "json", "yaml", ctx).await,
        "yaml:json" => run_yq(input, output, "yaml", "json", ctx).await,
        "toml:json" => run_yq(input, output, "toml", "json", ctx).await,
        "yaml:toml" => run_yq(input, output, "yaml", "toml", ctx).await,
        "toml:yaml" => run_yq(input, output, "toml", "yaml", ctx).await,
        "json:toml" => run_yq(input, output, "json", "toml", ctx).await,
        "json:csv" => run_yq(input, output, "json", "csv", ctx).await,
        "csv:json" => run_yq(input, output, "csv", "json", ctx).await,
        "xml:json" => run_yq(input, output, "xml", "json", ctx).await,
        _ => Err(CvError::cli(format!("Unsupported conversion: {route}"))),
    }
}
