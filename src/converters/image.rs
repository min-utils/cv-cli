use std::path::Path;

use crate::converters::{run_magick, ConvertContext};
use crate::error::CvError;

pub fn is_pure_rust_image_route(src: &str, dst: &str) -> bool {
    let raster = ["png", "jpg", "webp", "bmp", "tiff", "avif"];
    (raster.contains(&src) && raster.contains(&dst))
        || (src == "svg" && ["png", "jpg", "webp", "avif"].contains(&dst))
}

pub async fn run_image_convert(
    input: &str,
    output: &str,
    src: &str,
    dst: &str,
    ctx: &ConvertContext,
) -> Result<(), CvError> {
    if !ctx.passthrough_args.is_empty() || !is_pure_rust_image_route(src, dst) {
        return run_magick(input, output, ctx).await;
    }
    if ctx.dry_run {
        println!("[dry-run] (pure-rust) image {src} -> {dst}: {input} -> {output}");
        return Ok(());
    }

    let in_path = input.to_string();
    let out_path = output.to_string();
    let is_svg = src == "svg";
    tokio::task::spawn_blocking(move || {
        if is_svg {
            render_svg_to_raster(&in_path, &out_path)
        } else {
            let img = image::open(&in_path)
                .map_err(|e| CvError::cli(format!("Failed to decode image '{in_path}': {e}")))?;
            img.save(&out_path)
                .map_err(|e| CvError::cli(format!("Failed to encode image '{out_path}': {e}")))
        }
    })
    .await
    .map_err(|e| CvError::cli(format!("Image conversion task failed: {e}")))?
}

fn render_svg_to_raster(input: &str, output: &str) -> Result<(), CvError> {
    let svg_data = std::fs::read(input)?;
    let opts = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(&svg_data, &opts)
        .map_err(|e| CvError::cli(format!("Failed to parse SVG '{input}': {e}")))?;
    let size = tree.size().to_int_size();
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size.width(), size.height())
        .ok_or_else(|| CvError::cli("Failed to allocate SVG render buffer."))?;
    resvg::render(&tree, resvg::tiny_skia::Transform::default(), &mut pixmap.as_mut());

    if Path::new(output)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("png"))
        == Some(true)
    {
        pixmap
            .save_png(output)
            .map_err(|e| CvError::cli(format!("Failed to save PNG '{output}': {e}")))?;
        return Ok(());
    }

    let rgba = image::RgbaImage::from_raw(pixmap.width(), pixmap.height(), pixmap.take())
        .ok_or_else(|| CvError::cli("Failed to convert SVG pixmap to image buffer."))?;
    rgba.save(output)
        .map_err(|e| CvError::cli(format!("Failed to encode image '{output}': {e}")))
}
