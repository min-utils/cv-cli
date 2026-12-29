use std::collections::BTreeSet;
use std::path::Path;

use regex::Regex;

use crate::converters::epub_meta::{find_cover_ref, parse_opf_metadata};
use crate::converters::obsidian::{
    find_obsidian_vault_root, has_obsidian_embeds, preprocess_obsidian_embeds,
};
use crate::converters::remote_images::{has_remote_images, preprocess_remote_images};
use crate::converters::{run_pandoc, strip_ext, ConvertContext};
use crate::core::command::run_command;
use crate::defaults_css::BUNDLED_HTML_CSS;
use crate::error::CvError;

pub async fn md_to_pdf(input: &str, output: &str, ctx: &mut ConvertContext) -> Result<(), CvError> {
    if ctx.flags.page_size.is_none() {
        ctx.flags.page_size = Some("a4".to_string());
    }
    let params = vec![
        "--pdf-engine=weasyprint".to_string(),
        "--highlight-style".to_string(),
        "tango".to_string(),
        "-V".to_string(),
        "geometry:margin=2cm".to_string(),
    ];
    run_pandoc(input, output, Some("markdown"), Some("pdf"), &params, ctx).await
}

pub async fn epub_to_pdf(
    input: &str,
    output: &str,
    ctx: &mut ConvertContext,
) -> Result<(), CvError> {
    if ctx.flags.page_size.is_none() {
        ctx.flags.page_size = Some("a4".to_string());
    }
    let params = vec![
        "--pdf-engine=weasyprint".to_string(),
        "--highlight-style".to_string(),
        "tango".to_string(),
        "-V".to_string(),
        "geometry:margin=2cm".to_string(),
    ];
    run_pandoc(input, output, Some("epub"), Some("pdf"), &params, ctx).await
}

pub async fn md_to_html(input: &str, output: &str, ctx: &ConvertContext) -> Result<(), CvError> {
    let mut params = vec!["-s".to_string()];
    let _css_tmp = if ctx.flags.style.is_none() {
        let tmp = tempfile::Builder::new().suffix(".css").tempfile()?;
        std::fs::write(tmp.path(), BUNDLED_HTML_CSS)?;
        params.push("--css".to_string());
        params.push(tmp.path().to_string_lossy().into_owned());
        Some(tmp)
    } else {
        None
    };
    run_pandoc(input, output, Some("markdown"), Some("html"), &params, ctx).await
}

