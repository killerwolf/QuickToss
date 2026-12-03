//! The triage session: which files are left, what you decided about each one,
//! and the undo stack behind `Cmd+Z`.
//!
//! Port of the old `src/hooks/useFileSession.ts`. It is deliberately free of
//! any GPUI or filesystem dependency — the trash call is an effect, and the
//! state machine only calls `record` once the file has actually moved, so a failed
//! trash operation can never be recorded as if it had succeeded.

use std::path::PathBuf;

use crate::core::files::FileItem;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Toss,
    Keep,
}

/// One entry on the undo stack: what you decided, and where in the queue you
/// were when you decided it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionRecord {
    pub decision: Decision,
    pub file_index: usize,
    pub file: FileItem,
    /// Where a tossed file went, when the Trash said: undoing starts there.
    pub trashed_to: Option<InTrash>,
}

/// A file in the Trash, recognisable: another may take its place there under
/// the same name once the Trash has been emptied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InTrash {
    pub path: PathBuf,
    /// Device and file number, when they could be read.
    pub id: Option<(u64, u64)>,
}

#[derive(Debug, Default)]
pub struct Session {
    pub files: Vec<FileItem>,
    pub current_index: usize,
    pub tossed: Vec<FileItem>,
    pub kept: Vec<FileItem>,
    pub folder_path: Option<PathBuf>,
    pub undo_stack: Vec<DecisionRecord>,
}

impl Session {
    pub fn start(&mut self, files: Vec<FileItem>, folder_path: PathBuf) {
        *self = Session {
            files,
            folder_path: Some(folder_path),
            ..Session::default()
        };
    }

    pub fn reset(&mut self) {
        *self = Session::default();
    }

    pub fn current(&self) -> Option<&FileItem> {
        self.files.get(self.current_index)
    }

    /// The files worth having a preview ready for: the one in front, then the
    /// next, then the previous. Not a previous one that was tossed: it isn't
    /// there any more, and undoing must not show it as if it were.
    pub fn nearby(&self) -> Vec<FileItem> {
        let at = self.current_index;
        let previous = at
            .checked_sub(1)
            .and_then(|index| self.files.get(index))
            .filter(|file| self.tossed.iter().all(|tossed| tossed.path != file.path));

        if self.files.is_empty() || at > self.files.len() {
            return vec![];
        }
        [self.files.get(at), self.files.get(at + 1), previous]
            .into_iter()
            .flatten()
            .cloned()
            .collect()
    }

