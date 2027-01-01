//! The backend's blob API over the host's synchronous HTTP, for one vault. A worker may block on
//! a request, so this is the whole transport: no scheduler, no connection pool.

use std::collections::HashSet;
use std::sync::Mutex;

use bunkerli_wire::{Wire, endpoints};
use serde::Deserialize;

use crate::blobs::{Blobs, FetchTiming, is_valid_vault_id};
use crate::error::{Error, Result};
use crate::time::Instant;
use crate::web::{self, HttpReply};

pub struct WebBlobs {
    server: String,
    vault_id: String,
    token: Option<String>,
    pack_size: Mutex<Option<Option<usize>>>,
    batch_reads: Mutex<bool>,
}

fn http_error(reply: &HttpReply) -> Error {
    Error::Http { status: reply.status, message: String::from_utf8_lossy(&reply.body).into_owned() }
}

impl WebBlobs {
    pub fn new(server_url: &str, vault_id: &str, token: Option<&str>) -> WebBlobs {
        assert!(is_valid_vault_id(vault_id), "invalid vault id");
        WebBlobs {
            server: server_url.trim_end_matches('/').to_owned(),
            vault_id: vault_id.to_owned(),
            token: token.map(str::to_owned),
            pack_size: Mutex::new(None),
            batch_reads: Mutex::new(true),
        }
    }

    fn request<W: Wire>(&self, wire: W) -> Result<HttpReply> {
        let request = wire.into_request().map_err(|e| Error::Format(e.0))?;
        web::send(&self.server, self.token.as_deref(), request).map_err(Error::Network)
    }

    fn individually(&self, hashes: &[String], receive: &mut dyn FnMut(&str, Vec<u8>) -> Result<()>) -> Result<()> {
        for hash in hashes {
            receive(hash, self.get(hash)?)?;
        }
        Ok(())
    }
}

impl Blobs for WebBlobs {
    fn get(&self, hash: &str) -> Result<Vec<u8>> {
        let reply = self.request(endpoints::GetBlob { vault_id: &self.vault_id, hash })?;
        match reply.status {
            200..=299 => Ok(reply.body),
            404 => Err(Error::NotFound(hash.to_owned())),
            _ => Err(http_error(&reply)),
        }
    }

    fn get_timed(&self, hash: &str) -> Result<(Vec<u8>, FetchTiming)> {
        let start = Instant::now();
        let bytes = self.get(hash)?;
        let timing = FetchTiming { wait: start.elapsed(), bytes: bytes.len(), ..FetchTiming::default() };
        Ok((bytes, timing))
    }

    fn get_many(&self, hashes: &[String], op: &crate::vault::Op, receive: &mut dyn FnMut(&str, Vec<u8>) -> Result<()>) -> Result<()> {
        for hashes in hashes.chunks(1024) {
            op.check()?;
            if !*self.batch_reads.lock().unwrap() {
                self.individually(hashes, receive)?;
                continue;
            }
            let reply = self.request(endpoints::ReadBlobs { vault_id: &self.vault_id, hashes })?;
            if matches!(reply.status, 404 | 405 | 501) {
                *self.batch_reads.lock().unwrap() = false;
                self.individually(hashes, receive)?;
                continue;
            }
            if !(200..300).contains(&reply.status) {
                return Err(http_error(&reply));
            }
            let mut at = 0usize;
            for hash in hashes {
                let header = reply.body.get(at..at + 36).ok_or_else(|| Error::Format("truncated blob read batch".into()))?;
                if hex::encode(&header[..32]) != *hash {
                    return Err(Error::Format("unexpected hash in blob read batch".into()));
                }
                let length = u32::from_le_bytes(header[32..].try_into().unwrap());
                at += 36;
                if length == u32::MAX {
                    return Err(Error::NotFound(hash.clone()));
                }
                let cipher = reply.body.get(at..at + length as usize).ok_or_else(|| Error::Format("truncated blob read batch".into()))?;
                at += length as usize;
                receive(hash, crate::vault::checked(hash, cipher.to_vec())?)?;
            }
            if at != reply.body.len() {
                return Err(Error::Format("extra blob read records".into()));
            }
        }
        Ok(())
    }

    fn put(&self, hash: &str, bytes: &[u8]) -> Result<()> {
        let reply = self.request(endpoints::PutBlob { vault_id: &self.vault_id, hash, bytes: bytes.to_vec() })?;
        if (200..300).contains(&reply.status) { Ok(()) } else { Err(http_error(&reply)) }
    }

    fn existing(&self, hashes: &[String]) -> Result<HashSet<String>> {
        #[derive(Deserialize)]
        struct Reply {
            existing: Vec<String>,
        }
        let mut found = HashSet::new();
        for chunk in hashes.chunks(1_000) {
            let reply = self.request(endpoints::BlobsExist { vault_id: &self.vault_id, hashes: chunk })?;
            if !(200..300).contains(&reply.status) {
                return Err(http_error(&reply));
            }
            let reply: Reply = serde_json::from_slice(&reply.body)?;
            found.extend(reply.existing);
        }
        Ok(found)
    }

    fn pack_size(&self) -> Option<usize> {
        #[derive(Deserialize)]
        struct Reply {
            pack_size: i64,
        }
        let mut known = self.pack_size.lock().unwrap();
        if let Some(size) = *known {
            return size;
        }
        let reply = self.request(endpoints::BlobConfig { vault_id: &self.vault_id }).ok()?;
        let size = if reply.status >= 400 {
            None
        } else {
            let reply: Reply = serde_json::from_slice(&reply.body).ok()?;
            usize::try_from(reply.pack_size).ok().filter(|&size| size > 0)
        };
        *known = Some(size);
        size
    }

    fn put_batch(&self, items: &[&(String, Vec<u8>)]) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let reply = self.request(endpoints::PutBlobBatch { vault_id: &self.vault_id, items })?;
        if (200..300).contains(&reply.status) { Ok(()) } else { Err(http_error(&reply)) }
    }
}
