//! Minimal hand-rolled HTTP/1.1 test server for integration tests.
//! No extra dependencies: plain `TcpListener` + manual request parsing.
//! Each test starts its own server on 127.0.0.1 with a handler closure, so
//! tests are independent and deterministic. Responses always close the
//! connection (`Connection: close`), which keeps the server trivial.

// `Request::method`/`body` and `Response::without_content_length` are part
// of the harness API for later milestones (M1.3 range/no-length tests);
// allow them to stay unused until then so clippy -D warnings stays green.
#![allow(dead_code)]

use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

pub struct Request {
    pub method: String,
    pub path: String,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Delay before the response is written (for stalled-response tests).
    pub delay: Duration,
    /// When true, no Content-Length header is sent and the body ends when
    /// the connection closes (for missing-Content-Length tests).
    pub omit_content_length: bool,
    /// When set, the body is sent as these (chunk, delay-before-chunk) pairs
    /// instead of a single write, with Content-Length equal to the total.
    /// Used to seed partial downloads: send the first chunk, stall, and let
    /// the test cancel before the rest arrives.
    pub chunks: Option<Vec<(Vec<u8>, Duration)>>,
}

impl Response {
    pub fn new(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: body.into(),
            delay: Duration::ZERO,
            omit_content_length: false,
            chunks: None,
        }
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    pub fn delayed(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    pub fn without_content_length(mut self) -> Self {
        self.omit_content_length = true;
        self
    }

    pub fn chunked(mut self, chunks: Vec<(Vec<u8>, Duration)>) -> Self {
        self.chunks = Some(chunks);
        self
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        206 => "Partial Content",
        302 => "Found",
        404 => "Not Found",
        416 => "Range Not Satisfiable",
        500 => "Internal Server Error",
        _ => "Status",
    }
}

pub struct TestServer {
    pub addr: SocketAddr,
    handle: JoinHandle<()>,
}

impl TestServer {
    pub async fn start<F>(handler: F) -> Self
    where
        F: Fn(&Request) -> Response + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handler = std::sync::Arc::new(handler);
        let handle = tokio::spawn(async move {
            loop {
                let Ok((socket, _)) = listener.accept().await else {
                    return;
                };
                let handler = handler.clone();
                tokio::spawn(async move {
                    let _ = handle_connection(socket, handler.as_ref()).await;
                });
            }
        });
        Self { addr, handle }
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}{}", self.addr, path)
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn handle_connection<F>(mut socket: tokio::net::TcpStream, handler: &F) -> std::io::Result<()>
where
    F: Fn(&Request) -> Response,
{
    // Read the request head (up to 64 KiB).
    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = socket.read(&mut buf).await?;
        if n == 0 {
            return Ok(());
        }
        raw.extend_from_slice(&buf[..n]);
        if raw.windows(4).any(|w| w == b"\r\n\r\n") || raw.len() > 65536 {
            break;
        }
    }
    let head_end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| i + 4)
        .unwrap_or(raw.len());
    let head = String::from_utf8_lossy(&raw[..head_end]).into_owned();
    let mut lines = head.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_owned();
    let path = parts.next().unwrap_or("/").to_owned();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
    // Read the request body, if any.
    let content_length: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut body = raw[head_end..].to_vec();
    while body.len() < content_length {
        let n = socket.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&buf[..n]);
    }
    body.truncate(content_length);

    let request = Request {
        method,
        path,
        headers,
        body,
    };
    let response = handler(&request);
    if !response.delay.is_zero() {
        tokio::time::sleep(response.delay).await;
    }
    let total_len = match &response.chunks {
        Some(chunks) => chunks.iter().map(|(c, _)| c.len()).sum(),
        None => response.body.len(),
    };
    let mut out = format!(
        "HTTP/1.1 {} {}\r\n",
        response.status,
        reason(response.status)
    );
    for (name, value) in &response.headers {
        out.push_str(&format!("{name}: {value}\r\n"));
    }
    if !response.omit_content_length {
        out.push_str(&format!("Content-Length: {total_len}\r\n"));
    }
    out.push_str("Connection: close\r\n\r\n");
    socket.write_all(out.as_bytes()).await?;
    match response.chunks {
        Some(chunks) => {
            for (chunk, delay) in chunks {
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                socket.write_all(&chunk).await?;
                socket.flush().await?;
            }
        }
        None => {
            socket.write_all(&response.body).await?;
        }
    }
    socket.flush().await?;
    socket.shutdown().await?;
    Ok(())
}
