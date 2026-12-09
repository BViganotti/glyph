//! Loopback HTTP/SSE Studio server.

use std::io::{self, Write};
use std::net::{TcpListener, TcpStream};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::assets;
use crate::http::{read_request, Request, Response};
use crate::json::Json;
use crate::project::{ApiFailure, Project};
use crate::token::{constant_time_eq, random_token};

pub const MAX_CONNECTIONS: usize = 64;
pub const MAX_SUBSCRIBERS: usize = 16;

pub struct AppState {
    pub project: Mutex<Project>,
    pub token: String,
    pub port: u16,
    subscribers: Mutex<Vec<(u64, mpsc::SyncSender<String>)>>,
    next_subscriber: AtomicU64,
    active_connections: AtomicUsize,
}

impl AppState {
    fn project(&self) -> std::sync::MutexGuard<'_, Project> {
        self.project
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn revision(&self) -> u64 {
        self.project().revision
    }

    fn broadcast(&self) {
        let revision = self.revision();
        let value = Json::object([("revision".into(), Json::number(revision as f64))]);
        let payload = match value.to_string() {
            Ok(json) => format!("event: state\ndata: {json}\n\n"),
            Err(_) => return,
        };
        let mut subscribers = self
            .subscribers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        subscribers.retain(|(_, sender)| match sender.try_send(payload.clone()) {
            Ok(()) | Err(mpsc::TrySendError::Full(_)) => true,
            Err(mpsc::TrySendError::Disconnected(_)) => false,
        });
    }
}

pub struct Studio {
    listener: TcpListener,
    state: Arc<AppState>,
}

impl Studio {
    pub fn bind(port: u16) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let address = listener.local_addr()?;
        let token = random_token();
        let project = Project::new().map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("could not build the demo project: {error}"),
            )
        })?;
        let state = Arc::new(AppState {
            project: Mutex::new(project),
            token: token.clone(),
            port: address.port(),
            subscribers: Mutex::new(Vec::new()),
            next_subscriber: AtomicU64::new(1),
            active_connections: AtomicUsize::new(0),
        });
        Ok(Self { listener, state })
    }

    #[must_use]
    pub fn port(&self) -> u16 {
        self.state.port
    }

    #[must_use]
    pub fn token(&self) -> &str {
        &self.state.token
    }

    #[must_use]
    pub fn url(&self) -> String {
        format!(
            "http://127.0.0.1:{}/?token={}",
            self.state.port, self.state.token
        )
    }

    #[must_use]
    pub fn state(&self) -> Arc<AppState> {
        Arc::clone(&self.state)
    }

    pub fn run(self) -> io::Result<()> {
        let state = Arc::clone(&self.state);
        for stream in self.listener.incoming() {
            let stream = match stream {
                Ok(stream) => stream,
                Err(error) => {
                    if error.kind() == io::ErrorKind::Interrupted {
                        continue;
                    }
                    eprintln!("glyph: accept failed: {error}");
                    continue;
                }
            };
            if state.active_connections.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                state.active_connections.fetch_sub(1, Ordering::SeqCst);
                let mut stream = stream;
                let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                let _ = Response::error(503, "Service Unavailable", "too many connections")
                    .write_to(&mut stream);
                continue;
            }
            let state = Arc::clone(&state);
            let failure_state = Arc::clone(&state);
            let spawn = thread::Builder::new()
                .name("glyph-http".into())
                .spawn(move || {
                    let _guard = ActiveGuard(Arc::clone(&state));
                    let result = catch_unwind(AssertUnwindSafe(|| {
                        let _ = handle_connection(stream, &state);
                    }));
                    if result.is_err() {
                        // A handler panic must never take down the accept
                        // loop. The response socket is already consumed.
                    }
                });
            if spawn.is_err() {
                failure_state
                    .active_connections
                    .fetch_sub(1, Ordering::SeqCst);
            }
        }
        Ok(())
    }
}

struct ActiveGuard(Arc<AppState>);

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.active_connections.fetch_sub(1, Ordering::SeqCst);
    }
}

fn handle_connection(mut stream: TcpStream, state: &Arc<AppState>) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let _ = stream.set_nodelay(true);
    let request = match read_request(&mut stream) {
        Ok(request) => request,
        Err(error) => {
            let status = match error {
                crate::http::HttpError::HeaderTooLarge => {
                    (431, "Request Header Fields Too Large")
                }
                crate::http::HttpError::BodyTooLarge => (413, "Payload Too Large"),
                crate::http::HttpError::UnsupportedMethod => (405, "Method Not Allowed"),
                _ => (400, "Bad Request"),
            };
            return Response::error(status.0, status.1, &error.to_string())
                .write_to(&mut stream);
        }
    };
    dispatch(request, state, &mut stream)
}

