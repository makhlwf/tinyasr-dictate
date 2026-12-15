//! An OpenAI-compatible transcription endpoint on the loopback interface, so other
//! programs on the same machine can use the models this app downloaded.
//!
//! Endpoints:
//!   POST /v1/audio/transcriptions  multipart form with a `file` part, or a raw WAV body
//!   GET  /v1/models
//!   GET  /health
//!
//! The server binds 127.0.0.1 only: it is not reachable from the network, and it needs
//! no key. Audio must be WAV; the response is `{"text": "..."}` unless
//! `response_format=text` asks for plain text.

use crate::catalog;
use crate::config::{self, Config};
use crate::models::Store;
use crate::wav;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tinyasr::{Transcription, Word};

const MAX_HEADER: usize = 64 * 1024;
const MAX_BODY: usize = 200 * 1024 * 1024;

pub struct Handle {
    stop: Arc<AtomicBool>,
    port: u16,
    join: Option<std::thread::JoinHandle<()>>,
}

impl Handle {
    pub fn start(store: Arc<Store>, cfg: Arc<Mutex<Config>>) -> Result<Handle, String> {
        let port = cfg.lock().map(|c| c.server_port).unwrap_or(8765);
        let listener = TcpListener::bind(("127.0.0.1", port))
            .map_err(|e| format!("could not listen on port {port}: {e}"))?;
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();
        let join = std::thread::Builder::new()
            .name("api".to_string())
            .spawn(move || {
                for incoming in listener.incoming() {
                    if stop_flag.load(Ordering::SeqCst) {
                        break;
                    }
                    match incoming {
                        Ok(stream) => {
                            let store = store.clone();
                            let cfg = cfg.clone();
                            std::thread::spawn(move || {
                                if let Err(e) = serve(stream, &store, &cfg) {
                                    config::log(&format!("api: {e}"));
                                }
                            });
                        }
                        Err(e) => config::log(&format!("api accept: {e}")),
                    }
                }
            })
            .map_err(|e| format!("could not start the server thread: {e}"))?;
        Ok(Handle {
            stop,
            port,
            join: Some(join),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.port)
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wake the blocked accept so the loop can see the flag and return.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

pub struct Part {
    pub name: String,
    pub filename: Option<String>,
    pub data: Vec<u8>,
}

fn serve(mut stream: TcpStream, store: &Store, cfg: &Arc<Mutex<Config>>) -> Result<(), String> {
    stream
        .set_read_timeout(Some(Duration::from_secs(120)))
        .ok();
    let request = match read_request(&mut stream) {
        Ok(request) => request,
        Err(e) => {
            let _ = respond(&mut stream, 400, "application/json", error_json(&e).as_bytes());
            return Ok(());
        }
    };

    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/health") | ("GET", "/v1/health") => {
            let settings = cfg.lock().map(|c| c.clone()).unwrap_or_default();
            let body = serde_json::json!({
                "status": "ok",
                "app": "tinyasr-dictate",
                "language": settings.language,
                "model": catalog::model_for_code(&settings.language).unwrap_or(&settings.language),
            });
            respond(&mut stream, 200, "application/json", body.to_string().as_bytes())
        }
        ("GET", "/v1/models") => {
            let body = serde_json::json!({
                "object": "list",
                "data": [{
                    "id": "tinyasr",
                    "object": "model",
                    "owned_by": "tinyasr-dictate",
                }],
            });
            respond(&mut stream, 200, "application/json", body.to_string().as_bytes())
        }
        ("POST", "/v1/audio/transcriptions") => {
            match transcribe_request(&request, store, cfg) {
                Ok((text, wants_text)) => {
                    if wants_text {
                        respond(&mut stream, 200, "text/plain; charset=utf-8", text.as_bytes())
                    } else {
                        let body = serde_json::json!({ "text": text });
                        respond(&mut stream, 200, "application/json", body.to_string().as_bytes())
                    }
                }
                Err(e) => {
                    config::log(&format!("api transcription failed: {e}"));
                    let status = if e.starts_with("no audio") { 400 } else { 500 };
                    respond(
                        &mut stream,
                        status,
                        "application/json",
                        error_json(&e).as_bytes(),
                    )
                }
            }
        }
        (method, path) => {
            let message = format!("{method} {path} is not one of the endpoints this server has");
            respond(&mut stream, 404, "application/json", error_json(&message).as_bytes())
        }
    }
}

fn error_json(message: &str) -> String {
    serde_json::json!({ "error": { "message": message, "type": "invalid_request_error" } }).to_string()
}

fn transcribe_request(
    request: &Request,
    store: &Store,
    cfg: &Arc<Mutex<Config>>,
) -> Result<(String, bool), String> {
    let settings = cfg.lock().map(|c| c.clone()).unwrap_or_default();
    let content_type = request.header("content-type").unwrap_or("").to_string();

    let mut audio_bytes: Option<Vec<u8>> = None;
    let mut language: Option<String> = None;
    let mut response_format = "json".to_string();

    if let Some(boundary) = boundary_of(&content_type) {
        for part in parse_multipart(&request.body, &boundary) {
            match part.name.as_str() {
                "file" => audio_bytes = Some(part.data),
                "language" => language = Some(String::from_utf8_lossy(&part.data).trim().to_string()),
                "response_format" => {
                    response_format = String::from_utf8_lossy(&part.data).trim().to_string()
                }
                _ => {}
            }
        }
    } else if !request.body.is_empty() {
        // A raw body is accepted so a script can post a WAV file directly.
        audio_bytes = Some(request.body.clone());
    }

    let bytes = audio_bytes.ok_or_else(|| {
        "no audio was sent: use multipart/form-data with a part named 'file'".to_string()
    })?;
    let samples = wav::decode_wav(&bytes)?;

    let code = language
        .filter(|l| !l.trim().is_empty())
        .unwrap_or_else(|| settings.language.clone());
    let model_id = catalog::model_for_code(&code).unwrap_or(&code).to_string();
    let models = store
        .get(&model_id, settings.paragraphs)
        .map_err(|e| format!("the {model_id} model is not available: {e}"))?;

    let mut words: Vec<Word> = Vec::new();
    for piece in Transcription::new(&models, &samples, &[code.as_str()], settings.beam.max(1) as usize) {
        words.extend(piece);
    }
    let text = crate::engine::join_words(&words);
    Ok((text, response_format.eq_ignore_ascii_case("text")))
}

fn boundary_of(content_type: &str) -> Option<String> {
    if !content_type.to_ascii_lowercase().starts_with("multipart/form-data") {
        return None;
    }
    for piece in content_type.split(';') {
        let piece = piece.trim();
        if let Some(rest) = piece.strip_prefix("boundary=") {
            return Some(rest.trim_matches('"').to_string());
        }
    }
    None
}

/// Split a multipart body. Kept separate from the socket code so it can be tested.
pub fn parse_multipart(body: &[u8], boundary: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let delimiter = format!("--{boundary}");
    let needle = delimiter.as_bytes();

    let mut positions = Vec::new();
    let mut index = 0usize;
    while index + needle.len() <= body.len() {
        if &body[index..index + needle.len()] == needle {
            positions.push(index);
            index += needle.len();
        } else {
            index += 1;
        }
    }

    for window in positions.windows(2) {
        let start = window[0] + needle.len();
        let end = window[1];
        let mut slice = &body[start..end];
        if slice.starts_with(b"\r\n") {
            slice = &slice[2..];
        }
        if slice.ends_with(b"\r\n") {
            slice = &slice[..slice.len() - 2];
        }
        if slice.is_empty() || slice == b"--" {
            continue;
        }
        let Some(split) = find_subslice(slice, b"\r\n\r\n") else {
            continue;
        };
        let head = String::from_utf8_lossy(&slice[..split]).to_string();
        let data = slice[split + 4..].to_vec();
        let mut name = String::new();
        let mut filename = None;
        for line in head.lines() {
            let lower = line.to_ascii_lowercase();
            if !lower.starts_with("content-disposition:") {
                continue;
            }
            for field in line.split(';') {
                let field = field.trim();
                if let Some(rest) = field.strip_prefix("name=") {
                    name = rest.trim_matches('"').to_string();
                } else if let Some(rest) = field.strip_prefix("filename=") {
                    filename = Some(rest.trim_matches('"').to_string());
                }
            }
        }
        if !name.is_empty() {
            parts.push(Part {
                name,
                filename,
                data,
            });
        }
    }
    parts
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn read_request(stream: &mut TcpStream) -> Result<Request, String> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end;
    loop {
        let read = stream.read(&mut chunk).map_err(|e| e.to_string())?;
        if read == 0 {
            return Err("the connection closed before a request arrived".to_string());
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(position) = find_subslice(&buffer, b"\r\n\r\n") {
            header_end = position;
            break;
        }
        if buffer.len() > MAX_HEADER {
            return Err("the request headers are too large".to_string());
        }
    }

    let head = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut lines = head.lines();
    let request_line = lines.next().unwrap_or_default();
    let mut request_parts = request_line.split_whitespace();
    let method = request_parts.next().unwrap_or_default().to_string();
    let path = request_parts
        .next()
        .unwrap_or_default()
        .split('?')
        .next()
        .unwrap_or_default()
        .to_string();

    let mut headers = Vec::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_string(), value.trim().to_string()));
        }
    }

    let mut body = buffer[header_end + 4..].to_vec();
    let length: usize = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(0);
    if length > MAX_BODY {
        return Err("that upload is too large".to_string());
    }
    while body.len() < length {
        let read = stream.read(&mut chunk).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(length);

    Ok(Request {
        method,
        path,
        headers,
        body,
    })
}

fn respond(stream: &mut TcpStream, status: u16, content_type: &str, body: &[u8]) -> Result<(), String> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "OK",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .and_then(|_| stream.write_all(body))
        .and_then(|_| stream.flush())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_boundary_of_a_multipart_content_type() {
        let found = boundary_of("multipart/form-data; boundary=----abc123").unwrap();
        assert_eq!(found, "----abc123");
        assert!(boundary_of("application/json").is_none());
    }

    #[test]
    fn splits_parts_with_names_and_filenames() {
        let body = b"--X\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.wav\"\r\nContent-Type: audio/wav\r\n\r\nRIFFDATA\r\n--X\r\nContent-Disposition: form-data; name=\"language\"\r\n\r\nar\r\n--X--\r\n";
        let parts = parse_multipart(body, "X");
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].name, "file");
        assert_eq!(parts[0].filename.as_deref(), Some("a.wav"));
        assert_eq!(parts[0].data, b"RIFFDATA");
        assert_eq!(parts[1].name, "language");
        assert_eq!(parts[1].data, b"ar");
    }

    #[test]
    fn a_body_without_parts_gives_nothing() {
        assert!(parse_multipart(b"garbage", "X").is_empty());
    }
}
