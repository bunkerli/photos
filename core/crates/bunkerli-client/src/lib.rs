//! The server's HTTP API as the apps use it: accounts, the commit log with its hash chain, index
//! pointers, leases, mirror settings and shares. Everything sent is ciphertext or derived on the
//! device; no plaintext and no keys cross this boundary.

mod chain;
mod client;
mod error;
mod http;
mod models;
pub mod shares;

pub use chain::{ChainPin, CommitChain, FilePinStore, MemoryPinStore, PinStore};
pub use client::Client;
pub use error::{ApiError, ApiResult};
pub use http::{BoxFuture, Http, Method, NoServer, Request, Response};
#[cfg(not(target_arch = "wasm32"))]
pub use http::{ReqwestHttp, upgraded_server_url};
pub use models::*;
pub use shares::{BUNDLE_FORMAT, InboxEntry, OpenedShare, Publish, ShareBundle, ShareLink, ShareMember, ShareMode, ShareSummary, token_hash};