pub async fn md_to_epub(input: &str, output: &str, ctx: &ConvertContext) -> Result<(), CvError> {
    let mut md_files: Vec<String> = Vec::new();
    let mut search_dir: Option<String> = None;

    if ctx.inputs.len() > 1 {
        md_files = ctx.inputs.clone();
    } else if Path::new(input).is_dir() {
        search_dir = Some(input.to_string());
        let mut entries = tokio::fs::read_dir(input).await?;
        while let Some(entry) = entries.next_entry().await? {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            if (name.ends_with(".md") || name.ends_with(".markdown"))
                && entry.file_type().await?.is_file()
            {
                md_files.push(entry.path().to_string_lossy().into_owned());
            }
        }
        md_files.sort();
        if md_files.is_empty() {
            return Err(CvError::cli(format!(
                "No markdown files found in directory '{input}'."
            )));
        }
    } else {
        md_files.push(input.to_string());
    }

    let dir_to_scan = search_dir.clone().unwrap_or_else(|| {
        Path::new(&md_files[0])
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_string_lossy()
            .into_owned()
    });

    let mut metadata_file = ctx.flags.metadata_file.clone();
    if metadata_file.is_none() {
        for cand in ["metadata.json", "metadata.yaml", "metadata.yml"] {
            let p = Path::new(&dir_to_scan).join(cand);
            if p.exists() {
                metadata_file = Some(p.to_string_lossy().into_owned());
                break;
            }
        }
    }

    let mut has_title = false;
    let mut has_cover = false;
    if let Some(ref mf) = metadata_file {
        if let Ok(content) = tokio::fs::read_to_string(mf).await {
            if mf.ends_with(".json") {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&content) {
                    has_title = v.get("title").is_some();
                    has_cover = v.get("cover-image").is_some() || v.get("cover").is_some();
                }
            } else {
                has_title = Regex::new(r"(?m)^title\s*:").unwrap().is_match(&content);
                has_cover = Regex::new(r"(?m)^(cover-image|cover)\s*:")
                    .unwrap()
                    .is_match(&content);
            }
        }
    }

    let mut cover_image = None;
    if !has_cover {
        for ext in ["jpg", "jpeg", "png", "webp"] {
            let p = Path::new(&dir_to_scan).join(format!("cover.{ext}"));
            if p.exists() {
                cover_image = Some(p.to_string_lossy().into_owned());
                break;
            }
        }
    }

    let mut resource_paths: BTreeSet<String> = ctx.resource_paths.iter().cloned().collect();
    for f in &md_files {
        if let Some(parent) = std::fs::canonicalize(f).ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
            resource_paths.insert(parent.to_string_lossy().into_owned());
        }
    }
    if let Some(root) = find_obsidian_vault_root(Path::new(&dir_to_scan)) {
        resource_paths.insert(root.to_string_lossy().into_owned());
    }

    let _temp_dir = if !ctx.dry_run {
        let mut updated = Vec::new();
        let td = tempfile::Builder::new().prefix("cv-epub-img-").tempdir()?;
        let mut any_changed = false;
        for f in &md_files {
            if let Ok(content) = tokio::fs::read_to_string(f).await {
                let needs_obs = has_obsidian_embeds(&content);
                let needs_rem = has_remote_images(&content);
                if needs_obs || needs_rem {
                    any_changed = true;
                    let mut c = content;
                    if needs_obs {
                        let fdir = Path::new(f).parent().unwrap_or_else(|| Path::new("."));
                        let vault = find_obsidian_vault_root(fdir);
                        c = preprocess_obsidian_embeds(&c, fdir, vault.as_deref());
                    }
                    if needs_rem {
                        c = preprocess_remote_images(&c, td.path()).await;
                    }
                    let fname = Path::new(f).file_name().unwrap_or_default();
                    let dest = td.path().join(fname);
                    tokio::fs::write(&dest, c).await?;
                    updated.push(dest.to_string_lossy().into_owned());
                    continue;
                }
            }
            updated.push(f.clone());
        }
        if any_changed {
            md_files = updated;
        }
        Some(td)
    } else {
        None
    };

    let mut args = vec!["pandoc".to_string()];
    args.extend(md_files);
    args.extend(["-f".to_string(), "markdown".to_string(), "-t".to_string(), "epub".to_string()]);
    if !resource_paths.is_empty() {
        let sep = if cfg!(windows) { ";" } else { ":" };
        let joined = resource_paths.into_iter().collect::<Vec<_>>().join(sep);
        args.push(format!("--resource-path={joined}"));
    }
    if ctx.flags.toc != Some(false) {
        args.push("--toc".to_string());
    }
    if ctx.flags.number_sections == Some(true) {
        args.push("--number-sections".to_string());
    }
    if let Some(w) = &ctx.flags.wrap {
        args.push(format!("--wrap={w}"));
    }
    if let Some(mf) = metadata_file {
        args.push(format!("--metadata-file={mf}"));
    }
    if let Some(cov) = cover_image {
        args.push(format!("--epub-cover-image={cov}"));
    }
    if !has_title {
        let out_title = Path::new(output)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("book");
        args.push("-M".to_string());
        args.push(format!("title:{out_title}"));
    }
    args.extend(ctx.passthrough_args.iter().cloned());
    args.push("-o".to_string());
    args.push(output.to_string());

    run_command(&args, ctx.dry_run, false).await?;
    Ok(())
}

