use std::path::{Path, PathBuf};

use regex::Regex;

const IMAGE_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif", "tiff", "tif",
];

fn is_image_ext(target: &str) -> bool {
    Path::new(target)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| IMAGE_EXTS.contains(&ext.to_ascii_lowercase().as_str()))
}

pub fn has_obsidian_embeds(content: &str) -> bool {
    let re = Regex::new(r"!\[\[([^\]|]+)(?:\|([^\]]*))?\]\]").unwrap();
    re.captures_iter(content)
        .any(|c| is_image_ext(c.get(1).unwrap().as_str().trim()))
}

pub fn find_obsidian_vault_root(start_dir: &Path) -> Option<PathBuf> {
    let mut current = std::fs::canonicalize(start_dir).ok()?;
    loop {
        if current.join(".obsidian").exists() {
            return Some(current);
        }
        if !current.pop() {
            return None;
        }
    }
}

pub fn get_obsidian_resource_paths(input_path: &Path) -> Vec<String> {
    let abs = std::fs::canonicalize(input_path).unwrap_or_else(|_| input_path.to_path_buf());
    let input_dir = abs.parent().unwrap_or_else(|| Path::new("."));
    let mut paths = vec![input_dir.to_string_lossy().into_owned()];
    if let Some(vault_root) = find_obsidian_vault_root(input_dir) {
        if vault_root != input_dir {
            paths.push(vault_root.to_string_lossy().into_owned());
        }
    }
    paths
}

fn resolve_obsidian_target(target: &str, base_dir: &Path, vault_root: Option<&Path>) -> String {
    let clean = target.trim();
    if Path::new(clean).is_absolute() {
        return clean.to_string();
    }
    let rel_note = base_dir.join(clean);
    if rel_note.exists() {
        return rel_note.to_string_lossy().into_owned();
    }
    if let Some(root) = vault_root {
        let rel_vault = root.join(clean);
        if rel_vault.exists() {
            return rel_vault.to_string_lossy().into_owned();
        }
    }
    clean.to_string()
}

fn format_markdown_image(resolved: &str, label: Option<&str>) -> String {
    let trimmed = label.map(str::trim).unwrap_or("");
    if trimmed.is_empty() {
        return format!("![]({resolved})");
    }
    let dim_re = Regex::new(r"(?i)^(\d+)(?:x(\d+))?$").unwrap();
    if let Some(caps) = dim_re.captures(trimmed) {
        let width = caps.get(1).unwrap().as_str();
        return format!("![]({resolved}){{width={width}px}}");
    }
    format!("![{trimmed}]({resolved})")
}

fn replace_embeds_in_segment(segment: &str, base_dir: &Path, vault_root: Option<&Path>) -> String {
    let re = Regex::new(r"!\[\[([^\]|]+)(?:\|([^\]]*))?\]\]").unwrap();
    re.replace_all(segment, |caps: &regex::Captures| {
        let raw_target = caps.get(1).unwrap().as_str().trim();
        let label = caps.get(2).map(|m| m.as_str());
        if is_image_ext(raw_target) {
            let resolved = resolve_obsidian_target(raw_target, base_dir, vault_root);
            format_markdown_image(&resolved, label)
        } else {
            caps.get(0).unwrap().as_str().to_string()
        }
    })
    .into_owned()
}

pub fn preprocess_obsidian_embeds(
    content: &str,
    base_dir: &Path,
    vault_root: Option<&Path>,
) -> String {
    if !has_obsidian_embeds(content) {
        return content.to_string();
    }

    let code_re = Regex::new(r"(```[\s\S]*?```|~~~[\s\S]*?~~~|`[^`\n]*`)").unwrap();
    let mut result = String::with_capacity(content.len());
    let mut last_end = 0;

    for m in code_re.find_iter(content) {
        let before = &content[last_end..m.start()];
        result.push_str(&replace_embeds_in_segment(before, base_dir, vault_root));
        result.push_str(m.as_str());
        last_end = m.end();
    }

    result.push_str(&replace_embeds_in_segment(
        &content[last_end..],
        base_dir,
        vault_root,
    ));
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_obsidian_embeds_and_skips_code_blocks() {
        let input = "See ![[photo.png|300]] and `![[ignored.png]]`.";
        let out = preprocess_obsidian_embeds(input, Path::new("/tmp"), None);
        assert_eq!(out, "See ![](photo.png){width=300px} and `![[ignored.png]]`.");
    }
}
