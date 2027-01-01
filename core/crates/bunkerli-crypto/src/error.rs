use std::fmt;

#[derive(Debug)]
pub enum Error {
    Auth,
    NotFound(String),
    Network(String),
    Http { status: u16, message: String },
    Format(String),
    Cancelled,
    Io(String),
    /// The mirror lease is not ours to work under (lost, or too little of it left to start).
    Lease(String),
    /// The blob is not on the server yet: an entry made on this device that has not been uploaded.
    NotUploaded(String),
    /// The local head changed while a draft of it was being made.
    Busy(String),
    /// The server's commit log is not what this device already saw: a record was altered,
    /// reordered, dropped, or the log was cut back.
    Tampered(String),
    /// The photo is in the Hidden library now, and is being asked for from outside it.
    Withheld,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// The server refused a write because the account's storage is full (507
    /// `storage_limit_exceeded`, which the message carries from the response body).
    pub fn is_storage_limit(&self) -> bool {
        matches!(self, Error::Http { status: 507, message } if message.contains("storage_limit_exceeded"))
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Error::Auth => "auth",
            Error::NotFound(_) => "not_found",
            Error::Network(_) => "network",
            Error::Http { .. } => "http",
            Error::Format(_) => "format",
            Error::Cancelled => "cancelled",
            Error::Io(_) => "io",
            Error::Lease(_) => "lease",
            Error::NotUploaded(_) => "not_uploaded",
            Error::Busy(_) => "busy",
            Error::Tampered(_) => "tampered",
            Error::Withheld => "withheld",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Auth => write!(f, "authentication failed (wrong key or damaged data)"),
            Error::NotFound(h) => write!(f, "blob not found: {h}"),
            Error::Network(m) => write!(f, "network error: {m}"),
            Error::Http { status, message } => write!(f, "server error {status}: {message}"),
            Error::Format(m) => write!(f, "format error: {m}"),
            Error::Cancelled => write!(f, "cancelled"),
            Error::Io(m) => write!(f, "io error: {m}"),
            Error::Lease(m) => write!(f, "mirror lease: {m}"),
            Error::NotUploaded(h) => write!(f, "not uploaded yet: {h}"),
            Error::Busy(m) => write!(f, "busy: {m}"),
            Error::Tampered(m) => write!(f, "commit log tampered: {m}"),
            Error::Withheld => write!(f, "in the Hidden library"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Format(e.to_string())
    }
}

#[cfg(feature = "rusqlite")]
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Io(format!("database: {e}"))
    }
}
