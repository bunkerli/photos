//! What Keep's screens show of the Files folder, worked out here so a host only reads windows:
//! a folder sorted and filtered with its missing sizes and thumbnails fetched for the rows in
//! view, drops and picks planned and queued as one batch, the duplicates, the file count and the files
//! with unresolved versions.

pub mod archives;
pub mod conflicts;
pub mod contents;
pub mod drop;
pub mod dwell;
pub mod folder;
pub mod options;
pub mod search;
