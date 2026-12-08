//! An in-repo mock of the MCP server on 127.0.0.1, written by hand on a
//! Tokio TcpListener (HTTP/1.1, one request per connection). It answers from
//! the invented fixtures in tests/fixtures and records every request. It
//! never contacts anything else.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Map, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// How the mock answers.
#[derive(Clone, Debug)]
pub enum Mode {
    /// Answers from the fixtures.
    Ok,
    /// tools/call: a RATE_LIMITED tool error with Retry-After; other methods
    /// but ping: JSON-RPC -32000.
    RateLimited,
    /// tools/call: a tool error with this code and details.
    ToolError(String, Value),
    /// HTTP 503 with a plain JSON body and Retry-After.
    Http503,
    /// HTTP 401, as for a key the server does not accept.
    Http401,
    /// HTTP 200 with a body that is not JSON.
    Malformed,
    /// HTTP 400 with JSON-RPC error -32700.
    Http400,
    /// HTTP 302 to this address.
    Redirect(String),
    /// HTTP 200 with a chunked body over 8 MB and no Content-Length.
    Oversized,
    /// HTTP 202 and no body, as for a notification.
    Accepted,
    /// One fixed answer: status, body, extra headers, a declared length.
    Canned {
        status: u16,
        body: String,
        headers: Vec<(String, String)>,
        declared_length: Option<usize>,
    },
    /// HTTP 200 with a Content-Length, the first bytes of the body, then
    /// nothing until the client goes away.
    Stall,
    /// HTTP 200 with Content-Length 40, then one byte every 200 ms.
    Drip,
}

/// One request as received.
#[derive(Clone, Debug)]
pub struct Recorded {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Value>,
}

impl Recorded {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// params.arguments of a tools/call request.
    pub fn arguments(&self) -> Map<String, Value> {
        self.body.as_ref().unwrap()["params"]["arguments"]
            .as_object()
            .expect("arguments is an object")
            .clone()
    }

    pub fn rpc_method(&self) -> &str {
        self.body.as_ref().unwrap()["method"].as_str().unwrap()
    }

    pub fn tool_name(&self) -> &str {
        self.body.as_ref().unwrap()["params"]["name"]
            .as_str()
            .unwrap()
    }
}

struct State {
    mode: Mode,
    requests: Vec<Recorded>,
    /// Connections whose client went away before the answer was complete.
    abandoned: usize,
}

pub struct MockServer {
    pub url: String,
    state: Arc<Mutex<State>>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl MockServer {
    pub async fn start() -> MockServer {
        Self::with_mode(Mode::Ok).await
    }

    pub async fn with_mode(mode: Mode) -> MockServer {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(Mutex::new(State {
            mode,
            requests: Vec::new(),
            abandoned: 0,
        }));
        let shared = state.clone();
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(handle(stream, shared.clone()));
            }
        });
        MockServer {
            url: format!("http://127.0.0.1:{port}/mcp"),
            state,
            task,
        }
    }

    /// A canned answer.
    pub async fn canned(status: u16, body: &str) -> MockServer {
        Self::with_mode(canned(status, body, &[], None)).await
    }

    pub fn set_mode(&self, mode: Mode) {
        self.state.lock().unwrap().mode = mode;
    }

    /// Back to Ok, with no requests recorded.
    pub fn reset(&self) {
        let mut state = self.state.lock().unwrap();
        state.mode = Mode::Ok;
        state.requests.clear();
        state.abandoned = 0;
    }

    pub fn requests(&self) -> Vec<Recorded> {
        self.state.lock().unwrap().requests.clone()
    }

    pub fn count(&self) -> usize {
        self.state.lock().unwrap().requests.len()
    }

    pub fn abandoned(&self) -> usize {
        self.state.lock().unwrap().abandoned
    }

    /// The single request recorded; fails when there was not exactly one.
    pub fn only_request(&self) -> Recorded {
        let all = self.requests();
        assert_eq!(all.len(), 1, "want exactly 1 request, got {}", all.len());
        all.into_iter().next().unwrap()
    }
}

pub fn canned(
    status: u16,
    body: &str,
    headers: &[(&str, &str)],
    declared_length: Option<usize>,
) -> Mode {
    Mode::Canned {
        status,
        body: body.to_string(),
        headers: headers
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        declared_length,
    }
}

/// The parsed tests/fixtures/<name>.json.
pub fn fixture(name: &str) -> Value {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures"]
        .iter()
        .collect::<PathBuf>()
        .join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("no fixture {name}"));
    serde_json::from_str(&text).unwrap()
}