    /// A fresh, never-started session isn't "complete" just because
    /// `current_index` (0) already meets `files.len()` (0).
    pub fn is_complete(&self) -> bool {
        !self.files.is_empty() && self.current_index >= self.files.len()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// How far through the queue you are, as 0.0..=1.0, for the progress bar.
    pub fn progress(&self) -> f32 {
        if self.files.is_empty() {
            return 0.0;
        }
        (self.current_index as f32 / self.files.len() as f32).clamp(0.0, 1.0)
    }

    /// Commit a decision that has already been carried out.
    ///
    /// The index and the file are passed in rather than read from `self`
    /// because the work is awaited first: by the time it finishes, what the
    /// decision was made about is the authority, not wherever the session
    /// happens to be pointing.
    pub fn record(
        &mut self,
        decision: Decision,
        file_index: usize,
        file: FileItem,
        trashed_to: Option<InTrash>,
    ) {
        let bucket = match decision {
            Decision::Toss => &mut self.tossed,
            Decision::Keep => &mut self.kept,
        };
        bucket.push(file.clone());
        self.undo_stack.push(DecisionRecord {
            decision,
            file_index,
            file,
            trashed_to,
        });
        self.current_index = file_index + 1;
    }

    /// Undo the last decision: stop counting the file and put it back in front,
    /// undecided. For a toss, the file itself is brought back first.
    pub fn undo(&mut self) -> Option<DecisionRecord> {
        let record = self.undo_stack.pop()?;

        let bucket = match record.decision {
            Decision::Toss => &mut self.tossed,
            Decision::Keep => &mut self.kept,
        };
        bucket.retain(|f| f.path != record.file.path);

        self.current_index = record.file_index;
        Some(record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::files::FileKind;
    use std::time::SystemTime;

    fn in_trash(path: &str) -> InTrash {
        InTrash {
            path: path.into(),
            id: Some((1, 2)),
        }
    }

    fn file(name: &str) -> FileItem {
        FileItem {
            name: name.to_string(),
            path: PathBuf::from(format!("/folder/{name}")),
            size: 100,
            modified: SystemTime::UNIX_EPOCH,
            extension: ".txt".to_string(),
            kind: FileKind::Document,
        }
    }

    fn started(names: &[&str]) -> Session {
        let mut session = Session::default();
        session.start(
            names.iter().map(|n| file(n)).collect(),
            PathBuf::from("/folder"),
        );
        session
    }

    fn keep(session: &mut Session) {
        let file = session.current().cloned().expect("a file to keep");
        session.record(Decision::Keep, session.current_index, file, None);
    }

    #[test]
    fn fresh_session_is_not_complete() {
        assert!(!Session::default().is_complete());
    }

    #[test]
    fn is_complete_only_after_the_last_file() {
        let mut session = started(&["a.txt", "b.txt"]);
        assert!(!session.is_complete());

        keep(&mut session);
        assert!(!session.is_complete());

        keep(&mut session);
        assert!(session.is_complete());
    }

    #[test]
    fn undoing_the_last_file_reopens_the_session() {
        let mut session = started(&["a.txt"]);
        keep(&mut session);
        assert!(session.is_complete());

        session.undo();
        assert!(!session.is_complete());
    }

    #[test]
    fn start_sets_up_a_fresh_session_at_index_zero() {
        let session = started(&["a.txt", "b.txt"]);

        assert_eq!(session.files.len(), 2);
        assert_eq!(session.current_index, 0);
        assert_eq!(session.folder_path, Some(PathBuf::from("/folder")));
        assert!(session.tossed.is_empty());
        assert!(session.kept.is_empty());
        assert!(session.undo_stack.is_empty());
    }

    #[test]
    fn keep_advances_and_records_an_undo_entry() {
        let mut session = started(&["a.txt", "b.txt"]);

        keep(&mut session);

        assert_eq!(session.kept, vec![file("a.txt")]);
        assert_eq!(session.current_index, 1);
        assert_eq!(
            session.undo_stack,
            vec![DecisionRecord {
                decision: Decision::Keep,
                file_index: 0,
                file: file("a.txt"),
                trashed_to: None,
            }]
        );
    }

    #[test]
    fn recording_a_toss_commits_and_advances() {
        let mut session = started(&["a.txt", "b.txt"]);

        session.record(
            Decision::Toss,
            0,
            file("a.txt"),
            Some(in_trash("/trash/a.txt")),
        );

        assert_eq!(session.tossed, vec![file("a.txt")]);
        assert_eq!(session.current_index, 1);
        assert_eq!(
            session.undo_stack,
            vec![DecisionRecord {
                decision: Decision::Toss,
                file_index: 0,
                file: file("a.txt"),
                trashed_to: Some(in_trash("/trash/a.txt")),
            }]
        );
    }

    #[test]
    fn undo_walks_back_through_mixed_decisions_in_order() {
        let mut session = started(&["a.txt", "b.txt", "c.txt"]);
        keep(&mut session);
        session.record(
            Decision::Toss,
            1,
            file("b.txt"),
            Some(in_trash("/trash/b.txt")),
        );
        keep(&mut session);

        assert_eq!(session.undo().unwrap().file, file("c.txt"));
        assert_eq!(session.current(), Some(&file("c.txt")));
        assert_eq!(session.undo().unwrap().file, file("b.txt"));
        assert!(session.tossed.is_empty());
        assert_eq!(session.undo().unwrap().file, file("a.txt"));
        assert!(session.kept.is_empty());
        assert!(!session.can_undo());
    }

    #[test]
    fn undo_reverses_a_keep() {
        let mut session = started(&["a.txt"]);
        keep(&mut session);

        session.undo();

        assert!(session.kept.is_empty());
        assert_eq!(session.current_index, 0);
        assert!(session.undo_stack.is_empty());
    }

    #[test]
    fn undo_reverses_the_bookkeeping_of_a_toss() {
        let mut session = started(&["a.txt"]);
        session.record(
            Decision::Toss,
            0,
            file("a.txt"),
            Some(in_trash("/trash/a.txt")),
        );

        session.undo();

        assert!(session.tossed.is_empty());
        assert_eq!(session.current_index, 0);
        assert!(session.undo_stack.is_empty());
    }

    #[test]
    fn undo_is_a_no_op_with_nothing_to_undo() {
        let mut session = started(&["a.txt"]);

        assert!(session.undo().is_none());
        assert_eq!(session.current_index, 0);
    }

    #[test]
    fn reset_clears_the_session() {
        let mut session = started(&["a.txt"]);
        keep(&mut session);

        session.reset();

        assert!(session.files.is_empty());
        assert_eq!(session.folder_path, None);
        assert!(session.kept.is_empty());
    }

    #[test]
    fn progress_tracks_position_through_the_queue() {
        let mut session = started(&["a.txt", "b.txt", "c.txt", "d.txt"]);
        assert_eq!(session.progress(), 0.0);

        keep(&mut session);
        assert_eq!(session.progress(), 0.25);

        keep(&mut session);
        keep(&mut session);
        keep(&mut session);
        assert_eq!(session.progress(), 1.0);
    }

    fn nearby(session: &Session) -> Vec<String> {
        session.nearby().into_iter().map(|f| f.name).collect()
    }

    #[test]
    fn only_the_current_file_and_its_neighbours_are_nearby() {
        let mut session = started(&["a.txt", "b.txt", "c.txt", "d.txt"]);
        assert_eq!(nearby(&session), ["a.txt", "b.txt"]);
        keep(&mut session);
        assert_eq!(nearby(&session), ["b.txt", "c.txt", "a.txt"]);
        keep(&mut session);
        keep(&mut session);
        assert_eq!(nearby(&session), ["d.txt", "c.txt"]);
        keep(&mut session);
        assert_eq!(nearby(&session), ["d.txt"]);
        assert!(nearby(&Session::default()).is_empty());
    }

    #[test]
    fn a_tossed_file_is_not_kept_ready_even_after_undo() {
        let mut session = started(&["a.txt", "b.txt"]);
        session.record(Decision::Toss, 0, file("a.txt"), None);
        assert_eq!(nearby(&session), ["b.txt"]);
    }

    #[test]
    fn two_hundred_files_never_hold_more_than_three() {
        let names: Vec<String> = (0..200).map(|n| format!("{n}.jpg")).collect();
        let mut session = started(&names.iter().map(String::as_str).collect::<Vec<_>>());
        while !session.is_complete() {
            assert!(session.nearby().len() <= 3);
            keep(&mut session);
        }
    }
}
