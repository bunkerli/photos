use std::sync::Arc;

use crate::blobs::Blobs;
use crate::error::{Error, Result};
use crate::vault::Op;

const ZEROS: &str = "00000000000000000000000000000000";

pub fn placeholder_hash(op: &str, path: &[String]) -> String {
    let mut hasher = blake3::Hasher::new();
    // Fixed deployed protocol namespace; product renames must preserve these bytes.
    hasher.update(b"\x74\x72\x75\x68\x65-pending/");
    hasher.update(op.as_bytes());
    hasher.update(b"/");
    hasher.update(path.join("/").as_bytes());
    format!("{ZEROS}{}", hex::encode(&hasher.finalize().as_bytes()[..16]))
}

pub fn is_placeholder(hash: &str) -> bool {
    hash.len() == 64 && hash.starts_with(ZEROS)
}

pub struct GuardedBlobs(pub Arc<dyn Blobs>);

impl GuardedBlobs {
    fn check(hash: &str) -> Result<()> {
        if is_placeholder(hash) { Err(Error::NotUploaded(hash.to_string())) } else { Ok(()) }
    }
}

impl Blobs for GuardedBlobs {
    fn get_many(&self, hashes: &[String], op: &Op,
        receive: &mut dyn FnMut(&str, Vec<u8>) -> Result<()>) -> Result<()> {
        for hash in hashes { Self::check(hash)?; }
        self.0.get_many(hashes, op, receive)
    }

    fn get(&self, hash: &str) -> Result<Vec<u8>> {
        Self::check(hash)?;
        self.0.get(hash)
    }

    fn get_timed(&self, hash: &str) -> Result<(Vec<u8>, crate::blobs::FetchTiming)> {
        Self::check(hash)?;
        self.0.get_timed(hash)
    }

    fn get_timed_async<'a>(&'a self, hash: &'a str) -> crate::blobs::BoxFuture<'a, Result<(Vec<u8>, crate::blobs::FetchTiming)>> {
        if let Err(e) = Self::check(hash) {
            return Box::pin(async move { Err(e) });
        }
        self.0.get_timed_async(hash)
    }

    fn put(&self, hash: &str, bytes: &[u8]) -> Result<()> {
        Self::check(hash)?;
        self.0.put(hash, bytes)
    }

    fn put_cancellable(&self, hash: &str, bytes: &[u8], op: &Op) -> Result<()> {
        Self::check(hash)?;
        self.0.put_cancellable(hash, bytes, op)
    }

    fn existing(&self, hashes: &[String]) -> Result<std::collections::HashSet<String>> {
        self.0.existing(hashes)
    }

    fn pack_size(&self) -> Option<usize> {
        self.0.pack_size()
    }

    fn put_batch(&self, items: &[&(String, Vec<u8>)]) -> Result<()> {
        for item in items {
            Self::check(&item.0)?;
        }
        self.0.put_batch(items)
    }

    fn put_batch_cancellable(&self, items: &[&(String, Vec<u8>)], op: &Op) -> Result<()> {
        for item in items {
            Self::check(&item.0)?;
        }
        self.0.put_batch_cancellable(items, op)
    }
}
