//! The engine in a browser worker: the clocks and the one synchronous HTTP call a worker may
//! make with `XMLHttpRequest`.

use js_sys::{Date, Reflect, Uint8Array};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{WorkerGlobalScope, XmlHttpRequest, XmlHttpRequestResponseType};

pub fn now_ms() -> f64 {
    js_sys::global().dyn_into::<WorkerGlobalScope>().ok().and_then(|g| g.performance()).map(|p| p.now()).unwrap_or_else(Date::now)
}

pub fn epoch_ms() -> f64 {
    Date::now()
}

pub fn changed(_path: &str, _deleted: bool) {}

pub struct HttpReply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

fn js(e: JsValue) -> String {
    Reflect::get(&e, &"message".into()).ok().and_then(|m| m.as_string()).unwrap_or_else(|| format!("{e:?}"))
}

/// `request` to the server at `server`, carrying `token` as a bearer credential when there is
/// one. The only way out of a worker: [http] is private, and only a `Wire` value makes a
/// `WireRequest`.
pub fn send(server: &str, token: Option<&str>, request: bunkerli_wire::WireRequest) -> std::result::Result<HttpReply, String> {
    let parts = request.into_parts();
    let url = format!("{}{}", server.trim_end_matches('/'), parts.path_and_query);
    let bearer = token.map(|token| format!("Bearer {token}"));
    let mut headers: Vec<(&str, &str)> = parts.headers.iter().map(|(n, v)| (*n, v.as_str())).collect();
    if let Some(bearer) = &bearer {
        headers.push(("Authorization", bearer));
    }
    let (content_type, body) = parts.body.map_or((None, Vec::new()), |(t, b)| (Some(t), b));
    if let Some(content_type) = content_type {
        headers.push(("Content-Type", content_type));
    }
    http(parts.method.as_str(), &url, &headers, &body)
}

fn http(method: &str, url: &str, headers: &[(&str, &str)], body: &[u8]) -> std::result::Result<HttpReply, String> {
    let xhr = XmlHttpRequest::new().map_err(js)?;
    xhr.open_with_async(method, url, false).map_err(js)?;
    xhr.set_response_type(XmlHttpRequestResponseType::Arraybuffer);
    for (name, value) in headers {
        xhr.set_request_header(name, value).map_err(js)?;
    }
    if body.is_empty() {
        xhr.send().map_err(js)?;
    } else {
        xhr.send_with_opt_u8_array(Some(body)).map_err(js)?;
    }
    let status = xhr.status().map_err(js)?;
    if status == 0 {
        return Err("the request could not be made".into());
    }
    let headers = xhr
        .get_all_response_headers()
        .map_err(js)?
        .lines()
        .filter_map(|line| line.split_once(':').map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_owned())))
        .collect();
    let body = xhr.response().map(|b| Uint8Array::new(&b).to_vec()).unwrap_or_default();
    Ok(HttpReply { status, headers, body })
}
