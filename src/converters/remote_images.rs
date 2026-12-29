use std::collections::HashMap;
use std::path::Path;

use md5::{Digest, Md5};
use regex::Regex;

const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/122.0.0.0 Safari/537.36";

fn remote_image_re() -> Regex {
    Regex::new(r"!\[([^\]]*)\]\((https?://[^\s\)]+)\)").unwrap()
}

pub fn has_remote_images(content: &str) -> bool {
    remote_image_re().is_match(content)
}

fn ext_from_content_type(content_type: Option<&str>) -> &'static str {
    let Some(ct) = content_type else {
        return "jpg";
    };
    let mime = ct.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    if mime.contains("jpeg") || mime.contains("jpg") {
        "jpg"
    } else if mime.contains("png") {
        "png"
    } else if mime.contains("webp") {
        "webp"
    } else if mime.contains("gif") {
        "gif"
    } else if mime.contains("svg") {
        "svg"
    } else {
        "jpg"
    }
}

async fn download_remote_image(client: &reqwest::Client, url: &str, dest_dir: &Path) -> Option<String> {
    let resp = client
        .get(url)
        .header("User-Agent", DEFAULT_USER_AGENT)
        .header(
            "Accept",
            "image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8",
        )
        .send()
        .await
        .ok()?;

    if !resp.status().is_success() {
        return None;
    }

    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    if let Some(ref mime) = ct {
        if !mime.starts_with("image/") {
            return None;
        }
    }

    let bytes = resp.bytes().await.ok()?;
    if bytes.is_empty() {
        return None;
    }

    let ext = ext_from_content_type(ct.as_deref());
    let mut hasher = Md5::new();
    hasher.update(url.as_bytes());
    let hash: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let filename = format!("remote_{}.{ext}", &hash[..12]);
    let file_path = dest_dir.join(filename);
    tokio::fs::write(&file_path, bytes).await.ok()?;
    Some(file_path.to_string_lossy().into_owned())
}

pub async fn preprocess_remote_images(content: &str, cache_dir: &Path) -> String {
    let re = remote_image_re();
    let urls: Vec<String> = re
        .captures_iter(content)
        .map(|c| c.get(2).unwrap().as_str().to_string())
        .collect();
    if urls.is_empty() {
        return content.to_string();
    }

    let client = reqwest::Client::new();
    let mut url_map: HashMap<String, String> = HashMap::new();
    for url in urls {
        if !url_map.contains_key(&url) {
            if let Some(local) = download_remote_image(&client, &url, cache_dir).await {
                url_map.insert(url, local);
            }
        }
    }

    if url_map.is_empty() {
        return content.to_string();
    }

    re.replace_all(content, |caps: &regex::Captures| {
        let alt = caps.get(1).unwrap().as_str();
        let url = caps.get(2).unwrap().as_str();
        if let Some(local) = url_map.get(url) {
            format!("![{alt}]({local})")
        } else {
            caps.get(0).unwrap().as_str().to_string()
        }
    })
    .into_owned()
}
