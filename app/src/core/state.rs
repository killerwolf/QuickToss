//! The state machine: what is on screen, what is in flight, and what each
//! event means.
//!
//! `update` takes an event, changes the state, and returns the work to do as a
//! list of effects. It never does any of that work itself, so every race (a
//! Trash result arriving late, an alert answered twice, a folder opened over
//! another) can be written down as a sequence of events and tested without a
//! window, a file or a clock.

use std::path::PathBuf;

use super::error::{RestoreError, TrashError};
use super::files::FileItem;
use super::session::{Decision, InTrash, Session};
use super::settings::Settings;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Screen {
    #[default]
    Welcome,
    Viewing,
    Complete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Problem,
}

/// A transient message. The id is what lets a message's timer take away that
/// message and not the one that replaced it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Banner {
    pub id: u64,
    pub text: String,
    pub tone: Tone,
}

/// Names one decision, in one session. Every effect a decision sets off carries
/// it, and an answer that comes back with any other ticket is ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ticket {
    pub session: u64,
    pub decision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The alert naming the file is up.
    Confirming,
    /// The flash is on screen; the file hasn't moved yet.
    Flashing,
    /// Waiting on the Trash.
    Trashing,
}

/// The decision being carried out, with the file it was made about. Frozen
/// here, so nothing that happens meanwhile can make it act on another file.
#[derive(Debug, Clone, PartialEq, Eq)]
struct InFlight {
    ticket: Ticket,
    decision: Decision,
    file_index: usize,
    file: FileItem,
    phase: Phase,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    ChooseFolder,
    /// The picker closed, with a folder or without one.
    FolderPicked {
        scan: u64,
        folder: Option<PathBuf>,
    },
    Scanned {
        scan: u64,
        folder: PathBuf,
        files: Result<Vec<FileItem>, String>,
    },
    StartOver,
    ChooseAnother,
    Decide(Decision),
    ConfirmAnswered {
        ticket: Ticket,
        accepted: bool,
    },
    FlashDone(Ticket),
    Trashed {
        ticket: Ticket,
        result: Result<Option<InTrash>, TrashError>,
    },
    Undo,
    Restored {
        ticket: Ticket,
        result: Result<(), RestoreError>,
    },
    ToggleDetails,
    ToggleSettings,
    Dismiss,
    OpenExternally,
    SetSoundEffects(bool),
    SetConfirmToss(bool),
    SettingsNotSaved,
    BannerExpired(u64),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    PromptForFolder {
        scan: u64,
    },
    Scan {
        scan: u64,
        folder: PathBuf,
    },
    /// The file in front changed, or may have.
    ShowCurrent,
    AskToConfirm {
        ticket: Ticket,
        file_name: String,
    },
    PlaySound(Decision),
    StartFlash(Ticket),
    MoveToTrash {
        ticket: Ticket,
        path: PathBuf,
    },
    /// Bring a tossed file back to where it was.
    Restore {
        ticket: Ticket,
        from: InTrash,
        to: PathBuf,
    },
    OpenFile(PathBuf),
    SaveSettings(Settings),
    ExpireBanner(u64),
}

#[derive(Debug, Default)]
pub struct State {
    pub screen: Screen,
    pub session: Session,
    pub settings: Settings,
    pub show_details: bool,
    pub settings_open: bool,
    pub flash: Option<Decision>,
    pub banner: Option<Banner>,
    /// The scan a folder is being picked or read for, if one is.
    scanning: Option<u64>,
    in_flight: Option<InFlight>,
    /// A tossed file being brought back.
    restoring: Option<Ticket>,
    session_id: u64,
    serial: u64,
}

