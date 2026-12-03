//! Moving a file to the Trash. Never a permanent delete: recovering a mistake
//! is a matter of opening the Trash, which is what makes going fast safe.

use std::path::Path;

use crate::core::error::{RestoreError, TrashError};
use crate::core::session::InTrash;

pub trait Trash: Send + Sync {
    /// Move a file to the Trash, and say where in the Trash it ended up when
    /// the system tells us. Blocking; call it off the main thread.
    fn discard(&self, path: &Path) -> Result<Option<InTrash>, TrashError>;

    /// Bring a file back from the Trash to exactly where it was, never over
    /// something else. Blocking too.
    fn restore(&self, from: &InTrash, to: &Path) -> Result<(), RestoreError>;
}

pub struct SystemTrash;

/// `NSFileManager` rather than asking the Finder through AppleScript: no
/// automation permission to grant, no process started per file, no second
/// sound on top of ours, and the answer includes where the file went.
#[cfg(target_os = "macos")]
impl Trash for SystemTrash {
    fn discard(&self, path: &Path) -> Result<Option<InTrash>, TrashError> {
        use objc2::rc::autoreleasepool;
        use objc2_foundation::{NSFileManager, NSURL};

        autoreleasepool(|_| {
            let url = NSURL::from_file_path(path)
                .ok_or_else(|| TrashError::Other("the path cannot be used as a URL".into()))?;

            let mut landed = None;
            NSFileManager::defaultManager()
                .trashItemAtURL_resultingItemURL_error(&url, Some(&mut landed))
                .map_err(|error| classify(&error))?;

            Ok(landed
                .and_then(|url| url.to_file_path())
                .map(|path| InTrash {
                    id: identity(&path).ok(),
                    path,
                }))
        })
    }

    fn restore(&self, from: &InTrash, to: &Path) -> Result<(), RestoreError> {
        match identity(&from.path) {
            // Same place, another file: the Trash was emptied since.
            Ok(id) if from.id.is_some_and(|expected| expected != id) => {
                return Err(RestoreError::Missing)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(RestoreError::Missing)
            }
            _ => {}
        }
        if to.parent().is_some_and(|folder| !folder.exists()) {
            return Err(RestoreError::NoFolder);
        }

        rename_without_replacing(&from.path, to).map_err(|error| match error.raw_os_error() {
            Some(libc::EEXIST) => RestoreError::Occupied,
            Some(libc::ENOENT) => RestoreError::Missing,
            Some(libc::EPERM | libc::EACCES) => RestoreError::NotPermitted,
            _ => RestoreError::Other(error.to_string()),
        })
    }
}

/// Which file this is, whatever it is called.
#[cfg(target_os = "macos")]
fn identity(path: &Path) -> std::io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(path).map(|metadata| (metadata.dev(), metadata.ino()))
}

/// One step, done by the system: looking first and moving after would leave
/// room for a file to appear in between, and a plain rename would replace it.
/// Where the volume can't do it, nothing is moved.
#[cfg(target_os = "macos")]
fn rename_without_replacing(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: both are nul-terminated and outlive the call, which keeps
    // neither.
    let result = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) };
    match result {
        0 => Ok(()),
        _ => Err(std::io::Error::last_os_error()),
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
    fn discard(&self, path: &Path) -> Result<Option<InTrash>, TrashError> {
        trash::delete(path)
            .map(|()| None)
            .map_err(|error| TrashError::Other(error.to_string()))
    }

    fn restore(&self, _: &InTrash, _: &Path) -> Result<(), RestoreError> {
        Err(RestoreError::Missing)
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("quicktoss-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The real Trash, with a file made for the purpose, brought back after.
    #[test]
    fn a_tossed_file_lands_in_the_trash_and_comes_back() {
        let dir = scratch("trash");
        let path = dir.join(format!("quicktoss-trash-test-{}.txt", std::process::id()));
        fs::write(&path, b"made by a QuickToss test").unwrap();

        let landed = SystemTrash
            .discard(&path)
            .expect("the Trash should take it")
            .expect("macOS says where it went");

        assert!(!path.exists());
        assert!(
            landed
                .path
                .components()
                .any(|c| c.as_os_str() == ".Trash" || c.as_os_str() == ".Trashes"),
            "landed in {}",
            landed.path.display()
        );
        assert!(landed.id.is_some());

        // Something else has the name: neither file is touched.
        fs::write(&path, b"newer").unwrap();
        let refused = SystemTrash.restore(&landed, &path);
        assert_eq!(refused, Err(RestoreError::Occupied));
        assert_eq!(fs::read(&path).unwrap(), b"newer");
        fs::remove_file(&path).unwrap();

        SystemTrash.restore(&landed, &path).expect("comes back");
        assert_eq!(fs::read(&path).unwrap(), b"made by a QuickToss test");

        let again = SystemTrash.restore(&landed, &path);
        assert_eq!(again, Err(RestoreError::Missing));
        let _ = fs::remove_dir_all(&dir);
    }

    // The rest with an ordinary folder standing in for the Trash.

    fn stand_in(dir: &Path) -> InTrash {
        let path = dir.join("in-trash.txt");
        fs::write(&path, b"tossed").unwrap();
        InTrash {
            id: identity(&path).ok(),
            path,
        }
    }

    #[test]
    fn another_file_in_its_place_in_the_trash_is_left_there() {
        let dir = scratch("restore-other");
        let landed = stand_in(&dir);
        let newer = dir.join("newer.txt");
        fs::write(&newer, b"someone else's").unwrap();
        fs::rename(&newer, &landed.path).unwrap();

        let to = dir.join("a.txt");
        let refused = SystemTrash.restore(&landed, &to);

        assert_eq!(refused, Err(RestoreError::Missing));
        assert!(!to.exists());
        assert_eq!(fs::read(&landed.path).unwrap(), b"someone else's");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_moves_when_the_folder_it_came_from_is_gone() {
        let dir = scratch("restore-folder");
        let landed = stand_in(&dir);

        let refused = SystemTrash.restore(&landed, &dir.join("gone").join("a.txt"));

        assert_eq!(refused, Err(RestoreError::NoFolder));
        assert!(landed.path.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_link_that_leads_nowhere_still_has_its_name() {
        let dir = scratch("restore-link");
        let landed = stand_in(&dir);
        let to = dir.join("a.txt");
        std::os::unix::fs::symlink(dir.join("nowhere"), &to).unwrap();

        let refused = SystemTrash.restore(&landed, &to);

        assert_eq!(refused, Err(RestoreError::Occupied));
        assert!(landed.path.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_gone_is_reported_as_missing() {
        let gone = scratch("trash-missing").join("nothing.txt");
        assert_eq!(SystemTrash.discard(&gone), Err(TrashError::Missing));
    }
}