fn dispatch(
    request: Request,
    state: &Arc<AppState>,
    stream: &mut TcpStream,
) -> io::Result<()> {
    if !host_allowed(&request, state.port) {
        return Response::error(421, "Misdirected Request", "unexpected Host header")
            .write_to(stream);
    }
    if request.path == "/favicon.ico" && request.method == crate::http::Method::Get {
        return Response::new(204, "No Content", "image/svg+xml", Vec::new())
            .write_to(stream);
    }
    if !authorized(&request, &state.token) {
        return Response::error(401, "Unauthorized", "missing or invalid token")
            .write_to(stream);
    }
    let method = request.method;
    match (method, request.path.as_str()) {
        (crate::http::Method::Get, "/") | (crate::http::Method::Get, "/index.html") => {
            Response::html(assets::index_with_token(&state.token)).write_to(stream)
        }
        (crate::http::Method::Get, "/app.js") => {
            Response::new(200, "OK", "text/javascript; charset=utf-8", assets::APP_JS)
                .write_to(stream)
        }
        (crate::http::Method::Get, "/style.css") => {
            Response::new(200, "OK", "text/css; charset=utf-8", assets::STYLE_CSS)
                .write_to(stream)
        }
        (crate::http::Method::Get, "/favicon.svg") => {
            Response::new(200, "OK", "image/svg+xml", assets::FAVICON_SVG).write_to(stream)
        }
        (crate::http::Method::Get, "/api/health") => {
            let revision = state.revision();
            let value = Json::object([
                ("ok".into(), Json::Bool(true)),
                ("revision".into(), Json::number(revision as f64)),
            ]);
            Response::json(200, "OK", &value).write_to(stream)
        }
        (crate::http::Method::Get, "/api/state") => {
            let value = state.project().state_json();
            Response::json(200, "OK", &value).write_to(stream)
        }
        (crate::http::Method::Get, "/api/glyph") => {
            let gid = match request
                .query_param("gid")
                .and_then(|gid| gid.parse::<u16>().ok())
            {
                Some(gid) => gid,
                None => {
                    return Response::error(400, "Bad Request", "gid is required")
                        .write_to(stream)
                }
            };
            match state.project().glyph_json(gid) {
                Ok(value) => Response::json(200, "OK", &value).write_to(stream),
                Err(error) => api_error(error).write_to(stream),
            }
        }
        (crate::http::Method::Get, "/api/export.ttf")
        | (crate::http::Method::Get, "/api/export") => match state.project().export() {
            Ok(bytes) => {
                let mut response = Response::new(200, "OK", "font/ttf", bytes);
                response.extra_headers.push((
                    "Content-Disposition".into(),
                    "attachment; filename=\"GlyphSans.ttf\"".into(),
                ));
                response.write_to(stream)
            }
            Err(error) => api_error(error).write_to(stream),
        },
        (crate::http::Method::Get, "/api/events") => handle_events(stream, state),
        (crate::http::Method::Post, path) => handle_post(&request, path, state, stream),
        _ => {
            if request.path.starts_with("/api/") {
                Response::error(404, "Not Found", "unknown API route").write_to(stream)
            } else {
                Response::error(404, "Not Found", "not found").write_to(stream)
            }
        }
    }
}

