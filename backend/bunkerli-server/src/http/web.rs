//! The Photos and Files web apps from `Web:Root` (default `./wwwroot`): existing files are served
//! with the web CSP, `index.html` stands in for directories, and any other non-API path without a
//! file extension gets the app's `index.html` (`files/index.html` under `/files`).

use std::path::{Component, Path, PathBuf};

use axum::extract::{Request, State};
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use tower::ServiceExt;
use tower_http::services::ServeFile;

use super::{AppState, empty};

pub const POLICY: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data: https://fonts.gstatic.com; connect-src 'self' https://fonts.gstatic.com; worker-src 'self' blob:; media-src 'self' blob:; object-src 'none'; base-uri 'self'; frame-ancestors 'none'";

const API_PREFIXES: [&str; 7] = ["/auth", "/account", "/vault", "/mirror", "/share", "/health", "/healthz"];

fn is_api(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    API_PREFIXES.iter().any(|p| lower == *p || lower.starts_with(&format!("{p}/")))
}

/// `path` under `root`, refusing anything that would leave it.
fn resolve(root: &Path, path: &str) -> Option<PathBuf> {
    let decoded = percent_decode(path)?;
    let mut out = root.to_path_buf();
    for component in Path::new(decoded.trim_start_matches('/')).components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(out)
}

fn percent_decode(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

async fn serve(file: PathBuf, request: Request, content_type: Option<&'static str>) -> Response {
    let mut serve = ServeFile::new(&file);
    if let Some(mime) = content_type {
        serve = ServeFile::new_with_mime(&file, &mime.parse().unwrap());
    } else if file.extension().is_some_and(|e| e == "wasm") {
        serve = ServeFile::new_with_mime(&file, &"application/wasm".parse().unwrap());
    } else if file.extension().is_some_and(|e| e == "mjs") {
        serve = ServeFile::new_with_mime(&file, &"text/javascript".parse().unwrap());
    }
    let mut response = match serve.oneshot(request).await {
        Ok(response) => response.map(axum::body::Body::new).into_response(),
        Err(_) => return empty(404),
    };
    response.headers_mut().insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(POLICY));
    response
}

pub async fn fallback(State(app): State<AppState>, request: Request) -> Response {
    let path = request.uri().path().to_string();
    if is_api(&path) {
        return empty(404);
    }
    let Some(root) = app.web_root.clone() else { return empty(404) };
    let Some(target) = resolve(&root, &path) else { return empty(404) };
    if target.is_file() {
        return serve(target, request, None).await;
    }
    if target.is_dir() && path.ends_with('/') && target.join("index.html").is_file() {
        return serve(target.join("index.html"), request, Some("text/html")).await;
    }
    let last = path.rsplit('/').next().unwrap_or("");
    let index = root.join("index.html");
    if last.contains('.') || !index.is_file() {
        return empty(404);
    }
    let files_index = root.join("files").join("index.html");
    let lower = path.to_ascii_lowercase();
    let in_files = lower == "/files" || lower.starts_with("/files/");
    serve(if in_files && files_index.is_file() { files_index } else { index }, request, Some("text/html")).await
}