impl State {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            ..Self::default()
        }
    }

    /// A decision is being carried out. Blocks a second one from landing on a
    /// file that's already on its way out.
    pub fn busy(&self) -> bool {
        self.in_flight.is_some() || self.restoring.is_some()
    }

    pub fn scanning(&self) -> bool {
        self.scanning.is_some()
    }

    pub fn update(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::ChooseFolder => self.choose_folder(),
            Event::FolderPicked { scan, folder } => self.folder_picked(scan, folder),
            Event::Scanned {
                scan,
                folder,
                files,
            } => self.scanned(scan, folder, files),
            Event::StartOver => self.start_over(),
            Event::ChooseAnother => {
                let mut effects = self.start_over();
                effects.extend(self.choose_folder());
                effects
            }
            Event::Decide(decision) => self.decide(decision),
            Event::ConfirmAnswered { ticket, accepted } => self.confirmed(ticket, accepted),
            Event::FlashDone(ticket) => self.flash_done(ticket),
            Event::Trashed { ticket, result } => self.trashed(ticket, result),
            Event::Undo => self.undo(),
            Event::Restored { ticket, result } => self.restored(ticket, result),
            Event::ToggleDetails => {
                self.show_details = !self.show_details;
                vec![]
            }
            Event::ToggleSettings => {
                self.settings_open = !self.settings_open;
                vec![]
            }
            Event::Dismiss => {
                self.settings_open = false;
                vec![]
            }
            Event::OpenExternally => self.open_externally(),
            Event::SetSoundEffects(on) => {
                self.settings.sound_effects = on;
                vec![Effect::SaveSettings(self.settings)]
            }
            Event::SetConfirmToss(on) => {
                self.settings.confirm_toss = on;
                vec![Effect::SaveSettings(self.settings)]
            }
            Event::SettingsNotSaved => {
                vec![self.say("Couldn't save your settings.".into(), Tone::Problem)]
            }
            Event::BannerExpired(id) => {
                if self.banner.as_ref().is_some_and(|banner| banner.id == id) {
                    self.banner = None;
                }
                vec![]
            }
        }
    }

    // ---- folders ----------------------------------------------------------

    fn choose_folder(&mut self) -> Vec<Effect> {
        if self.scanning() || self.busy() || self.settings_open {
            return vec![];
        }
        let scan = self.next_serial();
        self.scanning = Some(scan);
        vec![Effect::PromptForFolder { scan }]
    }

    fn folder_picked(&mut self, scan: u64, folder: Option<PathBuf>) -> Vec<Effect> {
        if self.scanning != Some(scan) {
            return vec![];
        }
        match folder {
            Some(folder) => vec![Effect::Scan { scan, folder }],
            // Cancelled: whatever was on screen stays there.
            None => {
                self.scanning = None;
                vec![]
            }
        }
    }

    fn scanned(
        &mut self,
        scan: u64,
        folder: PathBuf,
        files: Result<Vec<FileItem>, String>,
    ) -> Vec<Effect> {
        if self.scanning != Some(scan) {
            return vec![];
        }
        self.scanning = None;

        match files {
            Ok(files) if files.is_empty() => {
                let name = folder
                    .file_name()
                    .unwrap_or(folder.as_os_str())
                    .to_string_lossy()
                    .into_owned();
                vec![self.say(format!("Nothing to sort through in {name}."), Tone::Neutral)]
            }
            Ok(files) => {
                self.session.start(files, folder);
                self.forget_in_flight();
                self.session_id = self.next_serial();
                self.screen = Screen::Viewing;
                self.show_details = false;
                vec![Effect::ShowCurrent]
            }
            Err(_) => vec![self.say("Couldn't read that folder.".into(), Tone::Problem)],
        }
    }

    fn start_over(&mut self) -> Vec<Effect> {
        if self.busy() || self.settings_open {
            return vec![];
        }
        self.session.reset();
        self.forget_in_flight();
        self.session_id = self.next_serial();
        self.screen = Screen::Welcome;
        self.show_details = false;
        self.banner = None;
        vec![Effect::ShowCurrent]
    }

    // ---- decisions --------------------------------------------------------

    fn decide(&mut self, decision: Decision) -> Vec<Effect> {
        if self.screen != Screen::Viewing || self.busy() || self.scanning() || self.settings_open {
            return vec![];
        }
        let Some(file) = self.session.current().cloned() else {
            return vec![];
        };
        let ticket = Ticket {
            session: self.session_id,
            decision: self.next_serial(),
        };

        // Only a toss asks: it is the one irreversible-feeling action here.
        let ask = decision == Decision::Toss && self.settings.confirm_toss;
        let file_name = file.name.clone();

        self.in_flight = Some(InFlight {
            ticket,
            decision,
            file_index: self.session.current_index,
            file,
            phase: Phase::Confirming,
        });

        if ask {
            vec![Effect::AskToConfirm { ticket, file_name }]
        } else {
            self.flash(ticket)
        }
    }

    fn confirmed(&mut self, ticket: Ticket, accepted: bool) -> Vec<Effect> {
        if !self.is_in(ticket, Phase::Confirming) {
            return vec![];
        }
        if !accepted {
            self.in_flight = None;
            return vec![];
        }
        self.flash(ticket)
    }

    /// Show the decision, then carry it out once it has been seen.
    fn flash(&mut self, ticket: Ticket) -> Vec<Effect> {
        let Some(in_flight) = &mut self.in_flight else {
            return vec![];
        };
        in_flight.phase = Phase::Flashing;
        self.flash = Some(in_flight.decision);

        let mut effects = vec![];
        if self.settings.sound_effects {
            effects.push(Effect::PlaySound(in_flight.decision));
        }
        effects.push(Effect::StartFlash(ticket));
        effects
    }

    fn flash_done(&mut self, ticket: Ticket) -> Vec<Effect> {
        if !self.is_in(ticket, Phase::Flashing) {
            return vec![];
        }
        let Some(in_flight) = &mut self.in_flight else {
            return vec![];
        };
        match in_flight.decision {
            Decision::Keep => self.record(None),
            Decision::Toss => {
                in_flight.phase = Phase::Trashing;
                vec![Effect::MoveToTrash {
                    ticket,
                    path: in_flight.file.path.clone(),
                }]
            }
        }
    }

    fn trashed(
        &mut self,
        ticket: Ticket,
        result: Result<Option<InTrash>, TrashError>,
    ) -> Vec<Effect> {
        if !self.is_in(ticket, Phase::Trashing) {
            return vec![];
        }
        if let Ok(trashed_to) = result {
            return self.record(trashed_to);
        }

        // Nothing is recorded: the session only learns about a toss that
        // actually happened, so the file stays in front of you.
        self.flash = None;
        let name = match self.in_flight.take() {
            Some(in_flight) => in_flight.file.name,
            None => return vec![],
        };
        vec![self.say(
            format!("Couldn't move \u{201c}{name}\u{201d} to the Trash."),
            Tone::Problem,
        )]
    }

    /// The decision in flight happened: count it and move on.
    fn record(&mut self, trashed_to: Option<InTrash>) -> Vec<Effect> {
        self.flash = None;
        if let Some(done) = self.in_flight.take() {
            self.session
                .record(done.decision, done.file_index, done.file, trashed_to);
        }
        if self.session.is_complete() {
            self.screen = Screen::Complete;
        }
        vec![Effect::ShowCurrent]
    }

    fn undo(&mut self) -> Vec<Effect> {
        if self.busy() || self.scanning() || self.settings_open {
            return vec![];
        }
        let Some(last) = self.session.undo_stack.last().cloned() else {
            return vec![];
        };
        if last.decision == Decision::Keep {
            return self.step_back();
        }

        // The file first: a toss is only undone once the file is really back.
        let Some(from) = last.trashed_to else {
            return self.not_restored(RestoreError::Missing);
        };
        let ticket = Ticket {
            session: self.session_id,
            decision: self.next_serial(),
        };
        self.restoring = Some(ticket);
        vec![Effect::Restore {
            ticket,
            from,
            to: last.file.path,
        }]
    }

    fn restored(&mut self, ticket: Ticket, result: Result<(), RestoreError>) -> Vec<Effect> {
        if self.restoring != Some(ticket) || ticket.session != self.session_id {
            return vec![];
        }
        self.restoring = None;
        match result {
            Ok(()) => self.step_back(),
            Err(error) => self.not_restored(error),
        }
    }

    /// The last file tossed stays tossed, and the reason is said.
    fn not_restored(&mut self, error: RestoreError) -> Vec<Effect> {
        // Nothing will bring that one back: it must not stand in the way of
        // the decisions before it. Any other reason may go away.
        let last = match error {
            RestoreError::Missing => self.session.undo_stack.pop(),
            _ => self.session.undo_stack.last().cloned(),
        };
        let Some(last) = last else {
            return vec![];
        };
        let reason = match error {
            RestoreError::Other(_) => String::new(),
            error => format!(": {error}"),
        };
        vec![self.say(
            format!(
                "Couldn't bring back \u{201c}{}\u{201d}{reason}.",
                last.file.name
            ),
            Tone::Problem,
        )]
    }

    fn step_back(&mut self) -> Vec<Effect> {
        if self.session.undo().is_none() {
            return vec![];
        }
        // Undoing from the summary puts you back in front of the file.
        self.screen = Screen::Viewing;
        vec![Effect::ShowCurrent]
    }

    // ---- odds and ends ----------------------------------------------------

    fn open_externally(&mut self) -> Vec<Effect> {
        if self.settings_open {
            return vec![];
        }
        match self.session.current() {
            Some(file) => vec![Effect::OpenFile(file.path.clone())],
            None => vec![],
        }
    }

    fn forget_in_flight(&mut self) {
        self.in_flight = None;
        self.restoring = None;
        self.flash = None;
    }

    fn is_in(&self, ticket: Ticket, phase: Phase) -> bool {
        self.in_flight
            .as_ref()
            .is_some_and(|in_flight| in_flight.ticket == ticket && in_flight.phase == phase)
            && ticket.session == self.session_id
    }

    fn say(&mut self, text: String, tone: Tone) -> Effect {
        let id = self.next_serial();
        self.banner = Some(Banner { id, text, tone });
        Effect::ExpireBanner(id)
    }

    fn next_serial(&mut self) -> u64 {
        self.serial += 1;
        self.serial
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::files::FileKind;
    use crate::platform::trash::Trash;
    use std::path::Path;
    use std::time::SystemTime;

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

    fn in_trash(path: &str) -> InTrash {
        InTrash {
            path: path.into(),
            id: Some((1, 2)),
        }
    }

    fn quiet() -> Settings {
        Settings {
            sound_effects: false,
            confirm_toss: false,
        }
    }

    fn open(state: &mut State, folder: &str, names: &[&str]) -> Vec<Effect> {
        let scan = pick(state, folder);
        state.update(Event::Scanned {
            scan,
            folder: PathBuf::from(folder),
            files: Ok(names.iter().map(|n| file(n)).collect()),
        })
    }

    /// Choose a folder, up to and including the scan starting.
    fn pick(state: &mut State, folder: &str) -> u64 {
        let effects = state.update(Event::ChooseFolder);
        let [Effect::PromptForFolder { scan }] = effects[..] else {
            panic!("expected a folder prompt, got {effects:?}");
        };
        state.update(Event::FolderPicked {
            scan,
            folder: Some(PathBuf::from(folder)),
        });
        scan
    }

    fn viewing(settings: Settings, names: &[&str]) -> State {
        let mut state = State::new(settings);
        open(&mut state, "/folder", names);
        state
    }

    fn flash_ticket(effects: &[Effect]) -> Ticket {
        effects
            .iter()
            .find_map(|effect| match effect {
                Effect::StartFlash(ticket) => Some(*ticket),
                _ => None,
            })
            .unwrap_or_else(|| panic!("expected a flash, got {effects:?}"))
    }

    fn keep(state: &mut State) -> Vec<Effect> {
        let ticket = flash_ticket(&state.update(Event::Decide(Decision::Keep)));
        state.update(Event::FlashDone(ticket))
    }

    /// Toss up to the point where the Trash has been asked.
    fn toss_started(state: &mut State) -> Ticket {
        let ticket = flash_ticket(&state.update(Event::Decide(Decision::Toss)));
        state.update(Event::FlashDone(ticket));
        ticket
    }

    fn toss(state: &mut State) -> Vec<Effect> {
        let ticket = toss_started(state);
        state.update(Event::Trashed {
            ticket,
            result: Ok(Some(in_trash("/trash/x"))),
        })
    }

    fn current(state: &State) -> &str {
        &state.session.current().expect("a current file").name
    }

    // ---- screens and folders ----------------------------------------------

    #[test]
    fn starts_on_welcome() {
        assert_eq!(State::default().screen, Screen::Welcome);
    }

    #[test]
    fn opening_a_folder_starts_a_session_and_closes_the_details() {
        let mut state = viewing(quiet(), &["a.txt"]);
        state.update(Event::ToggleDetails);

        let effects = open(&mut state, "/other", &["x.txt"]);

        assert_eq!(effects, vec![Effect::ShowCurrent]);
        assert_eq!(state.screen, Screen::Viewing);
        assert!(!state.show_details);
        assert_eq!(current(&state), "x.txt");
    }

    #[test]
    fn a_second_prompt_is_ignored_while_one_is_open() {
        let mut state = State::new(quiet());
        assert_eq!(state.update(Event::ChooseFolder).len(), 1);
        assert!(state.scanning());
        assert!(state.update(Event::ChooseFolder).is_empty());
    }

    #[test]
    fn cancelling_the_picker_changes_nothing() {
        let mut state = viewing(quiet(), &["a.txt", "b.txt"]);
        keep(&mut state);
        let effects = state.update(Event::ChooseFolder);
        let [Effect::PromptForFolder { scan }] = effects[..] else {
            panic!()
        };

        state.update(Event::FolderPicked { scan, folder: None });

        assert!(!state.scanning());
        assert_eq!(state.screen, Screen::Viewing);
        assert_eq!(current(&state), "b.txt");
        assert!(state.session.can_undo());
    }

    #[test]
    fn an_empty_folder_says_so_and_leaves_the_screen_alone() {
        let mut state = viewing(quiet(), &["a.txt"]);
        open(&mut state, "/some/Empty", &[]);

        let banner = state.banner.as_ref().unwrap();
        assert_eq!(banner.text, "Nothing to sort through in Empty.");
        assert_eq!(banner.tone, Tone::Neutral);
        assert_eq!(current(&state), "a.txt");
    }

    #[test]
    fn an_unreadable_folder_says_so() {
        let mut state = State::new(quiet());
        let scan = pick(&mut state, "/locked");
        state.update(Event::Scanned {
            scan,
            folder: "/locked".into(),
            files: Err("denied".into()),
        });

        let banner = state.banner.as_ref().unwrap();
        assert_eq!(banner.text, "Couldn't read that folder.");
        assert_eq!(banner.tone, Tone::Problem);
        assert!(!state.scanning());
    }

    #[test]
    fn a_scan_nobody_is_waiting_for_is_ignored() {
        let mut state = viewing(quiet(), &["a.txt"]);
        state.update(Event::Scanned {
            scan: 999,
            folder: "/x".into(),
            files: Ok(vec![file("x.txt")]),
        });
        assert_eq!(current(&state), "a.txt");
    }

    #[test]
    fn starting_over_goes_back_to_a_clean_welcome() {
        let mut state = viewing(quiet(), &["a.txt", "b.txt"]);
        keep(&mut state);
        state.update(Event::ToggleDetails);
        state.update(Event::SettingsNotSaved);

        state.update(Event::StartOver);

        assert_eq!(state.screen, Screen::Welcome);
        assert!(!state.session.can_undo());
        assert!(!state.show_details);
        assert!(state.banner.is_none());
    }

    #[test]
    fn choosing_another_folder_resets_before_it_asks() {
        let mut state = viewing(quiet(), &["a.txt"]);
        keep(&mut state);
        assert_eq!(state.screen, Screen::Complete);

        let effects = state.update(Event::ChooseAnother);

        assert_eq!(state.screen, Screen::Welcome);
        assert!(matches!(
            effects[..],
            [Effect::ShowCurrent, Effect::PromptForFolder { .. }]
        ));
    }

    // ---- decisions --------------------------------------------------------

    #[test]
    fn keeping_never_touches_the_file_and_never_asks() {
        let mut state = viewing(
            Settings {
                confirm_toss: true,
                ..quiet()
            },
            &["a.txt", "b.txt"],
        );
        let effects = state.update(Event::Decide(Decision::Keep));
        assert_eq!(state.flash, Some(Decision::Keep));
        let ticket = flash_ticket(&effects);

        assert_eq!(
            state.update(Event::FlashDone(ticket)),
            vec![Effect::ShowCurrent]
        );
        assert_eq!(state.flash, None);
        assert_eq!(state.session.kept.len(), 1);
        assert_eq!(current(&state), "b.txt");
    }

    #[test]
    fn the_sound_plays_with_the_flash_and_only_when_wanted() {
        let mut state = viewing(
            Settings {
                sound_effects: true,
                ..quiet()
            },
            &["a.txt"],
        );
        let effects = state.update(Event::Decide(Decision::Toss));
        assert_eq!(effects[0], Effect::PlaySound(Decision::Toss));

        let mut silent = viewing(quiet(), &["a.txt"]);
        assert!(matches!(
            silent.update(Event::Decide(Decision::Toss))[..],
            [Effect::StartFlash(_)]
        ));
    }

    #[test]
    fn a_toss_counts_only_once_the_file_has_moved() {
        let mut state = viewing(quiet(), &["a.txt", "b.txt"]);
        let ticket = toss_started(&mut state);
        assert!(state.busy());
        assert_eq!(state.flash, Some(Decision::Toss));
        assert!(state.session.tossed.is_empty());

        state.update(Event::Trashed {
            ticket,
            result: Ok(Some(in_trash("/trash/x"))),
        });

        assert!(!state.busy());
        assert_eq!(state.session.tossed.len(), 1);
        assert_eq!(current(&state), "b.txt");
    }

    #[test]
    fn a_failed_toss_keeps_the_file_in_front_and_can_be_tried_again() {
        let mut state = viewing(quiet(), &["a.txt", "b.txt"]);
        let ticket = toss_started(&mut state);
        state.update(Event::Trashed {
            ticket,
            result: Err(TrashError::NotPermitted),
        });

        assert_eq!(
            state.banner.as_ref().unwrap().text,
            "Couldn't move \u{201c}a.txt\u{201d} to the Trash."
        );
        assert!(!state.busy());
        assert_eq!(state.flash, None);
        assert_eq!(current(&state), "a.txt");
        assert!(!state.session.can_undo());

        toss(&mut state);
        assert_eq!(current(&state), "b.txt");
    }

    #[test]
    fn the_last_decision_completes_the_session() {
        let mut state = viewing(quiet(), &["a.txt"]);
        toss(&mut state);
        assert_eq!(state.screen, Screen::Complete);
    }

    #[test]
    fn decisions_need_a_file_on_screen_and_nothing_in_the_way() {
        let mut welcome = State::new(quiet());
        assert!(welcome.update(Event::Decide(Decision::Keep)).is_empty());

        let mut state = viewing(quiet(), &["a.txt", "b.txt"]);
        state.update(Event::ToggleSettings);
        assert!(state.update(Event::Decide(Decision::Toss)).is_empty());
        state.update(Event::Dismiss);

        state.update(Event::Decide(Decision::Keep));
        assert!(state.update(Event::Decide(Decision::Toss)).is_empty());
    }

    // ---- confirmation -----------------------------------------------------

    fn confirming(names: &[&str]) -> (State, Ticket) {
        let mut state = viewing(
            Settings {
                confirm_toss: true,
                ..quiet()
            },
            names,
        );
        let effects = state.update(Event::Decide(Decision::Toss));
        let [Effect::AskToConfirm { ticket, file_name }] = &effects[..] else {
            panic!("expected an alert, got {effects:?}");
        };
        assert_eq!(file_name, names[0]);
        let ticket = *ticket;
        (state, ticket)
    }

    #[test]
    fn declining_changes_nothing() {
        let (mut state, ticket) = confirming(&["a.txt", "b.txt"]);
        state.update(Event::ConfirmAnswered {
            ticket,
            accepted: false,
        });

        assert!(!state.busy());
        assert_eq!(state.flash, None);
        assert_eq!(current(&state), "a.txt");
    }

    /// D06/T9: the alert names a file; a second command while it is up used to
    /// move the queue on, and the answer then trashed another file.
    #[test]
    fn the_alert_acts_on_the_file_it_named() {
        let (mut state, ticket) = confirming(&["a.txt", "b.txt"]);

        assert!(state.update(Event::Decide(Decision::Keep)).is_empty());
        assert!(state.update(Event::Undo).is_empty());
        assert!(state.update(Event::ChooseFolder).is_empty());
        assert!(state.update(Event::StartOver).is_empty());

        state.update(Event::ConfirmAnswered {
            ticket,
            accepted: true,
        });
        let effects = state.update(Event::FlashDone(ticket));
        assert_eq!(
            effects,
            vec![Effect::MoveToTrash {
                ticket,
                path: "/folder/a.txt".into()
            }]
        );
    }

    #[test]
    fn an_alert_answered_twice_counts_once() {
        let (mut state, ticket) = confirming(&["a.txt", "b.txt"]);
        let answer = Event::ConfirmAnswered {
            ticket,
            accepted: true,
        };
        assert!(!state.update(answer.clone()).is_empty());
        assert!(state.update(answer).is_empty());
    }

    // ---- races ------------------------------------------------------------

    /// T6/D14/L02: a folder opened, or the welcome screen asked for, while a
    /// file is on its way to the Trash.
    #[test]
    fn nothing_replaces_the_session_while_a_file_is_moving() {
        let mut state = viewing(quiet(), &["a.txt", "b.txt", "c.txt"]);
        let ticket = toss_started(&mut state);

        assert!(state.update(Event::ChooseFolder).is_empty());
        assert!(state.update(Event::StartOver).is_empty());
        assert!(state.update(Event::Undo).is_empty());

        state.update(Event::Trashed {
            ticket,
            result: Ok(Some(in_trash("/trash/x"))),
        });
        assert_eq!(current(&state), "b.txt");
        assert_eq!(state.session.tossed.len(), 1);
    }

    #[test]
    fn a_result_from_another_decision_is_ignored() {
        let mut state = viewing(quiet(), &["a.txt", "b.txt", "c.txt"]);
        let first = toss_started(&mut state);
        let result = Event::Trashed {
            ticket: first,
            result: Ok(Some(in_trash("/trash/x"))),
        };
        state.update(result.clone());
        let second = toss_started(&mut state);
        assert_ne!(first, second);

        assert!(state.update(result).is_empty());
        assert!(state.update(Event::FlashDone(first)).is_empty());
        assert_eq!(current(&state), "b.txt");
        assert!(state.busy());
    }

    /// The belt to the braces above: even if a session were replaced mid-move,
    /// the late result must not land on the new one.
    #[test]
    fn a_late_result_never_lands_on_another_session() {
        let mut state = viewing(quiet(), &["a.txt"]);
        let ticket = toss_started(&mut state);
        state.session.start(
            vec![file("x.txt"), file("y.txt")],
            PathBuf::from("/elsewhere"),
        );
        state.session_id = state.next_serial();

        state.update(Event::Trashed {
            ticket,
            result: Ok(Some(in_trash("/trash/x"))),
        });

        assert!(state.session.tossed.is_empty());
        assert_eq!(current(&state), "x.txt");
    }

    /// L01: deciding on the old folder while a new one is being read.
    #[test]
    fn no_decision_lands_while_a_folder_is_being_opened() {
        let mut state = viewing(quiet(), &["a.txt", "b.txt"]);
        pick(&mut state, "/other");
        assert!(state.update(Event::Decide(Decision::Toss)).is_empty());
    }

    // ---- undo -------------------------------------------------------------

    #[test]
    fn undo_steps_back_and_reopens_a_finished_session() {
        let mut state = viewing(quiet(), &["a.txt", "b.txt"]);
        keep(&mut state);
        keep(&mut state);
        assert_eq!(state.screen, Screen::Complete);

        assert_eq!(state.update(Event::Undo), vec![Effect::ShowCurrent]);
        assert_eq!(state.screen, Screen::Viewing);
        assert_eq!(current(&state), "b.txt");

        state.update(Event::Undo);
        assert_eq!(current(&state), "a.txt");
        assert!(state.update(Event::Undo).is_empty());
    }

    /// Undo, up to the file being asked for.
    fn undo_started(state: &mut State) -> Ticket {
        let effects = state.update(Event::Undo);
        let [Effect::Restore { ticket, .. }] = effects[..] else {
            panic!("expected a file to be brought back, got {effects:?}");
        };
        ticket
    }

    #[test]
    fn undoing_a_toss_waits_for_the_file_to_be_back() {
        let mut state = viewing(quiet(), &["a.txt", "b.txt"]);
        toss(&mut state);

        let effects = state.update(Event::Undo);
        let [Effect::Restore { ticket, from, to }] = &effects[..] else {
            panic!("{effects:?}");
        };
        assert_eq!(*from, in_trash("/trash/x"));
        assert_eq!(*to, PathBuf::from("/folder/a.txt"));
        let ticket = *ticket;

        // Until it is, nothing else happens.
        assert!(state.busy());
        assert_eq!(current(&state), "b.txt");
        assert!(state.update(Event::Undo).is_empty());
        assert!(state.update(Event::Decide(Decision::Toss)).is_empty());
        assert!(state.update(Event::StartOver).is_empty());
        assert!(state.update(Event::ChooseFolder).is_empty());

        let result = Ok(());
        assert_eq!(
            state.update(Event::Restored { ticket, result }),
            vec![Effect::ShowCurrent]
        );
        assert!(!state.busy());
        assert_eq!(current(&state), "a.txt");
        assert!(state.session.tossed.is_empty());
        assert!(!state.session.can_undo());
    }

    #[test]
    fn undoing_the_last_toss_reopens_the_session_once_the_file_is_back() {
        let mut state = viewing(quiet(), &["a.txt"]);
        toss(&mut state);
        let ticket = undo_started(&mut state);
        assert_eq!(state.screen, Screen::Complete);

        let result = Ok(());
        state.update(Event::Restored { ticket, result });
        assert_eq!(state.screen, Screen::Viewing);
        assert_eq!(current(&state), "a.txt");
    }

    #[test]
    fn a_file_that_cannot_come_back_stays_tossed_and_can_be_tried_again() {
        let mut state = viewing(quiet(), &["a.txt", "b.txt"]);
        toss(&mut state);
        let ticket = undo_started(&mut state);
        let result = Err(RestoreError::Occupied);
        state.update(Event::Restored { ticket, result });

        assert_eq!(
            state.banner.as_ref().unwrap().text,
            "Couldn't bring back \u{201c}a.txt\u{201d}: another file has its name now."
        );
        assert!(!state.busy());
        assert_eq!(current(&state), "b.txt");
        assert_eq!(state.session.tossed.len(), 1);
        undo_started(&mut state);
    }

    #[test]
    fn a_file_gone_from_the_trash_does_not_block_the_undos_before_it() {
        let mut state = viewing(quiet(), &["a.txt", "b.txt", "c.txt"]);
        keep(&mut state);
        toss(&mut state);
        let ticket = undo_started(&mut state);
        let result = Err(RestoreError::Missing);
        state.update(Event::Restored { ticket, result });

        assert_eq!(
            state.banner.as_ref().unwrap().text,
            "Couldn't bring back \u{201c}b.txt\u{201d}: it is no longer in the Trash."
        );
        assert_eq!(state.session.tossed.len(), 1);

        state.update(Event::Undo);
        assert_eq!(current(&state), "a.txt");
        assert!(state.session.kept.is_empty());
    }

    #[test]
    fn a_stale_answer_about_a_file_coming_back_is_ignored() {
        let mut state = viewing(quiet(), &["a.txt", "b.txt"]);
        toss(&mut state);
        let ticket = undo_started(&mut state);
        let answer = Event::Restored {
            ticket,
            result: Ok(()),
        };
        state.update(answer.clone());
        toss(&mut state);

        assert!(state.update(answer).is_empty());
        assert_eq!(state.session.tossed.len(), 1);
    }

    #[test]
    fn undo_waits_behind_the_settings() {
        let mut state = viewing(quiet(), &["a.txt", "b.txt"]);
        keep(&mut state);
        state.update(Event::ToggleSettings);

        assert!(state.update(Event::Undo).is_empty());
        assert_eq!(current(&state), "b.txt");
    }

    #[test]
    fn a_new_folder_forgets_the_undo_stack() {
        let mut state = viewing(quiet(), &["a.txt", "b.txt"]);
        keep(&mut state);
        open(&mut state, "/other", &["x.txt"]);
        assert!(state.update(Event::Undo).is_empty());
    }

    // ---- settings, opening, messages --------------------------------------

    #[test]
    fn nothing_behind_the_settings_answers() {
        let mut state = viewing(quiet(), &["a.txt"]);
        state.update(Event::ToggleSettings);

        assert!(state.update(Event::OpenExternally).is_empty());
        assert!(state.update(Event::ChooseFolder).is_empty());
        assert!(state.update(Event::StartOver).is_empty());
        assert_eq!(state.screen, Screen::Viewing);
    }

    #[test]
    fn opening_hands_over_the_current_file() {
        let mut state = viewing(quiet(), &["a.txt"]);
        assert_eq!(
            state.update(Event::OpenExternally),
            vec![Effect::OpenFile("/folder/a.txt".into())]
        );
        assert!(State::default().update(Event::OpenExternally).is_empty());
    }

    #[test]
    fn settings_apply_and_save_at_once() {
        let mut state = State::default();
        let effects = state.update(Event::SetConfirmToss(false));
        assert!(!state.settings.confirm_toss);
        assert_eq!(effects, vec![Effect::SaveSettings(state.settings)]);
    }

    #[test]
    fn dismiss_only_closes_the_settings() {
        let mut state = viewing(quiet(), &["a.txt"]);
        state.update(Event::ToggleDetails);
        state.update(Event::ToggleSettings);
        state.update(Event::Dismiss);

        assert!(!state.settings_open);
        assert!(state.show_details);
        assert_eq!(state.screen, Screen::Viewing);
    }

    #[test]
    fn details_stay_open_from_one_file_to_the_next() {
        let mut state = viewing(quiet(), &["a.txt", "b.txt"]);
        state.update(Event::ToggleDetails);
        keep(&mut state);
        assert!(state.show_details);
    }

    /// M02/T10: the first message's timer used to take the second one away.
    #[test]
    fn a_timer_only_takes_away_its_own_message() {
        let mut state = State::default();
        let first = state.update(Event::SettingsNotSaved);
        let [Effect::ExpireBanner(first)] = first[..] else {
            panic!()
        };
        state.update(Event::SettingsNotSaved);

        state.update(Event::BannerExpired(first));
        let second = state.banner.as_ref().expect("still showing").id;

        state.update(Event::BannerExpired(second));
        assert!(state.banner.is_none());
    }

    #[test]
    fn a_toss_remembers_where_the_file_went() {
        let mut state = viewing(quiet(), &["a.txt"]);
        let ticket = toss_started(&mut state);
        state.update(Event::Trashed {
            ticket,
            result: Ok(Some(in_trash("/trash/a.txt"))),
        });
        assert_eq!(
            state.session.undo_stack[0].trashed_to,
            Some(in_trash("/trash/a.txt"))
        );
    }

    // ---- the whole machine, against a fake Trash --------------------------

    /// Carries out every effect at once, the way the app does over time.
    fn run(state: &mut State, event: Event, trash: &FakeTrash) {
        let mut queue = state.update(event);
        while let Some(effect) = queue.pop() {
            let next = match effect {
                Effect::AskToConfirm { ticket, .. } => Event::ConfirmAnswered {
                    ticket,
                    accepted: true,
                },
                Effect::StartFlash(ticket) => Event::FlashDone(ticket),
                Effect::MoveToTrash { ticket, path } => Event::Trashed {
                    ticket,
                    result: trash.discard(&path),
                },
                Effect::Restore { ticket, from, to } => Event::Restored {
                    ticket,
                    result: trash.restore(&from, &to),
                },
                _ => continue,
            };
            queue.extend(state.update(next));
        }
    }

    struct FakeTrash {
        refuses: &'static str,
        took: std::sync::Mutex<Vec<String>>,
    }

    impl Trash for FakeTrash {
        fn restore(&self, from: &InTrash, to: &Path) -> Result<(), RestoreError> {
            assert_eq!(from.path.file_name(), to.file_name());
            let name = to.file_name().unwrap().to_string_lossy().into_owned();
            let mut took = self.took.lock().unwrap();
            let at = took.iter().position(|had| *had == name);
            took.remove(at.ok_or(RestoreError::Missing)?);
            Ok(())
        }

        fn discard(&self, path: &Path) -> Result<Option<InTrash>, TrashError> {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name == self.refuses {
                return Err(TrashError::NotPermitted);
            }
            self.took.lock().unwrap().push(name.clone());
            Ok(Some(InTrash {
                path: Path::new("/trash").join(name),
                id: None,
            }))
        }
    }

    #[test]
    fn a_whole_folder_goes_where_it_was_told() {
        let trash = FakeTrash {
            refuses: "c.txt",
            took: Default::default(),
        };
        let mut state = viewing(Settings::default(), &["a.txt", "b.txt", "c.txt", "d.txt"]);

        for decision in [Decision::Toss, Decision::Keep, Decision::Toss] {
            run(&mut state, Event::Decide(decision), &trash);
        }
        // The Trash refused this one, so it is still in front.
        assert_eq!(current(&state), "c.txt");

        run(&mut state, Event::Decide(Decision::Keep), &trash);
        run(&mut state, Event::Decide(Decision::Toss), &trash);

        assert_eq!(state.screen, Screen::Complete);
        assert_eq!(*trash.took.lock().unwrap(), vec!["a.txt", "d.txt"]);
        assert_eq!(state.session.tossed.len(), 2);
        assert_eq!(state.session.kept.len(), 2);

        // And back, to the first file.
        for _ in 0..4 {
            run(&mut state, Event::Undo, &trash);
        }
        assert_eq!(current(&state), "a.txt");
        assert!(trash.took.lock().unwrap().is_empty());
        assert!(state.session.tossed.is_empty());
    }
}
