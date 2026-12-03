//! Moving a file to the Trash. Never a permanent delete: recovering a mistake
//! is a matter of opening the Trash, which is what makes going fast safe.

use std::path::{Path, PathBuf};

use crate::core::error::TrashError;

pub trait Trash: Send + Sync {
    /// Move a file to the Trash, and say where in the Trash it ended up when
    /// the system tells us. Blocking; call it off the main thread.
    fn discard(&self, path: &Path) -> Result<Option<PathBuf>, TrashError>;
}

pub struct SystemTrash;

/// `NSFileManager` rather than asking the Finder through AppleScript: no
/// automation permission to grant, no process started per file, no second
/// sound on top of ours, and the answer includes where the file went.
#[cfg(target_os = "macos")]
impl Trash for SystemTrash {
    fn discard(&self, path: &Path) -> Result<Option<PathBuf>, TrashError> {
        use objc2::rc::autoreleasepool;
        use objc2_foundation::{NSFileManager, NSURL};

        autoreleasepool(|_| {
            let url = NSURL::from_file_path(path)
                .ok_or_else(|| TrashError::Other("the path cannot be used as a URL".into()))?;

            let mut landed = None;
            NSFileManager::defaultManager()
                .trashItemAtURL_resultingItemURL_error(&url, Some(&mut landed))
                .map_err(|error| classify(&error))?;

            Ok(landed.and_then(|url| url.to_file_path()))
        })
    }
}

#[cfg(target_os = "macos")]
fn classify(error: &objc2_foundation::NSError) -> TrashError {
    use objc2_foundation::{
        NSCocoaErrorDomain, NSFeatureUnsupportedError, NSFileNoSuchFileError,
        NSFileReadNoPermissionError, NSFileReadNoSuchFileError, NSFileWriteNoPermissionError,
    };

    let code = error.code();
    // SAFETY: a constant string exported by Foundation, valid for the life of
    // the process.
    let cocoa = unsafe { NSCocoaErrorDomain };

    if &*error.domain() != cocoa {
        return TrashError::Other(error.localizedDescription().to_string());
    }
    if code == NSFileNoSuchFileError || code == NSFileReadNoSuchFileError {
        TrashError::Missing
    } else if code == NSFileWriteNoPermissionError || code == NSFileReadNoPermissionError {
        TrashError::NotPermitted
    } else if code == NSFeatureUnsupportedError {
        TrashError::NoTrash
    } else {
        TrashError::Other(error.localizedDescription().to_string())
    }
}

#[cfg(not(target_os = "macos"))]
impl Trash for SystemTrash {
    fn discard(&self, path: &Path) -> Result<Option<PathBuf>, TrashError> {
        trash::delete(path)
            .map(|()| None)
            .map_err(|error| TrashError::Other(error.to_string()))
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("quicktoss-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The real Trash, with a file made for the purpose. It is put back
    /// afterwards where macOS allows it, so a test run leaves nothing behind.
    #[test]
    fn a_tossed_file_really_lands_in_the_trash() {
        let dir = scratch("trash");
        let path = dir.join(format!("quicktoss-trash-test-{}.txt", std::process::id()));
        fs::write(&path, b"made by a QuickToss test").unwrap();

        let landed = SystemTrash
            .discard(&path)
            .expect("the Trash should take it")
            .expect("macOS says where it went");

        assert!(!path.exists());
        assert!(
            landed.components().any(|c| c.as_os_str() == ".Trash"),
            "landed in {}",
            landed.display()
        );

        if fs::rename(&landed, &path).is_ok() {
            assert_eq!(fs::read(&path).unwrap(), b"made by a QuickToss test");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_gone_is_reported_as_missing() {
        let gone = scratch("trash-missing").join("nothing.txt");
        assert_eq!(SystemTrash.discard(&gone), Err(TrashError::Missing));
    }
}
