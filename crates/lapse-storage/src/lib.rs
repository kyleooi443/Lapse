//! Durable storage for file records and the removal flow. SQLite only; never deletes user files.

mod names;
mod removal;
mod store;

pub use removal::{FileCheck, Trash, TrashError};
pub use store::{Error, FileEvent, FileInfo, Folder, HistoryEntry, Store, StoredFile};

#[cfg(test)]
mod tests;
