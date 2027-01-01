//! What a Bunkerli server is sent. Every request to it is a value of a type deriving [Wire]: a
//! struct whose `#[wire(method = "...", route = "...")]` names the endpoint, and whose every
//! field says what class of data it is (`ciphertext`, `hash`, `credential`, `protocol`, or
//! `plaintext` with a `reason`). A field without a class does not compile, and `cargo clippy`
//! refuses any request built another way (`core/clippy.toml`) outside an item marked
//! `#[exempt("why")]`. `tests/manifest.rs` lists every endpoint, field and exemption in
//! `core/wire-manifest.md`, so a change to what the server sees shows up in review.

extern crate self as bunkerli_wire;

use std::fmt;

pub use bunkerli_wire_derive::{Wire, exempt};

pub mod endpoints;

/// What a field tells whoever holds the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// Sealed or wrapped under a key the server never has.
    Ciphertext,
    /// A content address: the hash of ciphertext, or of a sealed tree's root.
    Hash,
    /// Proves who is asking: a session or share token, a login key stretched from the password.
    /// Never the password itself.
    Credential,
    /// A value the protocol itself needs and that says nothing about the vault's content: ids,
    /// sequence numbers, versions, epochs, counts, sizes, limits, public keys and salts.
    Protocol,
    /// Anything else the server can read. Each such field carries its reason.
    Plaintext,
}

impl Class {
    pub fn as_str(self) -> &'static str {
        match self {
            Class::Ciphertext => "ciphertext",
            Class::Hash => "hash",
            Class::Credential => "credential",
            Class::Protocol => "protocol",
            Class::Plaintext => "plaintext",
        }
    }
}

/// Where in the request a field goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Path,
    Query,
    Header,
    /// A member of the JSON body.
    Json,
    /// The raw body, or part of a body made by the endpoint's `encode` function.
    Body,
}

impl Place {
    pub fn as_str(self) -> &'static str {
        match self {
            Place::Path => "path",
            Place::Query => "query",
            Place::Header => "header",
            Place::Json => "json",
            Place::Body => "body",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub name: &'static str,
    pub class: Class,
    pub place: Place,
    pub reason: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Delete => "DELETE",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// A field without a class does not compile:
/// ```compile_fail
/// #[derive(bunkerli_wire::Wire)]
/// #[wire(method = "POST", route = "/x")]
/// struct Unlabelled { name: String }
/// ```
/// Nor does plaintext without a reason:
/// ```compile_fail
/// #[derive(bunkerli_wire::Wire)]
/// #[wire(method = "POST", route = "/x")]
/// struct Unexplained { #[wire(plaintext)] name: String }
/// ```
/// ```
/// #[derive(bunkerli_wire::Wire)]
/// #[wire(method = "POST", route = "/x")]
/// struct Explained { #[wire(plaintext, reason = "why")] name: String }
/// ```
pub trait Wire: Sized {
    const METHOD: Method;
    const ROUTE: &'static str;
    const FIELDS: &'static [Field];
    fn into_request(self) -> Result<WireRequest, Error>;
}

#[derive(Debug, Clone)]
pub enum Body {
    Json(serde_json::Value),
    Bytes(Vec<u8>),
}

/// A request made from a [Wire] value; only the derive makes one.
#[derive(Debug)]
pub struct WireRequest {
    method: Method,
    path: String,
    headers: Vec<(&'static str, String)>,
    body: Option<Body>,
}

/// A request's parts, ready to send: `body` is its content type and bytes.
pub struct Parts {
    pub method: Method,
    pub path_and_query: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<(&'static str, Vec<u8>)>,
}

impl WireRequest {
    pub fn method(&self) -> Method {
        self.method
    }

    /// The path and query, from the server's root.
    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn into_parts(self) -> Parts {
        let body = self.body.map(|body| match body {
            Body::Json(value) => ("application/json", value.to_string().into_bytes()),
            Body::Bytes(bytes) => ("application/octet-stream", bytes),
        });
        Parts { method: self.method, path_and_query: self.path, headers: self.headers, body }
    }

    #[doc(hidden)]
    pub fn __wire_request(method: Method, mut path: String, query: Vec<(&'static str, String)>, headers: Vec<(&'static str, String)>, body: Option<Body>) -> WireRequest {
        for (i, (name, value)) in query.iter().enumerate() {
            path.push(if i == 0 { '?' } else { '&' });
            path.push_str(name);
            path.push('=');
            path.push_str(value);
        }
        WireRequest { method, path, headers, body }
    }
}

fn token(value: &dyn fmt::Display, what: &str) -> Result<String, Error> {
    let text = value.to_string();
    if !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) {
        Ok(text)
    } else {
        Err(Error(format!("not a valid {what}: {text}")))
    }
}

#[doc(hidden)]
pub fn __wire_segment(value: &dyn fmt::Display) -> Result<String, Error> {
    token(value, "path segment")
}

#[doc(hidden)]
pub fn __wire_query(value: &dyn fmt::Display) -> Result<String, Error> {
    token(value, "query value")
}

#[doc(hidden)]
pub fn __wire_header(value: &dyn fmt::Display) -> Result<String, Error> {
    let text = value.to_string();
    if text.bytes().all(|b| (0x20..0x7f).contains(&b)) { Ok(text) } else { Err(Error("a header value is visible ASCII".into())) }
}

#[doc(hidden)]
pub fn __wire_json<T: serde::Serialize + ?Sized>(value: &T) -> Result<serde_json::Value, Error> {
    serde_json::to_value(value).map_err(|e| Error(e.to_string()))
}

#[doc(hidden)]
pub use serde_json::{Map as __WireMap, Value as __WireValue};

/// A `reqwest` request for `wire` to the server at `server` (scheme and host, any path prefix).
#[cfg(not(target_arch = "wasm32"))]
#[bunkerli_wire_derive::exempt("the one place a Wire value becomes a reqwest request")]
pub fn reqwest_builder<W: Wire>(client: &reqwest::Client, server: &str, wire: W) -> Result<reqwest::RequestBuilder, Error> {
    let parts = wire.into_request()?.into_parts();
    let method = match parts.method {
        Method::Get => reqwest::Method::GET,
        Method::Post => reqwest::Method::POST,
        Method::Put => reqwest::Method::PUT,
        Method::Delete => reqwest::Method::DELETE,
    };
    let mut builder = client.request(method, format!("{}{}", server.trim_end_matches('/'), parts.path_and_query));
    for (name, value) in parts.headers {
        builder = builder.header(name, value);
    }
    if let Some((content_type, bytes)) = parts.body {
        builder = builder.header("content-type", content_type).body(bytes);
    }
    Ok(builder)
}
