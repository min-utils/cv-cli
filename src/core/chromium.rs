use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::core::command::{run_command, short_stderr};
use crate::defaults_css::{NC, RED};
use crate::error::CvError;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Deserialize)]
struct ChromeJsonTarget {
    #[serde(rename = "type")]
    target_type: Option<String>,
    url: Option<String>,
    #[serde(rename = "webSocketDebuggerUrl")]
    ws_url: Option<String>,
}

pub fn calculate_viewport_size(width: f64, height: f64) -> Result<ViewportSize, CvError> {
    if !width.is_finite() || !height.is_finite() {
        return Err(CvError::cli(format!(
            "{RED}Error:{NC} Chromium returned invalid page dimensions."
        )));
    }
    Ok(ViewportSize {
        width: (width.ceil().max(1.0)) as u32,
        height: (height.ceil().max(1.0) + 32.0) as u32,
    })
}

pub fn parse_devtools_port(text: &str) -> Option<u16> {
    let re = Regex::new(r"DevTools listening on ws://(?:127\.0\.0\.1|localhost):(\d+)/").ok()?;
    let caps = re.captures(text)?;
    caps.get(1)?.as_str().parse().ok()
}

fn path_to_file_url(path: &str) -> String {
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| Path::new(path).to_path_buf());
    format!("file://{}", abs.to_string_lossy().replace(' ', "%20"))
}

async fn wait_for_devtools_port(stderr: tokio::process::ChildStderr) -> Result<u16, CvError> {
    let mut reader = BufReader::new(stderr).lines();
    let mut collected = String::new();
    while let Some(line) = reader.next_line().await? {
        collected.push_str(&line);
        collected.push('\n');
        if let Some(port) = parse_devtools_port(&collected) {
            return Ok(port);
        }
    }
    Err(CvError::command(
        "chromium",
        short_stderr(&collected, 8, 700),
        1,
    ))
}

