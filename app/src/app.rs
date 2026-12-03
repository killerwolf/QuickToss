//! The application: what's on screen, what the keys do, and how a decision
//! turns into a file moving.
//!
//! A thin adapter: `core::state` decides, this carries out the effects it asks
//! for and feeds the answers back in as events.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;

use crate::core::files::{self, FileItem};
use crate::core::session::Decision;
use crate::core::settings;
use crate::core::state::{Effect, Event, State};
use crate::platform::sound::Sounds;
use crate::platform::system;
use crate::platform::trash::{SystemTrash, Trash};
use crate::platform::update::{self, UpdateStatus};
use crate::previews::Previews;
use crate::ui::theme::follow_system;

actions!(
    quicktoss,
    [
        Toss,
        Keep,
        Undo,
        ToggleDetails,
        ToggleSettings,
        OpenExternally,
        ChooseFolder,
        StartOver,
        Dismiss,
        /// Space: keeps the file, unless it is pressing the button that has
        /// the keyboard focus.
        Space,
        CloseWindow,
        Minimize,
        Zoom,
    ]
);

pub const KEY_CONTEXT: &str = "QuickToss";

/// How long the confirmation flash sits on screen before the file actually
/// moves. Carried over from the Electron build: it's the beat that makes a
/// fast run of decisions feel like it registered each one.
const FLASH: Duration = Duration::from_millis(200);

/// How long a message stays along the bottom of the window.
const BANNER: Duration = Duration::from_secs(4);

pub struct QuickToss {
    pub state: State,
    pub settings_path: Option<PathBuf>,
    pub sounds: Sounds,
    pub trash: Arc<dyn Trash>,
    pub focus_handle: FocusHandle,
    /// Holds the keyboard while the settings are open.
    pub settings_focus: FocusHandle,
    /// What ties the view to the window showing it. Replaced with the window.
    window_subscriptions: Vec<Subscription>,

    /// The mouse went down on the bar, and may be about to drag the window.
    pub bar_pressed: bool,

    pub previews: Previews,

    pub update: Option<UpdateStatus>,
}

impl QuickToss {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let settings_path = settings::default_path();
        let settings = settings_path
            .as_deref()
            .map(settings::load)
            .unwrap_or_default();

        let this = Self {
            state: State::new(settings),
            settings_path,
            sounds: Sounds::load(),
            trash: Arc::new(SystemTrash),
            focus_handle: cx.focus_handle(),
            settings_focus: cx.focus_handle(),
            window_subscriptions: vec![],
            bar_pressed: false,
            previews: Previews::default(),
            update: None,
        };