/// A tools/call answer around this structured content.
pub fn tool_answer(structured: &str) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","id":1,"result":{{"content":[{{"type":"text","text":"see structuredContent"}}],"structuredContent":{structured},"isError":false,"_meta":{{"correlation_id":"corr_test"}}}}}}"#
    )
}

fn rpc_result(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn rpc_error(id: &Value, code: i64, message: &str, data: Option<Value>) -> Value {
    let mut error = json!({"code": code, "message": message});
    if let Some(data) = data {
        error["data"] = data;
    }
    json!({"jsonrpc": "2.0", "id": id, "error": error})
}

fn tool_error(id: &Value, code: &str, details: Value) -> Value {
    let structured = json!({"error": {
        "code": code,
        "message": format!("Mock tool error {code}."),
        "retryable": obo_travel::codes::is_retryable(code),
        "suggested_action": "Mock suggested action.",
        "details": details,
    }});
    rpc_result(
        id,
        json!({
            "content": [{"type": "text", "text": structured.to_string()}],
            "structuredContent": structured,
            "isError": true,
            "_meta": {"correlation_id": "corr_mock_error"},
        }),
    )
}

/// Reads one request: head and a Content-Length body.
async fn read_request(
    stream: &mut TcpStream,
) -> Option<(String, String, Vec<(String, String)>, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_string();
    let path = first.next()?.to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect();
    let length: usize = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < length {
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    Some((method, path, headers, body))
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        302 => "Found",
        400 => "Bad Request",
        401 => "Unauthorized",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Status",
    }
}

fn head(status: u16, headers: &[(String, String)], length: Option<usize>) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 {status} {}\r\nConnection: close\r\n",
        reason(status)
    );
    for (k, v) in headers {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    match length {
        Some(n) => out.push_str(&format!("Content-Length: {n}\r\n")),
        None => out.push_str("Transfer-Encoding: chunked\r\n"),
    }
    out.push_str("\r\n");
    out.into_bytes()
}

async fn send(stream: &mut TcpStream, status: u16, headers: &[(&str, &str)], body: &[u8]) {
    let headers: Vec<(String, String)> = headers
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let mut out = head(status, &headers, Some(body.len()));
    out.extend_from_slice(body);
    let _ = stream.write_all(&out).await;
    let _ = stream.shutdown().await;
}

async fn send_json(stream: &mut TcpStream, status: u16, headers: &[(&str, &str)], payload: &Value) {
    let mut all = vec![("Content-Type", "application/json")];
    all.extend_from_slice(headers);
    send(stream, status, &all, payload.to_string().as_bytes()).await;
}

/// Waits until the client closes the connection (at most 10 s); true when it did.
async fn client_went_away(stream: &mut TcpStream) -> bool {
    let mut byte = [0u8; 64];
    loop {
        match tokio::time::timeout(Duration::from_secs(10), stream.read(&mut byte)).await {
            Ok(Ok(0)) | Ok(Err(_)) => return true,
            Ok(Ok(_)) => continue,
            Err(_) => return false,
        }
    }
}