fn handle_post(
    request: &Request,
    path: &str,
    state: &Arc<AppState>,
    stream: &mut TcpStream,
) -> io::Result<()> {
    if !origin_allowed(request, state.port) {
        return Response::error(403, "Forbidden", "cross-origin request rejected")
            .write_to(stream);
    }
    if request.content_type() != Some("application/json") {
        return Response::error(415, "Unsupported Media Type", "expected application/json")
            .write_to(stream);
    }
    let body = match request.json_body() {
        Ok(body) => body,
        Err(_) => {
            return Response::error(400, "Bad Request", "request body is not valid JSON")
                .write_to(stream)
        }
    };
    let result = match path {
        "/api/glyph" => mutate(state, &body, Project::edit_glyph),
        "/api/glyph/new" => mutate(state, &body, Project::add_glyph),
        "/api/metrics" => mutate(state, &body, Project::update_metrics),
        "/api/axis" => mutate(state, &body, Project::update_axis),
        "/api/shape" => {
            let result = state.project().shape_json(&body);
            return match result {
                Ok(value) => Response::json(200, "OK", &value).write_to(stream),
                Err(error) => api_error(error).write_to(stream),
            };
        }
        "/api/undo" => {
            let result = state.project().undo();
            return match result {
                Ok(value) => {
                    state.broadcast();
                    Response::json(200, "OK", &value).write_to(stream)
                }
                Err(error) => api_error(error).write_to(stream),
            };
        }
        "/api/redo" => {
            let result = state.project().redo();
            return match result {
                Ok(value) => {
                    state.broadcast();
                    Response::json(200, "OK", &value).write_to(stream)
                }
                Err(error) => api_error(error).write_to(stream),
            };
        }
        _ => {
            return Response::error(404, "Not Found", "unknown API route").write_to(stream)
        }
    };
    match result {
        Ok(value) => Response::json(200, "OK", &value).write_to(stream),
        Err(error) => api_error(error).write_to(stream),
    }
}

fn mutate(
    state: &Arc<AppState>,
    body: &Json,
    operation: fn(&mut Project, &Json) -> Result<Json, ApiFailure>,
) -> Result<Json, ApiFailure> {
    let value = {
        let mut project = state.project();
        let value = operation(&mut project, body)?;
        value
    };
    state.broadcast();
    Ok(value)
}

fn api_error(error: ApiFailure) -> Response {
    let reason = match error.status {
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Entity",
        413 => "Payload Too Large",
        _ => "Error",
    };
    Response::error(error.status, reason, &error.message)
}

fn host_allowed(request: &Request, port: u16) -> bool {
    match request.header("host") {
        None => true,
        Some(host) => {
            host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}")
        }
    }
}

fn origin_allowed(request: &Request, port: u16) -> bool {
    match request.header("origin") {
        None => true,
        Some(origin) => {
            origin == format!("http://127.0.0.1:{port}")
                || origin == format!("http://localhost:{port}")
        }
    }
}

fn authorized(request: &Request, token: &str) -> bool {
    request
        .header("x-glyph-token")
        .is_some_and(|candidate| constant_time_eq(candidate, token))
        || request
            .query_param("token")
            .is_some_and(|candidate| constant_time_eq(candidate, token))
}

