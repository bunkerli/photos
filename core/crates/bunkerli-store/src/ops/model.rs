use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What a step can wait for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "c", rename_all = "snake_case")]
pub enum Condition {
    Online,
    UploadsAllowed,
    Charging,
    /// The account has room for new blobs: not refused for storage since the host last said so.
    StorageAvailable,
    /// The operation's result is on the server.
    OperationPushed { op: String },
    /// Held until the host's commit driver says the operation's result is on the server.
    Driver,
    /// A commit is queued behind the one the host is making; the queue lets one commit at a
    /// time start, in the order they queued.
    DriverTurn,
    /// The operation's children moved on since `seen` ([children_seen](super::db::children_seen)):
    /// a step of one finished, one ended, or the operation was closed.
    ChildrenChanged { op: String, seen: String },
    /// Every one of `ops` waits at its push for the group's leader, or has ended.
    GroupAtPush { ops: Vec<String> },
}

impl Condition {
    /// The text stored in `steps.wait`; the scheduler also matches it exactly in SQL.
    pub fn key(&self) -> String {
        serde_json::to_string(self).expect("a condition is plain data")
    }

    pub fn parse(text: &str) -> Option<Condition> {
        serde_json::from_str(text).ok()
    }
}

/// What the host tells the store about the device. Whether Wi-Fi-only or a hotspot rules uploads
/// out is decided by the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flags {
    pub online: bool,
    pub uploads_allowed: bool,
    pub charging: bool,
    /// The server refused a blob because the account's storage is full; steps that send wait
    /// on [Condition::StorageAvailable] until the host clears it.
    pub storage_full: bool,
}

impl Default for Flags {
    fn default() -> Self {
        Flags { online: true, uploads_allowed: true, charging: false, storage_full: false }
    }
}

impl Flags {
    /// Whether a flag condition holds; `None` for the conditions that are not flags.
    pub fn holds(&self, condition: &Condition) -> Option<bool> {
        match condition {
            Condition::Online => Some(self.online),
            Condition::UploadsAllowed => Some(self.uploads_allowed),
            Condition::Charging => Some(self.charging),
            Condition::StorageAvailable => Some(!self.storage_full),
            _ => None,
        }
    }
}

/// What a step uses while it runs; each has a limit on how many run at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Resource {
    None,
    Cpu,
    Disk,
    Network,
    /// Work only the host can do (the platform's image decoders).
    Host,
}

impl Resource {
    pub const ALL: [Resource; 5] = [Resource::None, Resource::Cpu, Resource::Disk, Resource::Network, Resource::Host];

    pub fn lane(self) -> &'static str {
        match self {
            Resource::None => "none",
            Resource::Cpu => "cpu",
            Resource::Disk => "disk",
            Resource::Network => "network",
            Resource::Host => "host",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Background,
    Upload,
    UserAction,
}

impl Priority {
    pub fn rank(self) -> i64 {
        match self {
            Priority::Background => 1,
            Priority::Upload => 2,
            Priority::UserAction => 3,
        }
    }
}

/// What a step answers.
#[derive(Debug)]
pub enum Outcome {
    /// Finished: everything the step did to the head, variables and statuses is stored.
    Done,
    /// Not yet: run again after the delay. Counts no attempt.
    RetryAfter(Duration),
    /// Park until the condition holds.
    WaitFor(Condition),
    /// Failed for good; the operation fails until it is retried.
    Fail(String),
}

/// What the store needs to know about a step to schedule it. The step's own code lives with the
/// app (see `StepRegistry`).
#[derive(Clone, Debug)]
pub struct StepInfo {
    pub kind: String,
    pub resource: Resource,
    /// The core lane runs the steps that change the local head, one at a time and in batches.
    pub core: bool,
    pub ordered: bool,
    /// Waits for the operation to be closed and its children to settle.
    pub after_children: bool,
    pub max_batch: usize,
    /// Paths (already normalised) the step touches; later operations wait for earlier ones that
    /// touch the same paths. An empty path is the whole head.
    pub touches: Vec<Vec<String>>,
    pub dependencies: Option<Vec<i64>>,
    /// The host runs it, not the store (an image decode): the input to send, with `{"$var": name}`
    /// placeholders still in it.
    pub host_input: Option<Value>,
    /// A host step whose failure is not a failure: its variables stay unset and the operation
    /// goes on.
    pub optional: bool,
}

impl StepInfo {
    pub fn lane(&self) -> &'static str {
        if self.core { "core" } else { self.resource.lane() }
    }
}

/// A durable unit of work to be stored: an upload batch, a move. The store keeps `spec` as the
/// operation kind wrote it (a few queries read `batch_id` and `owner` from it) and each step's
/// JSON, including its `type`; the registry gives steps behaviour.
#[derive(Clone, Debug, PartialEq)]
pub struct NewOperation {
    /// Stored as `operations.kind`.
    pub kind: String,
    pub spec: Value,
    pub user_level: bool,
    pub priority: Priority,
    /// A parent that is still to be given children until it is closed.
    pub open_for_children: bool,
    pub vars: std::collections::BTreeMap<String, String>,
    pub steps: Vec<Value>,
}

impl NewOperation {
    pub fn new(kind: &str, steps: Vec<Value>) -> NewOperation {
        NewOperation {
            kind: kind.into(),
            spec: serde_json::json!({"type": "generic", "kind": kind}),
            user_level: true,
            priority: Priority::UserAction,
            open_for_children: false,
            vars: Default::default(),
            steps,
        }
    }
}

/// Where an operation stands, for listings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpInfo {
    pub id: String,
    pub kind: String,
    pub state: String,
    pub parent: Option<String>,
    pub user_level: bool,
    pub closed: bool,
    pub error: Option<String>,
    pub steps_done: i64,
    pub steps_total: i64,
}

/// 5 s doubling to 5 min, plus up to 20 % jitter (0 to 1).
pub fn backoff_delay(base: Duration, max: Duration, attempt: u32, jitter: f64) -> Duration {
    let raw = base * 2u32.pow(attempt.saturating_sub(1).min(6));
    let capped = raw.min(max);
    capped + Duration::from_micros((capped.as_micros() as f64 * 0.2 * jitter.clamp(0.0, 1.0)).round() as u64)
}