async fn handle(mut stream: TcpStream, state: Arc<Mutex<State>>) {
    let Some((method, path, headers, raw)) = read_request(&mut stream).await else {
        return;
    };
    let body: Option<Value> = serde_json::from_slice(&raw).ok().filter(Value::is_object);
    let mode = {
        let mut s = state.lock().unwrap();
        s.requests.push(Recorded {
            method: method.clone(),
            path: path.clone(),
            headers,
            body: body.clone(),
        });
        s.mode.clone()
    };

    match &mode {
        Mode::Canned {
            status,
            body,
            headers,
            declared_length,
        } => {
            let mut out = head(
                *status,
                headers,
                Some(declared_length.unwrap_or(body.len())),
            );
            out.extend_from_slice(body.as_bytes());
            let _ = stream.write_all(&out).await;
            let _ = stream.shutdown().await;
            return;
        }
        Mode::Stall => {
            let full = tool_answer(r#"{"hotel":{"name":"X"}}"#);
            let mut out = head(200, &[], Some(full.len()));
            out.extend_from_slice(&full.as_bytes()[..10]);
            let _ = stream.write_all(&out).await;
            if client_went_away(&mut stream).await {
                state.lock().unwrap().abandoned += 1;
            }
            return;
        }
        Mode::Drip => {
            let _ = stream.write_all(&head(200, &[], Some(40))).await;
            for _ in 0..40 {
                if stream.write_all(b" ").await.is_err() {
                    state.lock().unwrap().abandoned += 1;
                    return;
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            return;
        }
        _ => {}
    }

    if method != "POST" {
        return send(&mut stream, 405, &[], b"").await;
    }
    if path != "/mcp" {
        return send(&mut stream, 404, &[], b"").await;
    }
    match &mode {
        Mode::Redirect(location) => {
            return send(&mut stream, 302, &[("Location", location)], b"").await
        }
        Mode::Http503 => {
            let payload =
                json!({"error": {"code": "UNAVAILABLE", "message": "Down for maintenance."}});
            return send_json(&mut stream, 503, &[("Retry-After", "90")], &payload).await;
        }
        Mode::Http401 => {
            let payload = json!({"error": {"code": "INVALID_API_KEY", "message": "Unknown key."}});
            return send_json(&mut stream, 401, &[], &payload).await;
        }
        Mode::Http400 => {
            return send_json(
                &mut stream,
                400,
                &[],
                &rpc_error(&Value::Null, -32700, "Parse error", None),
            )
            .await
        }
        Mode::Accepted => return send(&mut stream, 202, &[], b"").await,
        _ => {}
    }
    let Some(body) = body else {
        return send_json(
            &mut stream,
            400,
            &[],
            &rpc_error(&Value::Null, -32700, "Parse error", None),
        )
        .await;
    };
    let Some(rpc_method) = body.get("method").and_then(Value::as_str) else {
        return send_json(
            &mut stream,
            400,
            &[],
            &rpc_error(&Value::Null, -32600, "Invalid Request", None),
        )
        .await;
    };
    let Some(id) = body.get("id") else {
        return send(&mut stream, 202, &[], b"").await;
    };
    match &mode {
        Mode::Malformed => {
            return send(
                &mut stream,
                200,
                &[("Content-Type", "application/json")],
                b"{this is not json",
            )
            .await
        }
        Mode::Oversized => {
            let _ = stream
                .write_all(&head(
                    200,
                    &[("Content-Type".into(), "application/json".into())],
                    None,
                ))
                .await;
            let chunk = vec![b' '; 64 * 1024];
            for _ in 0..(8 * 1024 * 1024 / chunk.len() + 1) {
                let mut piece = format!("{:x}\r\n", chunk.len()).into_bytes();
                piece.extend_from_slice(&chunk);
                piece.extend_from_slice(b"\r\n");
                if stream.write_all(&piece).await.is_err() {
                    return;
                }
            }
            let _ = stream.write_all(b"0\r\n\r\n").await;
            let _ = stream.shutdown().await;
            return;
        }
        _ => {}
    }
    let params = body.get("params").cloned().unwrap_or_else(|| json!({}));
    if matches!(mode, Mode::RateLimited) && rpc_method != "tools/call" && rpc_method != "ping" {
        let payload = rpc_error(
            id,
            -32000,
            "Rate limit reached.",
            Some(json!({"code": "RATE_LIMITED", "retry_after_seconds": 42})),
        );
        return send_json(&mut stream, 200, &[], &payload).await;
    }
    let payload = match rpc_method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str);
            let version = asked
                .filter(|v| obo_travel::PROTOCOL_VERSIONS.contains(v))
                .unwrap_or("2025-06-18");
            rpc_result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "obo-travel-mock", "version": "0.0.0"},
                    "instructions": "Mock server for tests. Read only.",
                }),
            )
        }
        "ping" => rpc_result(id, json!({})),
        "tools/list" => rpc_result(id, fixture("tools_list")),
        "tools/call" => match &mode {
            Mode::RateLimited => {
                let payload = tool_error(id, "RATE_LIMITED", json!({"retry_after_seconds": 30}));
                return send_json(&mut stream, 200, &[("Retry-After", "30")], &payload).await;
            }
            Mode::ToolError(code, details) => tool_error(id, code, details.clone()),
            _ => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                if obo_travel::TOOL_NAMES.contains(&name) {
                    let data = fixture(name);
                    rpc_result(
                        id,
                        json!({
                            "content": [{"type": "text", "text": data.to_string()}],
                            "structuredContent": data,
                            "isError": false,
                            "_meta": {"correlation_id": "corr_mock_0001"},
                        }),
                    )
                } else {
                    tool_error(id, "INVALID_INPUT", json!({"tool": name}))
                }
            }
        },
        _ => rpc_error(id, -32601, "Method not found", None),
    };
    send_json(&mut stream, 200, &[], &payload).await;
}
