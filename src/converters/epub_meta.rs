use std::fs::File;
use std::io::Read;
use std::path::Path;

use regex::Regex;
use serde::Serialize;
use zip::ZipArchive;

#[derive(Debug, Default, Serialize)]
pub struct EpubMetadata {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub isbn: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pubdate: Option<String>,
}

fn extract_tag(xml: &str, tag: &str) -> Option<String> {
    let re = Regex::new(&format!(r"(?is)<{tag}[^>]*>(.*?)</{tag}>")).ok()?;
    Some(re.captures(xml)?.get(1)?.as_str().trim().to_string())
}

pub fn parse_opf_metadata(opf_xml: &str) -> EpubMetadata {
    let mut meta = EpubMetadata {
        title: extract_tag(opf_xml, "dc:title"),
        author: extract_tag(opf_xml, "dc:creator"),
        language: extract_tag(opf_xml, "dc:language"),
        publisher: extract_tag(opf_xml, "dc:publisher"),
        description: extract_tag(opf_xml, "dc:description"),
        pubdate: extract_tag(opf_xml, "dc:date"),
        isbn: None,
    };

    if let Ok(id_re) = Regex::new(r"(?is)<dc:identifier[^>]*>(.*?)</dc:identifier>") {
        let mut first_id = None;
        for caps in id_re.captures_iter(opf_xml) {
            let full = caps.get(0).unwrap().as_str();
            let val = caps.get(1).unwrap().as_str().trim().to_string();
            if first_id.is_none() {
                first_id = Some(val.clone());
            }
            if full.to_ascii_lowercase().contains("isbn") {
                meta.isbn = Some(val);
                break;
            }
        }
        if meta.isbn.is_none() {
            meta.isbn = first_id;
        }
    }

    meta
}

pub fn find_cover_ref(opf_xml: &str, opf_dir: &str) -> Option<(String, String)> {
    let cover_re = Regex::new(r#"<meta\s+name=["']cover["']\s+content=["']([^"']+)["']"#).ok()?;
    let cover_id = cover_re.captures(opf_xml)?.get(1)?.as_str();
    let item_re = Regex::new(&format!(
        r#"<item[^>]*\sid=["']{}["'][^>]*href=["']([^"']+)["'][^>]*media-type=["']image/([^"']+)["']"#,
        regex::escape(cover_id)
    ))
    .ok()?;
    let caps = item_re.captures(opf_xml)?;
    let href = caps.get(1)?.as_str();
    let raw_ext = caps.get(2)?.as_str();
    let ext = if raw_ext == "jpeg" { "jpg" } else { raw_ext };
    let zip_href = if opf_dir.is_empty() || opf_dir == "." {
        href.to_string()
    } else {
        format!("{opf_dir}/{href}")
    };
    Some((zip_href, ext.to_string()))
}

pub struct ExtractedEpubInfo {
    pub metadata: EpubMetadata,
    pub cover: Option<(Vec<u8>, String)>,
}

pub fn extract_epub_info(epub_path: &Path) -> Option<ExtractedEpubInfo> {
    let file = File::open(epub_path).ok()?;
    let mut archive = ZipArchive::new(file).ok()?;

    let mut container_xml = String::new();
    archive
        .by_name("META-INF/container.xml")
        .ok()?
        .read_to_string(&mut container_xml)
        .ok()?;

    let opf_path = Regex::new(r#"<rootfile[^>]*full-path=["']([^"']+)["']"#)
        .ok()?
        .captures(&container_xml)?
        .get(1)?
        .as_str()
        .to_string();

    let mut opf_xml = String::new();
    archive
        .by_name(&opf_path)
        .ok()?
        .read_to_string(&mut opf_xml)
        .ok()?;

    if opf_xml.is_empty() {
        return None;
    }

    let metadata = parse_opf_metadata(&opf_xml);
    let opf_dir = Path::new(&opf_path)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();

    let cover = find_cover_ref(&opf_xml, &opf_dir).and_then(|(href, ext)| {
        let mut entry = archive.by_name(&href).ok()?;
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).ok()?;
        Some((buf, ext))
    });

    Some(ExtractedEpubInfo { metadata, cover })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_opf_metadata_and_cover() {
        let xml = r#"
            <package>
              <metadata>
                <dc:title>Test Book</dc:title>
                <dc:creator>Author</dc:creator>
                <dc:identifier opf:scheme="ISBN">978-000</dc:identifier>
                <meta name="cover" content="cover-img"/>
              </metadata>
              <manifest>
                <item id="cover-img" href="images/cover.jpeg" media-type="image/jpeg"/>
              </manifest>
            </package>
        "#;
        let meta = parse_opf_metadata(xml);
        assert_eq!(meta.title.as_deref(), Some("Test Book"));
        assert_eq!(meta.isbn.as_deref(), Some("978-000"));
        assert_eq!(
            find_cover_ref(xml, "OEBPS"),
            Some(("OEBPS/images/cover.jpeg".to_string(), "jpg".to_string()))
        );
    }
}
