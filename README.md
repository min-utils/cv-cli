# cv-cli

A modular CLI file format converter (`cv`) that orchestrates system binaries to convert images, audio, video, structured data, office documents, Markdown, HTML, EPUB, PDF, and MHTML files.

## Dependencies

`cv` itself is a single Rust binary. Common conversions (structured data, spreadsheets, HTML → Markdown, EPUB metadata extraction, and standard raster/SVG images) are handled directly in pure Rust, while complex media, office, and PDF/MHTML conversions are delegated to external tools on your `PATH`. You only need to install the external tools for the conversion routes you use.

### Build Requirements

- **Rust** toolchain supporting **Edition 2024** and **Cargo**

### Built-in (Pure Rust — No External Binary Required)

| Route | Crate(s) | Notes |
| --- | --- | --- |
| `json`, `yaml`, `toml`, `xml`, `csv` | `serde_json`, `serde_yaml_ng`, `toml`, `quick-xml`, `csv` | Bidirectional structured data conversion |
| `xlsx:csv`, `xls:csv`, `ods:csv` | `calamine`, `csv` | Exports the first worksheet to CSV |
| `html:md` | `htmd` | HTML to Markdown conversion |
| `epub:md` metadata & cover | `zip` | Extracts `META-INF/container.xml`, OPF metadata, and cover image in-process |
| `png`, `jpg`, `webp`, `avif`, `bmp`, `tiff`, `svg` → raster | `image`, `resvg` | Used when no extra passthrough flags are passed; falls back to `magick` for `heic`, `icns`, or passthrough flags |

### Runtime Dependencies (External Binaries)

| Binary | Package / Tool | Required for | Notes |
| --- | --- | --- | --- |
| `magick` | ImageMagick | Image fallback (`heic`, `icns`, passthrough args), plus secondary conversion for `pdf:webp` and `mhtml:jpg`/`webp` | Not needed for standard raster or `svg` → raster conversions |
| `ffmpeg` | FFmpeg | Video (`mp4`, `mkv`, `mov`, `avi`, `webm`, `flv`), audio (`mp3`, `wav`, `flac`, `m4a`, `ogg`), video ↔ `gif`, video → audio | Uses `libx264`/`aac` (or `libvpx-vp9`/`libopus` for `webm`) |
| `pandoc` | Pandoc | Document conversions (`md`, `rst`, `txt`, `html`, `docx`, `epub`, `dir:epub`, `md:doc`, `doc:md`, `md:pdf`, `epub:pdf`) | |
| `weasyprint` | WeasyPrint | `md:pdf`, `epub:pdf` | Invoked via `pandoc --pdf-engine=weasyprint` |
| `soffice` | LibreOffice | Office suite conversions (`doc`/`docx`/`odt`, `xls`/`xlsx`/`ods`, `ppt`/`pptx`/`odp`, plus `*:pdf`, and intermediate step for `doc:md`/`md:doc`) | Run in `--headless` mode |
| `pdftoppm` | Poppler | `pdf:png`, `pdf:jpg`, `pdf:webp` | Renders at 200 DPI; `pdf:webp` also uses `magick` |
| `chromium` | Chromium | `mhtml:png`, `mhtml:jpg`, `mhtml:webp` | Controlled headless via DevTools WebSocket; `jpg`/`webp` also use `magick` |
| `mmdr` | Mermaid renderer | Optional Mermaid diagram preprocessing | Skipped automatically with a warning if not found on `PATH` |

## Installation

Build and install from source:

```bash
cargo install --path .
```

Or build the release binary:

```bash
cargo build --release
# Binary is at ./target/release/cv
```

## Usage

```bash
cv [OPTIONS] [FILES]... [-- <PASSTHROUGH>...]
cv init
cv completions <SHELL>
```

### Examples

```bash
# List all supported conversion routes
cv --list

# Preview the command without executing external tools
cv --dry-run input.md output.pdf

# Basic conversions
cv photo.heic photo.png
cv video.mkv audio.mp3
cv data.yaml data.json
cv report.md report.pdf --toc --number-sections --page-size a4
cv slides.pptx slides.pdf
cv book.epub book.md
cv page.mhtml page.png

# Convert a directory of Markdown files into an EPUB
cv ./chapters book.epub

# Pass extra flags directly to the underlying tool
cv input.mp4 output.mp4 -- -crf 23
```

### Options

- `--dry-run`: Simulate without executing external tools.
- `--list`: Print all supported conversion routes.
- `--style <PATH_OR_ALIAS>`: CSS file path or alias from `config.json`.
- `--metadata-file <PATH>`: Pandoc metadata file.
- `--reference-doc <PATH_OR_ALIAS>`: DOCX reference template file or alias.
- `--toc` / `--no-toc`: Enable or disable table of contents.
- `--number-sections` / `--no-number-sections`: Enable or disable section heading numbering.
- `--wrap <none|preserve>`: Text wrapping mode for `pandoc`.
- `--extract-media <DIR>`: Directory to extract embedded media into.
- `--page-size <a3|a4|a5|letter|legal>`: Page size for PDF output.
- `-- <ARGS>...`: Extra arguments forwarded verbatim to the underlying binary.

### Subcommands

- `cv init`: Initialize `~/.config/convert-file/config.json` and default CSS files under `~/.config/convert-file/styles/`.
- `cv completions <shell>`: Generate static shell completion scripts (via `clap_complete`).
- Dynamic completion (recommends `styles` and `referenceDocs` aliases from `config.json` plus matching `.css`/`.docx` files):
  - Zsh: `source <(COMPLETE=zsh cv)`
  - Bash: `source <(COMPLETE=bash cv)`
  - Fish: `source (COMPLETE=fish cv | psub)`

## Configuration

`cv init` creates `~/.config/convert-file/config.json` where you can define:

- `styles`: Named aliases for CSS files.
- `referenceDocs`: Named aliases for DOCX reference templates.
- `defaults`: Per-route default options (e.g., `md:pdf`, `md:html`, `md:epub`, `docx:html`). CLI flags override config defaults.

## Extension Aliases

The following input/output extensions are automatically normalized:

- `jpeg` → `jpg`
- `markdown` → `md`
- `yml` → `yaml`
- `htm` → `html`
- `tif` → `tiff`

## License

MIT — see [LICENSE](LICENSE).
