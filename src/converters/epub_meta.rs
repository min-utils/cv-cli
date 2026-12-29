use regex::Regex;
use serde::Serialize;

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
