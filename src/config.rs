use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::defaults_css::{DEFAULT_DOCX2HTML_CSS, DEFAULT_HTML_CSS, DEFAULT_PDF_CSS, GREEN, NC};
use crate::error::CvError;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteDefaults {
    pub css: Option<String>,
    pub reference_doc: Option<String>,
    pub toc: Option<bool>,
    pub number_sections: Option<bool>,
    pub metadata_file: Option<String>,
    pub wrap: Option<String>,
    pub extract_media: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default)]
    pub styles: HashMap<String, String>,
    #[serde(default)]
    pub reference_docs: HashMap<String, String>,
    #[serde(default)]
    pub defaults: HashMap<String, RouteDefaults>,
}

pub fn config_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".config")
        .join("convert-file")
}

pub fn read_config(dir: &Path) -> AppConfig {
    let cfg_path = dir.join("config.json");
    let Ok(content) = fs::read_to_string(cfg_path) else {
        return AppConfig::default();
    };
    serde_json::from_str(&content).unwrap_or_default()
}

pub fn resolve_alias<'a>(name: &str, aliases: &'a HashMap<String, String>) -> Option<&'a str> {
    aliases.get(name).map(String::as_str)
}

pub fn resolve_style_path(style: &str) -> Option<String> {
    let expanded = if let Some(rest) = style.strip_prefix("~/") {
        dirs::home_dir()?.join(rest)
    } else {
        PathBuf::from(style)
    };

    if expanded.is_absolute() {
        return expanded.exists().then(|| expanded.to_string_lossy().into_owned());
    }

    let abs = std::env::current_dir().ok()?.join(expanded);
    abs.exists().then(|| abs.to_string_lossy().into_owned())
}

pub fn load_defaults(route: &str, dir: &Path) -> RouteDefaults {
    let mut result = RouteDefaults::default();
    if route == "md:pdf" {
        result.page_size = Some("a4".to_string());
    }

    let cfg = read_config(dir);
    if let Some(route_cfg) = cfg.defaults.get(route) {
        if let Some(css) = &route_cfg.css {
            if let Some(resolved) = resolve_style_path(css) {
                result.css = Some(resolved);
            }
        }
        if route_cfg.page_size.is_some() {
            result.page_size = route_cfg.page_size.clone();
        }
        if route_cfg.toc.is_some() {
            result.toc = route_cfg.toc;
        }
        if route_cfg.number_sections.is_some() {
            result.number_sections = route_cfg.number_sections;
        }
        if route_cfg.metadata_file.is_some() {
            result.metadata_file = route_cfg.metadata_file.clone();
        }
        if route_cfg.wrap.is_some() {
            result.wrap = route_cfg.wrap.clone();
        }
        if route_cfg.extract_media.is_some() {
            result.extract_media = route_cfg.extract_media.clone();
        }
        if route_cfg.reference_doc.is_some() {
            result.reference_doc = route_cfg.reference_doc.clone();
        }
    }

    result
}

pub fn cmd_init() -> Result<(), CvError> {
    let dir = config_dir();
    let styles_dir = dir.join("styles");
    fs::create_dir_all(&styles_dir)?;

    let cfg_path = dir.join("config.json");
    if !cfg_path.exists() {
        let sample = serde_json::json!({
            "styles": {
                "blog": "~/projects/blog/theme.css"
            },
            "referenceDocs": {
                "modern": "~/templates/modern.docx"
            },
            "defaults": {
                "md:pdf": {
                    "css": "~/.config/convert-file/styles/pdf.css",
                    "pageSize": "a4",
                    "toc": true,
                    "numberSections": false,
                    "metadataFile": "~/metadata.json",
                    "wrap": "none"
                },
                "md:html": {
                    "css": "~/.config/convert-file/styles/html.css",
                    "toc": true,
                    "numberSections": true,
                    "metadataFile": "~/metadata.json",
                    "wrap": "none",
                    "extractMedia": "./media"
                },
                "md:epub": {
                    "toc": true,
                    "numberSections": false,
                    "metadataFile": "~/metadata.json"
                },
                "docx:html": {
                    "css": "~/.config/convert-file/styles/docx2html.css",
                    "extractMedia": "./media"
                }
            }
        });
        fs::write(&cfg_path, serde_json::to_string_pretty(&sample).unwrap_or_default())?;
    }

    for (name, content) in [
        ("pdf.css", DEFAULT_PDF_CSS),
        ("html.css", DEFAULT_HTML_CSS),
        ("docx2html.css", DEFAULT_DOCX2HTML_CSS),
    ] {
        let css_path = styles_dir.join(name);
        if !css_path.exists() {
            fs::write(css_path, content)?;
        }
    }

    println!("{GREEN}Config initialized.{NC}");
    println!("  Config: {}", cfg_path.display());
    println!("  Styles: {}/", styles_dir.display());
    println!("\nEdit {} to customize defaults and style aliases.", cfg_path.display());
    println!("CLI flags (--style, --toc, etc.) override defaults.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_alias_and_builtin_defaults() {
        let mut aliases = HashMap::new();
        aliases.insert("blog".to_string(), "/tmp/blog.css".to_string());
        assert_eq!(resolve_alias("blog", &aliases), Some("/tmp/blog.css"));
        assert_eq!(resolve_alias("missing", &aliases), None);

        let dir = tempfile::tempdir().unwrap();
        let defaults = load_defaults("md:pdf", dir.path());
        assert_eq!(defaults.page_size.as_deref(), Some("a4"));
    }
}
