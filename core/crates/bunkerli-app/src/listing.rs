//! A folder as the file browsers read it: the entries of the local head with the upload state of
//! each (`BrowserItem` in `browser_item.dart`).

use bunkerli_core::roots::placeholder::is_placeholder;
use bunkerli_store::live::{DirListing, LiveQuery};
use bunkerli_store::{Error, Result};
use serde_json::Value;

use crate::vault::VaultApp;

#[derive(Clone, Debug, PartialEq)]
pub struct BrowserItem {
    pub name: String,
    pub is_dir: bool,
    /// A structured index kept in the tree, such as a library's photo index.
    pub is_index: bool,
    /// None for a file not yet uploaded.
    pub hash: Option<String>,
    /// Stable identity; none for one from before ids.
    pub id: Option<String>,
    pub size_bytes: Option<i64>,
    pub child_count: Option<i64>,
    /// None means on the server, nothing pending.
    pub pending_status: Option<String>,
    pub pending_error: Option<String>,
    pub op_id: Option<String>,
    pub pending_inside: i64,
    pub modified: Option<i64>,
    pub created: Option<i64>,
}

impl BrowserItem {
    pub fn is_pending(&self) -> bool {
        self.pending_status.is_some()
    }
}

fn text(v: &Value) -> Option<String> {
    v.as_str().map(String::from)
}

pub fn items_of(result: &Value) -> Vec<BrowserItem> {
    let mut out = Vec::new();
    for row in result["rows"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let r = row.as_array().cloned().unwrap_or_default();
        let get = |i: usize| r.get(i).cloned().unwrap_or(Value::Null);
        let is_dir = get(2).as_str() == Some("dir");
        let hash = text(&get(1)).filter(|h| !is_placeholder(h));
        out.push(BrowserItem {
            name: text(&get(0)).unwrap_or_default(),
            is_dir,
            is_index: get(2).as_str() == Some("index"),
            hash,
            id: text(&get(5)),
            size_bytes: if is_dir { None } else { get(3).as_i64() },
            child_count: if is_dir { get(4).as_i64() } else { None },
            pending_status: text(&get(9)),
            pending_error: text(&get(11)),
            op_id: text(&get(10)),
            pending_inside: get(12).as_i64().unwrap_or(0),
            modified: get(6).as_i64(),
            created: get(7).as_i64(),
        });
    }
    for row in result["missing"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let r = row.as_array().cloned().unwrap_or_default();
        let get = |i: usize| r.get(i).cloned().unwrap_or(Value::Null);
        out.push(BrowserItem {
            name: text(&get(0)).unwrap_or_default(),
            is_dir: false,
            is_index: false,
            hash: None,
            id: text(&get(4)),
            size_bytes: None,
            child_count: None,
            pending_status: text(&get(1)),
            pending_error: text(&get(3)),
            op_id: text(&get(2)),
            pending_inside: 0,
            modified: None,
            created: None,
        });
    }
    out
}

impl VaultApp {
    /// The entries of the folder at `path` in the local head, with their upload states.
    pub async fn listing_for(&self, path: &[String]) -> Result<Vec<BrowserItem>> {
        let query = DirListing { root: "vault".into(), path: path.to_vec() };
        Ok(items_of(&query.run(&self.cx).await?))
    }

    /// [`listing_for`](Self::listing_for) that is empty when the folder cannot be read for want
    /// of a network, as `bestEffortListing` is.
    pub async fn best_effort_listing(&self, path: &[String]) -> Result<Vec<BrowserItem>> {
        match self.listing_for(path).await {
            Err(Error::Network(_)) => Ok(Vec::new()),
            other => other,
        }
    }
}
