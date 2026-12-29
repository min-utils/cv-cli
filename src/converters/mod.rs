pub mod data;
pub mod document;
pub mod epub_meta;
pub mod html;
pub mod image;
pub mod mermaid;
pub mod obsidian;
pub mod remote_images;
pub mod spreadsheet;

use std::path::Path;

use regex::Regex;

use crate::config::resolve_style_path;
use crate::core::chromium::capture_mhtml_screenshot;
use crate::core::command::run_command;
use crate::error::CvError;

#[derive(Debug, Clone, Default)]
pub struct ConversionFlags {
    pub style: Option<String>,
    pub metadata_file: Option<String>,
    pub reference_doc: Option<String>,
    pub toc: Option<bool>,
    pub number_sections: Option<bool>,
    pub wrap: Option<String>,
    pub extract_media: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ConvertContext {
    pub dry_run: bool,
    pub passthrough_args: Vec<String>,
    pub flags: ConversionFlags,
    pub inputs: Vec<String>,
    pub resource_paths: Vec<String>,
}

pub fn strip_ext(path: &str) -> String {
    match path.rfind('.') {
        Some(idx) if idx > path.rfind('/').unwrap_or(0) => path[..idx].to_string(),
        _ => path.to_string(),
    }
}

pub async fn sanitize_image_paths(
    output_path: &str,
    media_dir: Option<&str>,
    dry_run: bool,
) -> Result<(), CvError> {
    if dry_run || media_dir.is_none() {
        return Ok(());
    }
    let ext = Path::new(output_path)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    if !matches!(ext.as_deref(), Some("md") | Some("markdown")) {
        return Ok(());
    }

    let Ok(content) = tokio::fs::read_to_string(output_path).await else {
        return Ok(());
    };

    let re = Regex::new(r"!\[.*?\]\(([^)]+)\)").unwrap();
    let base_dir = Path::new(output_path)
        .parent()
        .unwrap_or_else(|| Path::new("."));
    let mut new_content = content.clone();
    let mut modified = false;

    for caps in re.captures_iter(&content) {
        let image_path = caps.get(1).unwrap().as_str();
        if !image_path.contains(' ') {
            continue;
        }
        let replaced = image_path.replace(' ', "-");
        let _ = tokio::fs::rename(base_dir.join(image_path), base_dir.join(&replaced)).await;
        new_content = new_content.replace(&format!("({image_path})"), &format!("({replaced})"));
        modified = true;
    }

    if modified {
        tokio::fs::write(output_path, new_content).await?;
    }
    Ok(())
}

pub async fn run_ffmpeg(
    input: &str,
    output: &str,
    extra: &[&str],
    ctx: &ConvertContext,
) -> Result<(), CvError> {
    let mut args = vec![
        "ffmpeg".to_string(),
        "-y".to_string(),
        "-i".to_string(),
        input.to_string(),
    ];
    args.extend(extra.iter().map(|s| s.to_string()));
    args.extend(ctx.passthrough_args.iter().cloned());
    args.push(output.to_string());
    run_command(&args, ctx.dry_run, false).await?;
    Ok(())
}

pub async fn run_magick(input: &str, output: &str, ctx: &ConvertContext) -> Result<(), CvError> {
    let mut args = vec!["magick".to_string()];
    args.extend(ctx.passthrough_args.iter().cloned());
    args.push(input.to_string());
    args.push(output.to_string());
    run_command(&args, ctx.dry_run, false).await?;
    Ok(())
}

pub async fn run_pandoc(
    input: &str,
    output: &str,
    from: Option<&str>,
    to: Option<&str>,
    params: &[String],
    ctx: &ConvertContext,
) -> Result<(), CvError> {
    let flags = &ctx.flags;
    let is_pdf = output.to_ascii_lowercase().ends_with(".pdf");
    let is_docx = output.ends_with(".docx");
    let in_ext = Path::new(input)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let user_requested_media = flags.extract_media.is_some();

    let media_dir = if let Some(dir) = &flags.extract_media {
        Some(dir.clone())
    } else if in_ext == "docx" || in_ext == "md" {
        Some(format!("{}_media/", strip_ext(output)))
    } else {
        None
    };

    let mut args = vec!["pandoc".to_string(), input.to_string()];
    if let Some(f) = from {
        args.push("-f".to_string());
        args.push(f.to_string());
    }
    if let Some(t) = to {
        args.push("-t".to_string());
        args.push(t.to_string());
    }
    args.extend(params.iter().cloned());

    if let Some(meta) = &flags.metadata_file {
        args.push(format!("--metadata-file={meta}"));
    }
    if is_docx {
        if let Some(ref_doc) = &flags.reference_doc {
            if let Some(resolved) = resolve_style_path(ref_doc) {
                args.push(format!("--reference-doc={resolved}"));
            }
        }
    }
    if flags.toc == Some(true) {
        args.push("--toc".to_string());
    }
    if flags.number_sections == Some(true) {
        args.push("--number-sections".to_string());
    }
    if let Some(wrap) = &flags.wrap {
        args.push(format!("--wrap={wrap}"));
    }
    if is_pdf {
        if let Some(ps) = &flags.page_size {
            args.push("-V".to_string());
            args.push(format!("papersize:{ps}"));
        }
    }
    if let Some(style) = &flags.style {
        if let Some(resolved) = resolve_style_path(style) {
            args.push("--css".to_string());
            args.push(resolved);
        }
    }
    if let Some(ref md) = media_dir {
        args.push(format!("--extract-media={md}"));
    }
    if !ctx.resource_paths.is_empty() {
        let sep = if cfg!(windows) { ";" } else { ":" };
        args.push(format!("--resource-path={}", ctx.resource_paths.join(sep)));
    }

    args.extend(ctx.passthrough_args.iter().cloned());
    args.push("-o".to_string());
    args.push(output.to_string());

    run_command(&args, ctx.dry_run, false).await?;
    sanitize_image_paths(output, media_dir.as_deref(), ctx.dry_run).await?;

    if !user_requested_media && !ctx.dry_run {
        if let Some(md) = media_dir {
            let _ = tokio::fs::remove_dir_all(md).await;
        }
    }
    Ok(())
}

pub async fn run_libreoffice(
    input: &str,
    output: &str,
    out_ext: &str,
    ctx: &ConvertContext,
) -> Result<(), CvError> {
    let out_dir = Path::new(output)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut args = vec![
        "soffice".to_string(),
        "--headless".to_string(),
        "--convert-to".to_string(),
        out_ext.to_string(),
    ];
    args.extend(ctx.passthrough_args.iter().cloned());
    args.push(input.to_string());
    args.push("--outdir".to_string());
    args.push(out_dir.to_string_lossy().into_owned());

    run_command(&args, ctx.dry_run, false).await?;
    if !ctx.dry_run {
        let stem = Path::new(input)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("output");
        let generated = out_dir.join(format!("{stem}.{out_ext}"));
        if generated != Path::new(output) {
            tokio::fs::rename(generated, output).await?;
        }
    }
    Ok(())
}

pub async fn run_xlsx2csv(input: &str, output: &str, ctx: &ConvertContext) -> Result<(), CvError> {
    let mut args = vec!["xlsx2csv".to_string()];
    args.extend(ctx.passthrough_args.iter().cloned());
    args.push(input.to_string());
    let text = run_command(&args, ctx.dry_run, true).await?;
    if !ctx.dry_run {
        tokio::fs::write(output, text).await?;
    }
    Ok(())
}

pub async fn run_markitdown(
    input: &str,
    output: &str,
    ctx: &ConvertContext,
) -> Result<(), CvError> {
    let mut args = vec!["markitdown".to_string()];
    args.extend(ctx.passthrough_args.iter().cloned());
    args.push(input.to_string());
    let text = run_command(&args, ctx.dry_run, true).await?;
    if !ctx.dry_run {
        let re = Regex::new(r"(\S)\r?\n(\S)").unwrap();
        let cleaned = re.replace_all(&text, "$1 $2").into_owned();
        tokio::fs::write(output, cleaned).await?;
    }
    Ok(())
}

pub async fn run_yq(
    input: &str,
    output: &str,
    in_fmt: &str,
    out_fmt: &str,
    ctx: &ConvertContext,
) -> Result<(), CvError> {
    let mut args = vec![
        "yq".to_string(),
        "-p".to_string(),
        in_fmt.to_string(),
        "-o".to_string(),
        out_fmt.to_string(),
    ];
    args.extend(ctx.passthrough_args.iter().cloned());
    args.push(".".to_string());
    args.push(input.to_string());
    let text = run_command(&args, ctx.dry_run, true).await?;
    if !ctx.dry_run {
        tokio::fs::write(output, text).await?;
    }
    Ok(())
}

pub async fn run_pdftoppm(
    input: &str,
    output: &str,
    kind: &str,
    out_ext: &str,
    ctx: &ConvertContext,
) -> Result<(), CvError> {
    let flag = if kind == "png" { "-png" } else { "-jpeg" };
    let suffix = format!(".{out_ext}");
    let prefix = if output.to_ascii_lowercase().ends_with(&suffix) {
        &output[..output.len() - suffix.len()]
    } else {
        output
    };
    let mut args = vec![
        "pdftoppm".to_string(),
        "-r".to_string(),
        "200".to_string(),
        flag.to_string(),
    ];
    args.extend(ctx.passthrough_args.iter().cloned());
    args.push(input.to_string());
    args.push(prefix.to_string());
    run_command(&args, ctx.dry_run, false).await?;
    Ok(())
}

pub async fn run_mhtml_to_image(
    input: &str,
    output: &str,
    out_ext: &str,
    ctx: &ConvertContext,
) -> Result<(), CvError> {
    let temp_dir = if ctx.dry_run {
        None
    } else {
        Some(tempfile::Builder::new().prefix("cv-mhtml-").tempdir()?)
    };
    let screenshot_output = if out_ext == "png" {
        output.to_string()
    } else if ctx.dry_run {
        format!("{}.png", strip_ext(output))
    } else {
        temp_dir
            .as_ref()
            .unwrap()
            .path()
            .join("screenshot.png")
            .to_string_lossy()
            .into_owned()
    };

    capture_mhtml_screenshot(input, &screenshot_output, ctx.dry_run, &ctx.passthrough_args)
        .await?;
    if out_ext != "png" {
        run_command(
            &[
                "magick".to_string(),
                screenshot_output,
                output.to_string(),
            ],
            ctx.dry_run,
            false,
        )
        .await?;
    }
    Ok(())
}
