//! The Bunkerli server's side of a mirror run over HTTP: the commit log, index pointers and the
//! lease (see `backend/src/Bunkerli.Server/Endpoints/MirrorEndpoints.cs`).

use std::time::Duration;

use bunkerli_wire::{Wire, endpoints};
use serde::Deserialize;
use serde_json::Value;

use super::lease::{Acquired, Coordinator, Grant, Renewal};
use super::run::{CommitPage, Source};
use crate::blobs::{is_valid_vault_id, runtime};
use crate::error::{Error, Result};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

pub struct HttpServer {
    client: reqwest::Client,
    /// The server's address: scheme, host and any path prefix.
    server: String,
    vault_id: String,
    mirror_id: String,
}

#[derive(Deserialize)]
struct GrantReply {
    epoch: u64,
    ttl_ms: u64,
}

#[derive(Deserialize)]
struct Refusal {
    code: String,
    #[serde(default)]
    retry_after_ms: u64,
}

impl HttpServer {
    pub fn new(server_url: &str, vault_id: &str, token: &str, mirror_id: &str) -> Result<HttpServer> {
        if !is_valid_vault_id(vault_id) {
            return Err(Error::Format("not a valid vault id".into()));
        }
        let mut headers = reqwest::header::HeaderMap::new();
        let mut value = reqwest::header::HeaderValue::from_str(&format!("Bearer {token}"))
            .map_err(|_| Error::Format("a session token is header-safe text".into()))?;
        value.set_sensitive(true);
        headers.insert(reqwest::header::AUTHORIZATION, value);
        let client = reqwest::Client::builder()
            .default_headers(headers)
            .connect_timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| Error::Network(e.to_string()))?;
        Ok(HttpServer {
            client,
            server: server_url.trim_end_matches('/').to_string(),
            vault_id: vault_id.to_string(),
            mirror_id: mirror_id.to_string(),
        })
    }

    fn network(err: reqwest::Error) -> Error {
        let mut message = err.to_string();
        let mut cause = std::error::Error::source(&err);
        while let Some(e) = cause {
            message.push_str(": ");
            message.push_str(&e.to_string());
            cause = e.source();
        }
        Error::Network(message)
    }

    async fn send<W: Wire>(&self, wire: W) -> Result<crate::network::Response> {
        let request = bunkerli_wire::reqwest_builder(&self.client, &self.server, wire).map_err(|e| Error::Format(e.0))?;
        crate::network::send(request.timeout(REQUEST_TIMEOUT)).await.map_err(Self::network)
    }

    async fn ok(response: crate::network::Response) -> Result<crate::network::Response> {
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(Error::Auth);
        }
        Err(Error::Http { status: status.as_u16(), message: response.text().await.unwrap_or_default() })
    }

}

impl Source for HttpServer {
    fn commits_after(&self, n: u64, limit: usize) -> Result<CommitPage> {
        #[derive(Deserialize)]
        struct Reply {
            commits: Vec<Value>,
            total: u64,
        }
        runtime().block_on(async {
            let response = Self::ok(self.send(endpoints::CommitsAfter { vault_id: &self.vault_id, after: n, limit: limit as u64 }).await?).await?;
            let bytes = response.bytes().await.map_err(Self::network)?;
            let reply: Reply = serde_json::from_slice(&bytes)?;
            Ok(CommitPage { commits: reply.commits, total: reply.total })
        })
    }

    fn index_root(&self, name: &str) -> Result<Option<String>> {
        #[derive(Deserialize)]
        struct Reply {
            root_hash: String,
        }
        runtime().block_on(async {
            let response = self.send(endpoints::GetIndexPointer { vault_id: &self.vault_id, name }).await?;
            if response.status() == reqwest::StatusCode::NOT_FOUND {
                return Ok(None);
            }
            let bytes = Self::ok(response).await?.bytes().await.map_err(Self::network)?;
            Ok(Some(serde_json::from_slice::<Reply>(&bytes)?.root_hash))
        })
    }
}

impl Coordinator for HttpServer {
    fn acquire(&self, holder: &str) -> Result<Acquired> {
        runtime().block_on(async {
            let response = self.send(endpoints::MirrorLease { vault_id: &self.vault_id, mirror_id: &self.mirror_id, holder, epoch: None }).await?;
            if response.status() == reqwest::StatusCode::CONFLICT {
                let refusal: Refusal = serde_json::from_slice(&response.bytes().await.map_err(Self::network)?)?;
                return Ok(Acquired::Held { retry_after: Duration::from_millis(refusal.retry_after_ms) });
            }
            let grant: GrantReply = serde_json::from_slice(&Self::ok(response).await?.bytes().await.map_err(Self::network)?)?;
            Ok(Acquired::Granted(Grant { epoch: grant.epoch, ttl: Duration::from_millis(grant.ttl_ms) }))
        })
    }

    fn renew(&self, holder: &str, epoch: u64) -> Result<Renewal> {
        runtime().block_on(async {
            let response = self.send(endpoints::MirrorLease { vault_id: &self.vault_id, mirror_id: &self.mirror_id, holder, epoch: Some(epoch) }).await?;
            if response.status() == reqwest::StatusCode::CONFLICT {
                let refusal: Refusal = serde_json::from_slice(&response.bytes().await.map_err(Self::network)?)?;
                return if refusal.code == "lease_lost" {
                    Ok(Renewal::Lost)
                } else {
                    Err(Error::Http { status: 409, message: refusal.code })
                };
            }
            let grant: GrantReply = serde_json::from_slice(&Self::ok(response).await?.bytes().await.map_err(Self::network)?)?;
            Ok(Renewal::Renewed(Grant { epoch: grant.epoch, ttl: Duration::from_millis(grant.ttl_ms) }))
        })
    }

    fn release(&self, holder: &str, epoch: u64) -> Result<()> {
        runtime().block_on(async {
            let response = self.send(endpoints::MirrorRelease { vault_id: &self.vault_id, mirror_id: &self.mirror_id, holder, epoch }).await?;
            Self::ok(response).await.map(|_| ())
        })
    }
}
