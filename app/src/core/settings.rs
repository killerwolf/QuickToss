//! User settings, stored as JSON next to where the Electron build kept them.
//!
//! Port of `electron/settings-store.ts`. The on-disk path and key names are
//! deliberately unchanged, so anyone upgrading from the Electron build keeps
//! the preferences they already set.

use anyhow::{Context, Result};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Settings {
    /// Audio feedback on each decision.
    #[serde(rename = "soundEffects")]
    pub sound_effects: bool,

    /// Ask before moving a file to the Trash. On by default, because the
    /// keyboard shortcuts are fast enough to fire by accident.
    #[serde(rename = "confirmDelete")]
    pub confirm_toss: bool,
}

const SOUND_EFFECTS: &str = "soundEffects";
const CONFIRM_TOSS: &str = "confirmDelete";

impl Default for Settings {
    fn default() -> Self {
        Self {
            sound_effects: true,
            confirm_toss: true,
        }
    }
}

/// `~/Library/Application Support/QuickToss/settings.json` on macOS — the same
/// file Electron's `app.getPath("userData")` resolved to.
pub fn default_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("QuickToss").join("settings.json"))
}

/// Read settings, falling back to defaults for anything missing.
///
/// A malformed or unreadable file is not worth interrupting the user over —
/// they came here to clear out a folder, not to debug a config file — so it
/// degrades to defaults and says so in the log.
pub fn load(path: &Path) -> Settings {
    let Ok(contents) = fs::read_to_string(path) else {
        return Settings::default();
    };

    let saved: serde_json::Value = match serde_json::from_str(&contents) {
        Ok(saved) => saved,
        Err(error) => {
            eprintln!(
                "Ignoring unreadable settings at {}: {error}",
                path.display()
            );
            return Settings::default();
        }
    };

    // One at a time: a value that makes no sense doesn't cost the other.
    let defaults = Settings::default();
    let read = |key: &str, default: bool| saved[key].as_bool().unwrap_or(default);
    Settings {
        sound_effects: read(SOUND_EFFECTS, defaults.sound_effects),
        confirm_toss: read(CONFIRM_TOSS, defaults.confirm_toss),
    }
}

pub fn save(path: &Path, settings: &Settings) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("creating settings directory {}", parent.display()))?;
    }

    let json = serde_json::to_string_pretty(settings)?;

    // Written beside it and renamed over it, so a crash or a full disk leaves
    // the old settings rather than half of the new ones.
    let staged = path.with_extension(format!("json.{}.tmp", std::process::id()));
    fs::write(&staged, json)
        .and_then(|()| fs::rename(&staged, path))
        .inspect_err(|_| {
            let _ = fs::remove_file(&staged);
        })
        .with_context(|| format!("writing settings to {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("quicktoss-settings-test-{name}"));
        let _ = fs::remove_dir_all(&dir);
        dir.join("settings.json")
    }

    #[test]
    fn missing_file_yields_defaults() {
        let settings = load(&temp_file("missing"));
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn round_trips_through_disk() {
        let path = temp_file("round-trip");
        let written = Settings {
            sound_effects: false,
            confirm_toss: false,
        };

        save(&path, &written).unwrap();

        assert_eq!(load(&path), written);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn reads_settings_written_by_the_electron_build() {
        // The old app wrote three camelCase keys. videoAutoplay no longer has
        // anything to control, but its presence must not stop the other two
        // from being honoured.
        let path = temp_file("electron-format");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            r#"{"soundEffects": false, "videoAutoplay": true, "confirmDelete": false}"#,
        )
        .unwrap();

        let settings = load(&path);

        assert!(!settings.sound_effects);
        assert!(!settings.confirm_toss);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn malformed_json_degrades_to_defaults() {
        let path = temp_file("malformed");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        for contents in ["{not json", "", "[1]", "null", "3"] {
            fs::write(&path, contents).unwrap();
            assert_eq!(load(&path), Settings::default(), "{contents}");
        }
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_key_of_the_wrong_type_keeps_the_other_one() {
        let path = temp_file("wrong-type");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"{"soundEffects": "no", "confirmDelete": false}"#).unwrap();

        let settings = load(&path);

        assert!(settings.sound_effects);
        assert!(!settings.confirm_toss);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_missing_key_keeps_the_other_one() {
        let path = temp_file("partial");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"{"confirmDelete": false}"#).unwrap();

        let settings = load(&path);

        assert!(settings.sound_effects);
        assert!(!settings.confirm_toss);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_failed_save_leaves_the_old_settings_and_no_litter() {
        let path = temp_file("atomic");
        // A directory where the file should be: the final rename can't succeed.
        fs::create_dir_all(path.join("occupied")).unwrap();

        assert!(save(&path, &Settings::default()).is_err());

        assert!(path.join("occupied").exists());
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn saving_over_existing_settings_leaves_one_file() {
        let path = temp_file("overwrite");
        save(&path, &Settings::default()).unwrap();
        let quiet = Settings {
            sound_effects: false,
            ..Settings::default()
        };
        save(&path, &quiet).unwrap();

        assert_eq!(load(&path), quiet);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