pub async fn epub_to_md(input: &str, output: &str, ctx: &ConvertContext) -> Result<(), CvError> {
    let tmp_dir = tempfile::Builder::new().prefix("cv-epub-").tempdir()?;
    let out_base = strip_ext(output);
    let metadata_path = format!("{out_base}-metadata.json");

    if let Ok(container_xml) = run_command(
        &[
            "unzip".to_string(),
            "-p".to_string(),
            input.to_string(),
            "META-INF/container.xml".to_string(),
        ],
        ctx.dry_run,
        true,
    )
    .await
    {
        if let Some(opf_path) = Regex::new(r#"<rootfile[^>]*full-path=["']([^"']+)["']"#)
            .ok()
            .and_then(|re| re.captures(&container_xml))
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string())
        {
            if let Ok(opf_xml) = run_command(
                &[
                    "unzip".to_string(),
                    "-p".to_string(),
                    input.to_string(),
                    opf_path.clone(),
                ],
                ctx.dry_run,
                true,
            )
            .await
            {
                if !opf_xml.is_empty() {
                    let meta = parse_opf_metadata(&opf_xml);
                    if !ctx.dry_run {
                        tokio::fs::write(
                            &metadata_path,
                            serde_json::to_string_pretty(&meta).unwrap_or_default(),
                        )
                        .await?;
                    }
                    let opf_dir = Path::new(&opf_path)
                        .parent()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if let Some((href, ext)) = find_cover_ref(&opf_xml, &opf_dir) {
                        let _ = run_command(
                            &[
                                "unzip".to_string(),
                                "-o".to_string(),
                                input.to_string(),
                                "-d".to_string(),
                                tmp_dir.path().to_string_lossy().into_owned(),
                                href.clone(),
                            ],
                            ctx.dry_run,
                            false,
                        )
                        .await;
                        if !ctx.dry_run {
                            let extracted = tmp_dir.path().join(href);
                            let _ = tokio::fs::copy(extracted, format!("{out_base}-cover.{ext}"))
                                .await;
                        }
                    }
                }
            }
        }
    }

    run_pandoc(input, output, Some("epub"), Some("markdown"), &[], ctx).await
}

pub async fn run_pdf_to_webp(
    input: &str,
    output: &str,
    ctx: &ConvertContext,
) -> Result<(), CvError> {
    let suffix = ".webp";
    let prefix = if output.to_ascii_lowercase().ends_with(suffix) {
        &output[..output.len() - suffix.len()]
    } else {
        output
    };
    let tmp_dir = if ctx.dry_run {
        None
    } else {
        Some(tempfile::Builder::new().prefix("cv-pdf-webp-").tempdir()?)
    };
    let tmp_prefix = match &tmp_dir {
        Some(td) => td.path().join("page").to_string_lossy().into_owned(),
        None => format!("{prefix}-page"),
    };
    let mut ppm_args = vec![
        "pdftoppm".to_string(),
        "-r".to_string(),
        "200".to_string(),
        "-png".to_string(),
    ];
    ppm_args.extend(ctx.passthrough_args.iter().cloned());
    ppm_args.push(input.to_string());
    ppm_args.push(tmp_prefix.clone());
    run_command(&ppm_args, ctx.dry_run, false).await?;

    if ctx.dry_run {
        run_command(
            &[
                "magick".to_string(),
                format!("{tmp_prefix}.png"),
                output.to_string(),
            ],
            true,
            false,
        )
        .await?;
        return Ok(());
    }

    let td_path = tmp_dir.as_ref().unwrap().path();
    let mut pages = Vec::new();
    let mut entries = tokio::fs::read_dir(td_path).await?;
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("png") {
            pages.push(path);
        }
    }
    pages.sort();
    for page in pages {
        let stem = page.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let page_suffix = stem.strip_prefix("page").unwrap_or("");
        let out_path = format!("{prefix}{page_suffix}.webp");
        run_command(
            &[
                "magick".to_string(),
                page.to_string_lossy().into_owned(),
                out_path,
            ],
            false,
            false,
        )
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::converters::ConversionFlags;

    #[tokio::test]
    async fn pdf_to_webp_dry_run_succeeds() {
        let ctx = ConvertContext {
            dry_run: true,
            passthrough_args: vec![],
            flags: ConversionFlags::default(),
            inputs: vec![],
            resource_paths: vec![],
        };
        let res = run_pdf_to_webp("sample.pdf", "out.webp", &ctx).await;
        assert!(res.is_ok());
    }
}
