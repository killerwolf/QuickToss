//! What can go wrong, in terms the state machine can tell apart.

use std::fmt;

/// Why a file didn't make it to the Trash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrashError {
    /// It isn't where it was.
    Missing,
    /// macOS won't let this app, or this user, move it.
    NotPermitted,
    /// The volume it lives on has no Trash. Nothing is deleted instead.
    NoTrash,
    Other(String),
}

impl fmt::Display for TrashError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TrashError::Missing => f.write_str("the file is no longer there"),
            TrashError::NotPermitted => f.write_str("not permitted to move the file"),
            TrashError::NoTrash => f.write_str("this volume has no Trash"),
            TrashError::Other(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for TrashError {}

/// Why a tossed file couldn't be brought back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreError {
    /// It isn't in the Trash any more, or what is there isn't it.
    Missing,
    /// Something has its name now. It is never replaced.
    Occupied,
    /// The folder it came from is gone.
    NoFolder,
    NotPermitted,
    Other(String),
}

impl fmt::Display for RestoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RestoreError::Missing => f.write_str("it is no longer in the Trash"),
            RestoreError::Occupied => f.write_str("another file has its name now"),
            RestoreError::NoFolder => f.write_str("the folder it came from is gone"),
            RestoreError::NotPermitted => f.write_str("macOS didn\u{2019}t allow it"),
            RestoreError::Other(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for RestoreError {}
