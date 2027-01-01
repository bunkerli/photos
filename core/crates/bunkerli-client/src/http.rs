use std::future::Future;
use std::pin::Pin;

use crate::error::ApiResult;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub use bunkerli_wire::Method;

/// A request as an [Http] sends it. Only [crate::Client] makes one, from a `bunkerli_wire::Wire`
/// value, so everything in it has a declared class.
#[derive(Clone, Debug)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    pub(crate) _wire: (),
}

#[derive(Clone, Debug)]
pub struct Response {
    pub status: u16,
    /// Header names in lower case.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// How requests leave the device: reqwest on the native platforms, the host's `fetch` in a
/// browser, a fake in tests. A reply with any status is `Ok`; only failing to get one is `Err`
/// (`ApiError::Network`).
pub trait Http: Send + Sync + 'static {
    fn send<'a>(&'a self, request: Request) -> BoxFuture<'a, ApiResult<Response>>;
}

/// Refuses every request without sending it: for a window that reads a vault from its mirror and
/// must never reach the server.
pub struct NoServer;

impl Http for NoServer {
    fn send<'a>(&'a self, _request: Request) -> BoxFuture<'a, ApiResult<Response>> {
        Box::pin(async { Err(crate::error::ApiError::Network("this window reads only from the mirror".into())) })
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct ReqwestHttp {
    client: reqwest::Client,
}

#[cfg(not(target_arch = "wasm32"))]
impl ReqwestHttp {
    pub fn new() -> ApiResult<ReqwestHttp> {
        let client = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .map_err(|e| crate::error::ApiError::Network(e.to_string()))?;
        Ok(ReqwestHttp { client })
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Http for ReqwestHttp {
    #[bunkerli_wire::exempt("sends a Request, which only Client makes, from a Wire value")]
    fn send<'a>(&'a self, request: Request) -> BoxFuture<'a, ApiResult<Response>> {
        Box::pin(async move {
            let method = match request.method {
                Method::Get => reqwest::Method::GET,
                Method::Post => reqwest::Method::POST,
                Method::Put => reqwest::Method::PUT,
                Method::Delete => reqwest::Method::DELETE,
            };
            let mut builder = self.client.request(method, &request.url);
            for (name, value) in &request.headers {
                builder = builder.header(name, value);
            }
            if let Some(body) = request.body {
                builder = builder.body(body);
            }
            let network = |e: reqwest::Error| {
                let mut message = e.to_string();
                let mut cause = std::error::Error::source(&e);
                while let Some(c) = cause {
                    message.push_str(": ");
                    message.push_str(&c.to_string());
                    cause = c.source();
                }
                crate::error::ApiError::Network(message)
            };
            let response = builder.send().await.map_err(network)?;
            let status = response.status().as_u16();
            let headers = response
                .headers()
                .iter()
                .filter_map(|(n, v)| v.to_str().ok().map(|v| (n.as_str().to_lowercase(), v.to_string())))
                .collect();
            let body = response.bytes().await.map_err(network)?.to_vec();
            Ok(Response { status, headers, body })
        })
    }
}

/// The address to use for a server typed as `http://host`: its `https://` form when the server
/// redirects plain HTTP there, else the address as given. Redirects drop the session token (the
/// port changes), so following them would leave every signed-in request at 401.
#[cfg(not(target_arch = "wasm32"))]
pub async fn upgraded_server_url(server_url: &str) -> String {
    let base = server_url.trim_end_matches('/');
    let Some(rest) = base.strip_prefix("http://") else { return base.to_string() };
    let host = rest.split('/').next().unwrap_or(rest);
    let request = async {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(std::time::Duration::from_secs(10))
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .ok()?;
        bunkerli_wire::reqwest_builder(&client, base, bunkerli_wire::endpoints::Root {}).ok()?.send().await.ok()
    };
    let Some(response) = request.await else { return base.to_string() };
    if !response.status().is_redirection() {
        return base.to_string();
    }
    let location = response.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()).unwrap_or("");
    let hostname = |authority: &str| authority.split(':').next().unwrap_or(authority).to_string();
    let authority = location.strip_prefix("https://").map(|l| l.split('/').next().unwrap_or(l));
    match authority {
        Some(authority) if hostname(authority) == hostname(host) => {
            let upgraded = format!("https://{authority}{}", &rest[host.len()..]);
            log::info!("{base} redirects to HTTPS: using {upgraded}");
            upgraded
        }
        _ => base.to_string(),
    }
}
