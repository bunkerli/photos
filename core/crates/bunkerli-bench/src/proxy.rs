//! A proxy between the apps and the server that counts what crosses it: requests, bytes each
//! way, and how long the server took, per route. Counts do not depend on the machine, so they are
//! what a benchmark asserts on. `rtt` adds a round trip's delay to every request, to see what a
//! phone on a real network would wait.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::{Request, Response};

#[derive(Clone, Copy, Debug, Default)]
pub struct Route {
    pub count: u64,
    pub sent: u64,
    pub received: u64,
    /// Time from the request reaching the server to its whole answer coming back.
    pub server_us: u64,
    pub max_us: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Traffic(pub BTreeMap<String, Route>);

impl Traffic {
    pub fn requests(&self) -> u64 {
        self.0.values().map(|r| r.count).sum()
    }

    pub fn received(&self) -> u64 {
        self.0.values().map(|r| r.received).sum()
    }

    pub fn sent(&self) -> u64 {
        self.0.values().map(|r| r.sent).sum()
    }

    pub fn server_ms(&self) -> f64 {
        self.0.values().map(|r| r.server_us).sum::<u64>() as f64 / 1000.0
    }

    pub fn route(&self, name: &str) -> Route {
        self.0.get(name).copied().unwrap_or_default()
    }
}

/// `GET /vault/<id>/blobs/<hash>` → `GET /vault/*/blobs/*`: ids, hashes and numbers are one route.
pub fn route_of(method: &str, path: &str) -> String {
    let path = path.split('?').next().unwrap_or("");
    let parts: Vec<&str> = path
        .split('/')
        .map(|s| {
            let id_like = s.len() >= 16 && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
            if id_like || (!s.is_empty() && s.chars().all(|c| c.is_ascii_digit())) { "*" } else { s }
        })
        .collect();
    format!("{method} {}", parts.join("/"))
}

pub struct Proxy {
    pub url: String,
    traffic: Arc<Mutex<Traffic>>,
    runtime: Option<tokio::runtime::Runtime>,
}

impl Proxy {
    pub fn start(upstream: &str, rtt: Duration) -> Proxy {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(4).enable_all().build().unwrap();
        let listener = runtime.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let traffic = Arc::new(Mutex::new(Traffic::default()));
        let client = reqwest::Client::builder().pool_max_idle_per_host(64).build().unwrap();
        let (upstream, counts) = (upstream.trim_end_matches('/').to_string(), traffic.clone());
        runtime.spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else { continue };
                let (client, upstream, counts) = (client.clone(), upstream.clone(), counts.clone());
                tokio::spawn(async move {
                    let service = hyper::service::service_fn(move |req| forward(req, client.clone(), upstream.clone(), counts.clone(), rtt));
                    let _ = hyper::server::conn::http1::Builder::new().serve_connection(hyper_util::rt::TokioIo::new(stream), service).await;
                });
            }
        });
        Proxy { url, traffic, runtime: Some(runtime) }
    }

    /// What crossed since the last call.
    pub fn take(&self) -> Traffic {
        std::mem::take(&mut *self.traffic.lock().unwrap())
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

#[bunkerli_wire::exempt("benchmark proxy: forwards requests the apps already made, unchanged")]
async fn forward(req: Request<Incoming>, client: reqwest::Client, upstream: String, counts: Arc<Mutex<Traffic>>, rtt: Duration) -> Result<Response<Full<Bytes>>, Infallible> {
    let route = route_of(req.method().as_str(), req.uri().path());
    let target = format!("{upstream}{}", req.uri().path_and_query().map(|p| p.as_str()).unwrap_or("/"));
    let (parts, body) = req.into_parts();
    let body = body.collect().await.map(|b| b.to_bytes()).unwrap_or_default();
    let sent = body.len() as u64;
    let mut headers = parts.headers.clone();
    headers.remove(hyper::header::HOST);
    if !rtt.is_zero() {
        tokio::time::sleep(rtt).await;
    }
    let started = Instant::now();
    let answer = client.request(parts.method, &target).headers(headers).body(body).send().await;
    let (status, headers, bytes) = match answer {
        Ok(r) => {
            let (status, headers) = (r.status(), r.headers().clone());
            (status, headers, r.bytes().await.unwrap_or_default())
        }
        Err(_) => (hyper::StatusCode::BAD_GATEWAY, Default::default(), Bytes::new()),
    };
    let took = started.elapsed().as_micros() as u64;
    {
        let mut t = counts.lock().unwrap();
        let r = t.0.entry(route).or_default();
        r.count += 1;
        r.sent += sent;
        r.received += bytes.len() as u64;
        r.server_us += took;
        r.max_us = r.max_us.max(took);
    }
    let mut response = Response::new(Full::new(bytes));
    *response.status_mut() = status;
    for (name, value) in headers.iter() {
        if name != hyper::header::TRANSFER_ENCODING && name != hyper::header::CONNECTION && name != hyper::header::CONTENT_LENGTH {
            response.headers_mut().append(name.clone(), value.clone());
        }
    }
    Ok(response)
}
