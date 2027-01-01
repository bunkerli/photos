mod accounts;
mod blobs;
mod commits;
mod config;
mod db;
mod deletions;
mod egress;
mod formats;
mod http;
mod leases;
mod ops;
mod pack;
mod pack_index;
mod pg;
mod pointers;
#[cfg(test)]
mod records;
mod shares;
mod sql;
mod storage;
mod stripes;
mod time;
mod usage;

use std::io::{Read, Write};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, bail};
use axum::extract::ConnectInfo;
use hyper_util::rt::{TokioIo, TokioTimer};
use tower::ServiceExt;

use config::Config;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let config = Config::from_env();
    let code = match args.first().map(String::as_str) {
        Some("--healthcheck") => healthcheck(&config),
        Some("ops") => {
            init_logging("warn");
            match ops::run(&args[1..], &config) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("{e:#}");
                    1
                }
            }
        }
        _ => {
            init_logging("info");
            match serve(config) {
                Ok(()) => 0,
                Err(e) => {
                    tracing::error!("{e:#}");
                    1
                }
            }
        }
    };
    std::process::exit(code);
}

fn init_logging(default: &str) {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(default));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_timer(tracing_subscriber::fmt::time::ChronoUtc::new("%H:%M:%S%.3f".into()))
        .with_target(false)
        .with_ansi(false)
        .init();
}

/// Asks the server in this container for `/healthz`, for the container's HEALTHCHECK.
fn healthcheck(config: &Config) -> i32 {
    let port = config
        .get("HEALTHCHECK_PORT")
        .map(str::to_string)
        .unwrap_or_else(|| config.listen_address().rsplit(':').next().unwrap_or("8080").to_string());
    let host = config
        .get("AllowedHosts")
        .unwrap_or("")
        .split(';')
        .map(str::trim)
        .find(|h| !h.is_empty() && !h.contains('*'))
        .unwrap_or("localhost")
        .to_string();
    let probe = || -> std::io::Result<bool> {
        let address: SocketAddr = format!("127.0.0.1:{port}").parse().map_err(std::io::Error::other)?;
        let mut stream = std::net::TcpStream::connect_timeout(&address, Duration::from_secs(5))?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        write!(stream, "GET {} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n", http::HEALTH_PATH)?;
        let mut status = [0u8; 12];
        stream.read_exact(&mut status)?;
        Ok(status.starts_with(b"HTTP/1.1 200") || status.starts_with(b"HTTP/1.0 200"))
    };
    if probe().unwrap_or(false) { 0 } else { 1 }
}

/// Refuses to start on an unsafe production configuration. Without a configured pepper the server
/// makes one in the storage directory and warns at every start (`accounts::load_pepper`).
fn check_production(config: &Config) -> Result<()> {
    if config.is_development() {
        return Ok(());
    }
    if config.accounts().accept_any_invite_code {
        bail!("Accounts:AcceptAnyInviteCode is on outside Development: anyone could register. Unset it.");
    }
    Ok(())
}

fn serve(config: Config) -> Result<()> {
    check_production(&config)?;
    let clock_file = config.get("Testing:ClockFile").filter(|_| config.is_development()).map(std::path::PathBuf::from);
    let clock = time::Clock::new(clock_file);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .max_blocking_threads(64)
        .thread_keep_alive(Duration::from_secs(2))
        .build()?;
    runtime.block_on(async move {
        let app = Arc::new(http::App::new(&config, clock)?);
        let router = http::router(app.clone());
        let address = config.listen_address();
        let listener = tokio::net::TcpListener::bind(&address).await?;
        tracing::info!(address = %listener.local_addr()?, "listening");

        let flusher = app.clone();
        tokio::spawn(async move {
            let mut every = tokio::time::interval(Duration::from_secs(1));
            loop {
                every.tick().await;
                if let Err(e) = flusher.usage.flush().await {
                    tracing::error!(error = %e, "writing traffic counts failed; they are kept for the next try");
                }
                let _ = flusher.budget.flush().await;
            }
        });

        let connections = Arc::new(tokio::sync::Semaphore::new(app.hosting.max_concurrent_connections));
        let mut http1 = hyper::server::conn::http1::Builder::new();
        http1
            .timer(TokioTimer::new())
            .header_read_timeout(Duration::from_secs(15))
            .keep_alive(true)
            .max_headers(64)
            .max_buf_size(64 * 1024);
        let shutdown = shutdown_signal();
        tokio::pin!(shutdown);
        loop {
            let (stream, remote) = tokio::select! {
                accepted = listener.accept() => match accepted {
                    Ok(accepted) => accepted,
                    Err(e) => {
                        tracing::warn!(error = %e, "accept failed");
                        continue;
                    }
                },
                _ = &mut shutdown => break,
            };
            let Ok(permit) = connections.clone().try_acquire_owned() else {
                drop(stream);
                continue;
            };
            let _ = stream.set_nodelay(true);
            let router = router.clone();
            let http1 = http1.clone();
            tokio::spawn(async move {
                let service = hyper::service::service_fn(move |mut request: hyper::Request<hyper::body::Incoming>| {
                    request.extensions_mut().insert(ConnectInfo(remote));
                    http::normalize_request(&mut request);
                    router.clone().oneshot(request.map(axum::body::Body::new))
                });
                let _ = http1.serve_connection(TokioIo::new(stream), service).await;
                drop(permit);
            });
        }
        tracing::info!("shutting down");
        let _ = app.usage.flush().await;
        let _ = app.budget.flush().await;
        Ok(())
    })
}

async fn shutdown_signal() {
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("signal handler");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {},
        _ = terminate.recv() => {},
    }
}