        this.check_for_updates(cx);
        this
    }

    /// Follow the window the view has just been put in.
    pub fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.window_subscriptions = vec![
            // Follow the system's light/dark setting, now and whenever it
            // changes: the app is a neutral frame around someone else's files,
            // and should sit where the rest of the desktop sits.
            cx.observe_window_appearance(window, |_, window, cx| follow_system(window, cx)),
            cx.observe_window_activation(window, |_, window, cx| {
                if window.is_window_active() {
                    cx.set_reduce_motion(system::reduce_motion());
                }
            }),
            // A button that had the keyboard and then went away, or was
            // disabled, takes the focus with it. Without this the keys would
            // stop answering until the next click.
            cx.on_focus_lost(window, |this, window, cx| this.take_focus(window, cx)),
        ];
        follow_system(window, cx);
        cx.set_reduce_motion(system::reduce_motion());
        self.take_focus(window, cx);
    }

    /// Put the keyboard where it belongs: on the settings while they are open,
    /// on the files otherwise.
    pub fn take_focus(&self, window: &mut Window, cx: &mut App) {
        let handle = if self.state.settings_open {
            &self.settings_focus
        } else {
            &self.focus_handle
        };
        window.focus(handle, cx);
    }

    /// When the mouse is let go, the keyboard goes back to the files: the next
    /// Space keeps the file in front, it doesn't press the button that was
    /// clicked, or that the pointer slid off.
    pub fn on_mouse_up(&mut self, _: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.bar_pressed = false;
        if !self.state.settings_open {
            self.take_focus(window, cx);
        }
    }

    // ---- events in, effects out -------------------------------------------

    /// Feed an event to the state machine and carry out what it asks for.
    ///
    /// The window is there for the one effect that needs it, the alert. Events
    /// that come back from background work have none, and never lead to one.
    pub fn handle(&mut self, event: Event, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let mut window = window;
        let before = (self.state.settings_open, self.state.screen);

        for effect in self.state.update(event) {
            self.perform(effect, window.as_deref_mut(), cx);
        }

        if let Some(window) = window {
            if (self.state.settings_open, self.state.screen) != before {
                self.take_focus(window, cx);
            }
        }
        cx.notify();
    }

    fn perform(&mut self, effect: Effect, window: Option<&mut Window>, cx: &mut Context<Self>) {
        match effect {
            Effect::PromptForFolder { scan } => self.prompt_for_folder(scan, cx),
            Effect::Scan { scan, folder } => {
                cx.spawn(async move |this, cx| {
                    let files = cx
                        .background_spawn({
                            let folder = folder.clone();
                            async move {
                                files::scan_folder(&folder).map_err(|error| {
                                    eprintln!("Could not scan folder: {error}");
                                    error.to_string()
                                })
                            }
                        })
                        .await;
                    this.update(cx, |this, cx| {
                        this.handle(
                            Event::Scanned {
                                scan,
                                folder,
                                files,
                            },
                            None,
                            cx,
                        )
                    })
                })
                .detach();
            }
            Effect::ShowCurrent => self.hold_previews(cx),
            Effect::AskToConfirm { ticket, file_name } => {
                // A native alert rather than an in-app modal: this is the one
                // irreversible-feeling action in the app, and the system dialog
                // is what people already read carefully.
                let answer = window.map(|window| {
                    window.prompt(
                        PromptLevel::Warning,
                        &format!("Move \u{201c}{file_name}\u{201d} to the Trash?"),
                        Some("You can get it back from the Trash until you empty it."),
                        &["Move to Trash", "Cancel"],
                        cx,
                    )
                });
                cx.spawn(async move |this, cx| {
                    let accepted = match answer {
                        Some(answer) => answer.await == Ok(0),
                        None => false,
                    };
                    this.update(cx, |this, cx| {
                        this.handle(Event::ConfirmAnswered { ticket, accepted }, None, cx)
                    })
                })
                .detach();
            }
            Effect::PlaySound(decision) => self.sounds.play(decision),
            Effect::StartFlash(ticket) => {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(FLASH).await;
                    this.update(cx, |this, cx| {
                        this.handle(Event::FlashDone(ticket), None, cx)
                    })
                })
                .detach();
            }
            Effect::MoveToTrash { ticket, path } => {
                let trash = self.trash.clone();
                cx.spawn(async move |this, cx| {
                    let result = cx
                        .background_spawn(async move {
                            trash.discard(&path).inspect_err(|error| {
                                eprintln!(
                                    "Could not move {} to the Trash: {error}",
                                    path.display()
                                );
                            })
                        })
                        .await;
                    this.update(cx, |this, cx| {
                        this.handle(Event::Trashed { ticket, result }, None, cx)
                    })
                })
                .detach();
            }
            Effect::Restore { ticket, from, to } => {
                let trash = self.trash.clone();
                cx.spawn(async move |this, cx| {
                    let result = cx
                        .background_spawn(async move {
                            trash.restore(&from, &to).inspect_err(|error| {
                                eprintln!("Could not bring back {}: {error}", to.display());
                            })
                        })
                        .await;
                    this.update(cx, |this, cx| {
                        this.handle(Event::Restored { ticket, result }, None, cx)
                    })
                })
                .detach();
            }
            Effect::OpenFile(path) => cx.open_with_system(&path),
            Effect::SaveSettings(settings) => {
                if let Some(path) = &self.settings_path {
                    if let Err(error) = settings::save(path, &settings) {
                        eprintln!("Could not save settings: {error}");
                        self.handle(Event::SettingsNotSaved, None, cx);
                    }
                }
            }
            Effect::ExpireBanner(id) => {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(BANNER).await;
                    this.update(cx, |this, cx| {
                        this.handle(Event::BannerExpired(id), None, cx)
                    })
                })
                .detach();
            }
        }
    }

    fn prompt_for_folder(&mut self, scan: u64, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose".into()),
        });

        cx.spawn(async move |this, cx| {
            let folder = paths
                .await
                .ok()
                .and_then(|r| r.ok())
                .flatten()
                .and_then(|paths| paths.into_iter().next());
            this.update(cx, |this, cx| {
                this.handle(Event::FolderPicked { scan, folder }, None, cx)
            })
        })
        .detach();
    }

    // ---- actions ----------------------------------------------------------

    pub fn choose_folder(&mut self, _: &ChooseFolder, w: &mut Window, cx: &mut Context<Self>) {
        self.handle(Event::ChooseFolder, Some(w), cx);
    }

    pub fn start_over(&mut self, _: &StartOver, w: &mut Window, cx: &mut Context<Self>) {
        self.handle(Event::StartOver, Some(w), cx);
    }

    pub fn on_toss(&mut self, _: &Toss, w: &mut Window, cx: &mut Context<Self>) {
        self.handle(Event::Decide(Decision::Toss), Some(w), cx);
    }

    pub fn on_keep(&mut self, _: &Keep, w: &mut Window, cx: &mut Context<Self>) {
        self.handle(Event::Decide(Decision::Keep), Some(w), cx);
    }

    pub fn on_undo(&mut self, _: &Undo, w: &mut Window, cx: &mut Context<Self>) {
        self.handle(Event::Undo, Some(w), cx);
    }

    pub fn toggle_details(&mut self, _: &ToggleDetails, w: &mut Window, cx: &mut Context<Self>) {
        self.handle(Event::ToggleDetails, Some(w), cx);
    }

    pub fn toggle_settings(&mut self, _: &ToggleSettings, w: &mut Window, cx: &mut Context<Self>) {
        self.handle(Event::ToggleSettings, Some(w), cx);
    }

    pub fn dismiss(&mut self, _: &Dismiss, w: &mut Window, cx: &mut Context<Self>) {
        self.handle(Event::Dismiss, Some(w), cx);
    }

    /// Space on a button reached with Tab presses that button; anywhere else it
    /// keeps the file.
    pub fn on_space(&mut self, _: &Space, window: &mut Window, cx: &mut Context<Self>) {
        if self.focus_handle.is_focused(window) {
            self.handle(Event::Decide(Decision::Keep), Some(window), cx);
        } else {
            cx.propagate();
        }
    }

    pub fn close_window(&mut self, _: &CloseWindow, window: &mut Window, _: &mut Context<Self>) {
        window.remove_window();
    }

    pub fn minimize(&mut self, _: &Minimize, window: &mut Window, _: &mut Context<Self>) {
        window.minimize_window();
    }

    pub fn zoom(&mut self, _: &Zoom, window: &mut Window, _: &mut Context<Self>) {
        window.zoom_window();
    }

    /// Open the current file in whatever app owns it: whatever QuickToss can't
    /// draw, the file's real application can.
    pub fn open_externally(&mut self, _: &OpenExternally, w: &mut Window, cx: &mut Context<Self>) {
        self.handle(Event::OpenExternally, Some(w), cx);
    }

    /// Keep previews for the file in front and its neighbours, and no others.
    fn hold_previews(&mut self, cx: &mut Context<Self>) {
        let nearby = self.state.session.nearby();
        self.previews
            .hold(nearby, |this: &mut Self| &mut this.previews, cx);
    }

    // ---- odds and ends ----------------------------------------------------

    fn check_for_updates(&self, cx: &mut Context<Self>) {
        let current = env!("CARGO_PKG_VERSION").to_string();

        cx.spawn(async move |this, cx| {
            let status = cx
                .background_spawn(async move { update::check(&current) })
                .await;

            let Ok(UpdateStatus::Available { version }) = status else {
                return anyhow::Ok(());
            };

            this.update(cx, |this, cx| {
                this.update = Some(UpdateStatus::Available { version });
                cx.notify();
            })?;
            anyhow::Ok(())
        })
        .detach();
    }

    pub fn open_release_page(&self, cx: &mut App) {
        let status = self.update.clone().unwrap_or(UpdateStatus::UpToDate);
        cx.open_url(&status.release_url());
    }

    pub fn current_file(&self) -> Option<&FileItem> {
        self.state.session.current()
    }
}
