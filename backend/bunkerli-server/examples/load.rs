//! Load test for a running server (Rust or .NET): `cargo run --release --example load -- http://127.0.0.1:8080`.
//! Registers a throwaway account (the server must accept any invite code and have rate limits off),
//! then runs each scenario and prints throughput and latency.

use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::stream::{self, StreamExt};
use rand::{Rng, RngCore};
use serde_json::json;

struct Ctx {
    http: reqwest::Client,
    base: String,
    vault: String,
    token: String,
}

impl Ctx {
    fn url(&self, path: &str) -> String {
        format!("{}/vault/{}{}", self.base, self.vault, path)
    }

    fn req(&self, method: reqwest::Method, url: String) -> reqwest::RequestBuilder {
        self.http.request(method, url).bearer_auth(&self.token)
    }
}

fn random(n: usize) -> Vec<u8> {
    let mut v = vec![0u8; n];
    rand::thread_rng().fill_bytes(&mut v);
    v
}

fn hash(b: &[u8]) -> String {
    blake3::hash(b).to_hex().to_string()
}

async fn run<F, Fut>(name: &str, n: usize, concurrency: usize, f: F)
where
    F: Fn(usize) -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let started = Instant::now();
    let results: Vec<(Duration, bool)> = stream::iter(0..n)
        .map(|i| {
            let request = f(i);
            async move {
                let t = Instant::now();
                let ok = request.await;
                (t.elapsed(), ok)
            }
        })
        .buffer_unordered(concurrency)
        .collect()
        .await;
    let total = started.elapsed();
    let mut latencies: Vec<Duration> = results.iter().map(|r| r.0).collect();
    latencies.sort();
    let failed = results.iter().filter(|r| !r.1).count();
    let p = |q: f64| latencies[((latencies.len() as f64 - 1.0) * q) as usize].as_secs_f64() * 1000.0;
    println!(
        "{name:<24} n={n:<6} c={concurrency:<3} {:>9.0} req/s  p50 {:>7.2} ms  p99 {:>7.2} ms  failed {failed}",
        n as f64 / total.as_secs_f64(),
        p(0.5),
        p(0.99)
    );
}

fn ok(response: reqwest::Result<reqwest::Response>, status: u16) -> bool {
    response.map(|r| r.status().as_u16() == status).unwrap_or(false)
}

async fn body_len(response: reqwest::Result<reqwest::Response>) -> usize {
    match response {
        Ok(r) => r.bytes().await.map(|b| b.len()).unwrap_or(0),
        Err(_) => 0,
    }
}