fn handle_events(stream: &mut TcpStream, state: &Arc<AppState>) -> io::Result<()> {
    let (sender, receiver) = mpsc::sync_channel::<String>(8);
    let id = state.next_subscriber.fetch_add(1, Ordering::SeqCst);
    {
        let mut subscribers = state
            .subscribers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if subscribers.len() >= MAX_SUBSCRIBERS {
            return Response::error(
                503,
                "Service Unavailable",
                "too many event subscribers",
            )
            .write_to(stream);
        }
        subscribers.push((id, sender));
    }
    let revision = state.revision();
    let hello = Json::object([("revision".into(), Json::number(revision as f64))]);
    let hello = match hello.to_string() {
        Ok(json) => json,
        Err(_) => return Ok(()),
    };
    stream.write_all(
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\n\
          Cache-Control: no-store\r\nConnection: keep-alive\r\n\
          X-Accel-Buffering: no\r\nX-Content-Type-Options: nosniff\r\n\r\n",
    )?;
    stream.write_all(format!("event: hello\ndata: {hello}\n\n").as_bytes())?;
    stream.flush()?;
    loop {
        match receiver.recv_timeout(Duration::from_secs(15)) {
            Ok(payload) => {
                if stream.write_all(payload.as_bytes()).is_err() || stream.flush().is_err()
                {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if stream.write_all(b": keepalive\n\n").is_err() || stream.flush().is_err()
                {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    if let Ok(mut subscribers) = state.subscribers.lock() {
        subscribers.retain(|(subscriber, _)| *subscriber != id);
    }
    Ok(())
}

/// Open the default browser without going through a shell. Failures are
/// non-fatal: the URL is already printed.
pub fn open_browser(url: &str) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = std::process::Command::new("open");
        command.arg(url);
        command
    };
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = std::process::Command::new("cmd");
        command.args(["/C", "start", "", url]);
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(url);
        command
    };
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    Ok(())
}

/// Parse a JSON error body for tests.
pub fn error_message(body: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(body).ok()?;
    let json = Json::parse(text).ok()?;
    json.get("error").and_then(Json::as_str).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn start() -> (u16, String, Arc<AppState>) {
        let studio = Studio::bind(0).expect("bind");
        let port = studio.port();
        let token = studio.token().to_string();
        let state = studio.state();
        thread::spawn(move || {
            let _ = studio.run();
        });
        (port, token, state)
    }

    fn request(port: u16, text: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("timeout");
        stream.write_all(text.as_bytes()).expect("write");
        let mut response = Vec::new();
        let _ = stream.read_to_end(&mut response);
        String::from_utf8_lossy(&response).to_string()
    }

    #[test]
    fn serves_state_with_token_and_rejects_without() {
        let (port, token, _state) = start();
        let good = request(
            port,
            &format!(
                "GET /api/state HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Glyph-Token: {token}\r\n\r\n"
            ),
        );
        assert!(good.starts_with("HTTP/1.1 200"), "{good}");
        assert!(good.contains("Glyph Sans"));
        let bad = request(
            port,
            &format!("GET /api/state HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
        );
        assert!(bad.starts_with("HTTP/1.1 401"), "{bad}");
        let wrong_host = request(
            port,
            &format!("GET /api/state HTTP/1.1\r\nHost: evil.test\r\nX-Glyph-Token: {token}\r\n\r\n"),
        );
        assert!(wrong_host.starts_with("HTTP/1.1 421"), "{wrong_host}");
    }

    #[test]
    fn serves_the_editor_assets() {
        let (port, token, _state) = start();
        let page = request(
            port,
            &format!("GET /?token={token} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
        );
        assert!(page.contains("<!doctype html>"));
        assert!(page.contains(&token));
        let js = request(
            port,
            &format!(
                "GET /app.js?token={token} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
            ),
        );
        assert!(js.contains("text/javascript"));
        let unauth = request(
            port,
            &format!("GET /app.js HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
        );
        assert!(unauth.starts_with("HTTP/1.1 401"));
    }

    #[test]
    fn edits_glyphs_and_broadcasts_revisions() {
        let (port, token, state) = start();
        let gid = state.project().font.cmap.lookup('A').expect("A");
        let glyph = state.project().glyph_json(gid).expect("glyph");
        let body = glyph.to_string().expect("json");
        let response = request(
            port,
            &format!(
                "POST /api/glyph HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nX-Glyph-Token: {token}\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            ),
        );
        assert!(response.starts_with("HTTP/1.1 200"), "{response}");
        assert!(state.revision() >= 2);
        let export = request(
            port,
            &format!(
                "GET /api/export.ttf?token={token} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
            ),
        );
        assert!(export.starts_with("HTTP/1.1 200"));
        assert!(export.contains("font/ttf"));
    }

    #[test]
    fn rejects_cross_origin_and_wrong_content_type() {
        let (port, token, _state) = start();
        let response = request(
            port,
            &format!(
                "POST /api/metrics HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://evil.test\r\nContent-Type: application/json\r\nX-Glyph-Token: {token}\r\nContent-Length: 2\r\n\r\n{{}}"
            ),
        );
        assert!(response.starts_with("HTTP/1.1 403"), "{response}");
        let response = request(
            port,
            &format!(
                "POST /api/metrics HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: text/plain\r\nX-Glyph-Token: {token}\r\nContent-Length: 2\r\n\r\n{{}}"
            ),
        );
        assert!(response.starts_with("HTTP/1.1 415"), "{response}");
    }

    #[test]
    fn sse_stream_starts_with_hello() {
        let (port, token, _state) = start();
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("timeout");
        stream
            .write_all(
                format!(
                    "GET /api/events?token={token} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
                )
                .as_bytes(),
            )
            .expect("write");
        let mut buffer = [0u8; 1024];
        let count = stream.read(&mut buffer).expect("read");
        let text = String::from_utf8_lossy(&buffer[..count]);
        assert!(text.contains("text/event-stream"));
        assert!(text.contains("event: hello"));
    }

    #[test]
    fn unknown_routes_are_404_json() {
        let (port, token, _state) = start();
        let response = request(
            port,
            &format!(
                "GET /api/nope?token={token} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
            ),
        );
        assert!(response.starts_with("HTTP/1.1 404"), "{response}");
        let body = response.split("\r\n\r\n").nth(1).unwrap_or("");
        assert!(error_message(body.as_bytes()).is_some());
    }
}