async fn wait_for_page_ws_url(port: u16, page_url: &str) -> Result<String, CvError> {
    let endpoint = format!("http://127.0.0.1:{port}/json/list");
    let client = reqwest::Client::new();
    let start = Instant::now();

    while start.elapsed() < Duration::from_secs(5) {
        if let Ok(resp) = client.get(&endpoint).send().await {
            if let Ok(targets) = resp.json::<Vec<ChromeJsonTarget>>().await {
                if let Some(url) = targets.into_iter().find_map(|t| {
                    if t.target_type.as_deref() == Some("page")
                        && t.url.as_deref() == Some(page_url)
                    {
                        t.ws_url
                    } else {
                        None
                    }
                }) {
                    return Ok(url);
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    Err(CvError::command(
        "chromium",
        format!("Timed out waiting for DevTools page target: {page_url}"),
        1,
    ))
}

struct DevToolsSession {
    next_id: AtomicU64,
    write: futures_util::stream::SplitSink<
        tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
        Message,
    >,
    read: futures_util::stream::SplitStream<
        tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
    >,
}

impl DevToolsSession {
    async fn connect(ws_url: &str) -> Result<Self, CvError> {
        let (ws_stream, _) = connect_async(ws_url)
            .await
            .map_err(|e| CvError::command("chromium", format!("DevTools WebSocket failed: {e}"), 1))?;
        let (write, read) = ws_stream.split();
        Ok(Self {
            next_id: AtomicU64::new(1),
            write,
            read,
        })
    }

    async fn send(&mut self, method: &str, params: Value) -> Result<Value, CvError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let payload = json!({ "id": id, "method": method, "params": params });
        self.write
            .send(Message::Text(payload.to_string().into()))
            .await
            .map_err(|e| CvError::command("chromium", e.to_string(), 1))?;

        while let Some(msg) = self.read.next().await {
            let msg = msg.map_err(|e| CvError::command("chromium", e.to_string(), 1))?;
            if let Message::Text(text) = msg {
                let parsed: Value = serde_json::from_str(&text)
                    .map_err(|e| CvError::command("chromium", e.to_string(), 1))?;
                if parsed.get("id").and_then(Value::as_u64) == Some(id) {
                    if let Some(err) = parsed.get("error") {
                        return Err(CvError::command("chromium", err.to_string(), 1));
                    }
                    return Ok(parsed.get("result").cloned().unwrap_or(Value::Null));
                }
            }
        }

        Err(CvError::command(
            "chromium",
            "DevTools WebSocket closed before response",
            1,
        ))
    }
}

async fn wait_for_document_ready(session: &mut DevToolsSession) -> Result<(), CvError> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        let result = session
            .send(
                "Runtime.evaluate",
                json!({ "expression": "document.readyState", "returnByValue": true }),
            )
            .await?;
        if result
            .pointer("/result/value")
            .and_then(Value::as_str)
            == Some("complete")
        {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err(CvError::command(
        "chromium",
        "Timed out waiting for document.readyState=complete",
        1,
    ))
}

pub async fn capture_mhtml_screenshot(
    input: &str,
    output: &str,
    dry_run: bool,
    passthrough_args: &[String],
) -> Result<(), CvError> {
    let page_url = path_to_file_url(input);
    let mut base_args = vec![
        "chromium".to_string(),
        "--headless".to_string(),
        "--disable-gpu".to_string(),
        "--disable-dev-shm-usage".to_string(),
        "--hide-scrollbars".to_string(),
        "--remote-debugging-port=0".to_string(),
        "--remote-allow-origins=*".to_string(),
    ];

    if dry_run {
        base_args.extend(passthrough_args.iter().cloned());
        base_args.push(page_url);
        run_command(&base_args, true, false).await?;
        return Ok(());
    }

    let user_data_dir = tempfile::Builder::new().prefix("cv-chromium-").tempdir()?;
    let mut cmd = Command::new("chromium");
    cmd.args(&base_args[1..])
        .arg(format!("--user-data-dir={}", user_data_dir.path().display()))
        .args(passthrough_args)
        .arg(&page_url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| CvError::command("chromium", e.to_string(), 1))?;

    let result = async {
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| CvError::command("chromium", "Failed to capture stderr", 1))?;
        let port = wait_for_devtools_port(stderr).await?;
        let ws_url = wait_for_page_ws_url(port, &page_url).await?;
        let mut session = DevToolsSession::connect(&ws_url).await?;

        session.send("Page.enable", json!({})).await?;
        wait_for_document_ready(&mut session).await?;
        session
            .send(
                "Runtime.evaluate",
                json!({
                    "expression": "document.fonts ? document.fonts.ready : Promise.resolve()",
                    "awaitPromise": true
                }),
            )
            .await?;

        let metrics = session.send("Page.getLayoutMetrics", json!({})).await?;
        let width = metrics
            .pointer("/contentSize/width")
            .and_then(Value::as_f64)
            .unwrap_or(f64::NAN);
        let height = metrics
            .pointer("/contentSize/height")
            .and_then(Value::as_f64)
            .unwrap_or(f64::NAN);
        let viewport = calculate_viewport_size(width, height)?;

        session
            .send(
                "Emulation.setDeviceMetricsOverride",
                json!({
                    "width": viewport.width,
                    "height": viewport.height,
                    "deviceScaleFactor": 1,
                    "mobile": false
                }),
            )
            .await?;

        let screenshot = session
            .send(
                "Page.captureScreenshot",
                json!({
                    "format": "png",
                    "fromSurface": true,
                    "clip": {
                        "x": 0,
                        "y": 0,
                        "width": viewport.width,
                        "height": viewport.height,
                        "scale": 1
                    }
                }),
            )
            .await?;

        let data = screenshot
            .get("data")
            .and_then(Value::as_str)
            .ok_or_else(|| CvError::command("chromium", "Missing screenshot data", 1))?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|e| CvError::command("chromium", e.to_string(), 1))?;
        tokio::fs::write(output, bytes).await?;
        Ok(())
    }
    .await;

    let _ = child.kill().await;
    let _ = child.wait().await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_devtools_port_and_calculates_viewport() {
        let log = "DevTools listening on ws://127.0.0.1:45678/devtools/browser/abc";
        assert_eq!(parse_devtools_port(log), Some(45678));
        assert_eq!(
            calculate_viewport_size(800.2, 1200.1).unwrap(),
            ViewportSize {
                width: 801,
                height: 1233
            }
        );
        assert!(calculate_viewport_size(f64::NAN, 100.0).is_err());
    }
}