#[tokio::main]
async fn main() {
    let base = std::env::args().nth(1).expect("usage: load <base url>");
    let http = reqwest::Client::builder().pool_max_idle_per_host(64).build().unwrap();
    let registration = json!({
        "username": format!("load-{}", hex::encode(random(6))), "kdf_salt_hex": hex::encode(random(16)),
        "login_key_hex": hex::encode(random(32)), "public_key_hex": hex::encode(random(32)),
        "wrapped_private_key_hex": hex::encode(random(72)), "wrapped_vault_key_hex": hex::encode(random(72)), "invite_code": "x",
    });
    let session: serde_json::Value =
        http.post(format!("{base}/auth/register")).json(&registration).send().await.unwrap().json().await.unwrap();
    let ctx = Arc::new(Ctx {
        http,
        base,
        vault: session["user"]["id"].as_str().unwrap().into(),
        token: session["token"].as_str().unwrap().into(),
    });

    let small: Arc<Vec<(String, Vec<u8>)>> = Arc::new((0..2000).map(|_| {
        let b = random(4096);
        (hash(&b), b)
    }).collect());
    {
        let (c, s) = (ctx.clone(), small.clone());
        run("put 4 KiB (unique)", s.len(), 16, move |i| {
            let (c, s) = (c.clone(), s.clone());
            async move { ok(c.req(reqwest::Method::PUT, c.url(&format!("/blob/{}", s[i].0))).body(s[i].1.clone()).send().await, 201) }
        })
        .await;
    }

    let batches: Arc<Vec<Vec<u8>>> = Arc::new((0..200).map(|_| {
        let mut body = Vec::new();
        for _ in 0..64 {
            let b = random(1024);
            body.extend_from_slice(blake3::hash(&b).as_bytes());
            body.extend_from_slice(&(b.len() as u32).to_le_bytes());
            body.extend_from_slice(&b);
        }
        body
    }).collect());
    {
        let (c, b) = (ctx.clone(), batches.clone());
        run("batch 64 x 1 KiB", b.len(), 8, move |i| {
            let (c, b) = (c.clone(), b.clone());
            async move { ok(c.req(reqwest::Method::POST, c.url("/blob/batch")).body(b[i].clone()).send().await, 200) }
        })
        .await;
    }

    {
        let (c, s) = (ctx.clone(), small.clone());
        run("get 4 KiB", 20000, 32, move |_| {
            let (c, s) = (c.clone(), s.clone());
            async move {
                let i = rand::thread_rng().gen_range(0..s.len());
                body_len(c.req(reqwest::Method::GET, c.url(&format!("/blob/{}", s[i].0))).send().await).await == 4096
            }
        })
        .await;
    }

    let big = random(8 << 20);
    let big_hash = hash(&big);
    ctx.req(reqwest::Method::PUT, ctx.url(&format!("/blob/{big_hash}"))).body(big).send().await.unwrap();
    {
        let c = ctx.clone();
        run("get 8 MiB", 200, 8, move |_| {
            let (c, h) = (c.clone(), big_hash.clone());
            async move { body_len(c.req(reqwest::Method::GET, c.url(&format!("/blob/{h}"))).send().await).await == 8 << 20 }
        })
        .await;
    }

    let probe = Arc::new(json!({ "hashes": small.iter().take(500).map(|x| x.0.clone())
        .chain((0..500).map(|_| hex::encode(random(32)))).collect::<Vec<_>>() }));
    {
        let (c, p) = (ctx.clone(), probe.clone());
        run("exists 1000 hashes", 2000, 16, move |_| {
            let (c, p) = (c.clone(), p.clone());
            async move { ok(c.req(reqwest::Method::POST, c.url("/blob/exists")).json(&*p).send().await, 200) }
        })
        .await;
    }

    let read = Arc::new(json!({ "hashes": small.iter().take(256).map(|x| x.0.clone()).collect::<Vec<_>>() }));
    {
        let (c, p) = (ctx.clone(), read.clone());
        run("read 256 x 4 KiB", 500, 8, move |_| {
            let (c, p) = (c.clone(), p.clone());
            async move { body_len(c.req(reqwest::Method::POST, c.url("/blob/read")).json(&*p).send().await).await == 256 * (4096 + 36) }
        })
        .await;
    }

    let started = Instant::now();
    let mut previous: Option<String> = None;
    let mut latencies = Vec::new();
    for seq in 1..=300 {
        let root = hex::encode(random(32));
        let t = Instant::now();
        let body = json!({ "root_hash": root, "seq": seq, "seal": hex::encode(random(32)), "parents": previous.iter().cloned().collect::<Vec<_>>() });
        let response = ctx.req(reqwest::Method::POST, ctx.url("/commit")).json(&body).send().await.unwrap();
        assert_eq!(response.status().as_u16(), 201);
        latencies.push(t.elapsed());
        previous = Some(root);
    }
    latencies.sort();
    println!(
        "{:<24} n=300    c=1   {:>9.0} req/s  p50 {:>7.2} ms  p99 {:>7.2} ms",
        "commit (sequential)",
        300.0 / started.elapsed().as_secs_f64(),
        latencies[150].as_secs_f64() * 1000.0,
        latencies[296].as_secs_f64() * 1000.0
    );

    {
        let c = ctx.clone();
        run("get head", 20000, 32, move |_| {
            let c = c.clone();
            async move { ok(c.req(reqwest::Method::GET, c.url("/head")).send().await, 200) }
        })
        .await;
    }
}
