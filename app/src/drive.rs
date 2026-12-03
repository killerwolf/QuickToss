//! Debug builds only: drive the real window from a script, with no mouse,
//! keyboard or system permission involved.
//!
//!     QUICKTOSS_DRIVE="open:/tmp/files;wait:500;key:right;log;quit" cargo run
//!
//! Keys and clicks go through GPUI's own event dispatch, so focus, key contexts
//! and hit testing behave as they do for a person. What can't be reached this
//! way is what the system draws: the folder picker, the alert, the menu bar.
//!
//!     open:<folder>   as if the folder had been picked
//!     key:<stroke>    press and release, e.g. key:cmd-z
//!     click:<x>,<y>   press and release the left button
//!     down:/up:<x>,<y>  just one half of that
//!     scroll:<x>,<y>,<dy>
//!     resize:<w>,<h>
//!     theme:dark|light
//!     banner | update   show a message, or the new-version notice
//!     reopen          close the window and open it again, as the Dock would
//!     shot:<file>     a picture of this window only
//!     log             print the state
//!     wait:<ms>       quit

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;

use crate::app::QuickToss;
use crate::core::state::{Effect, Event};
use crate::platform::update::UpdateStatus;
use crate::previews::Content;

pub fn start(view: Entity<QuickToss>, cx: &mut App) {
    let Ok(script) = std::env::var("QUICKTOSS_DRIVE") else {
        return;
    };
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(700))
            .await;
        for step in script.split(';').filter(|step| !step.is_empty()) {
            let (verb, argument) = step.split_once(':').unwrap_or((step, ""));
            if verb == "wait" {
                let pause = Duration::from_millis(argument.parse().unwrap_or(0));
                cx.background_executor().timer(pause).await;
                continue;
            }
            if verb == "quit" {
                cx.update(|cx| cx.quit());
                return;
            }
            if verb == "reopen" {
                cx.update(|cx| {
                    if let Some(window) = cx.windows().first().copied() {
                        let _ = window.update(cx, |_, window, _| window.remove_window());
                    }
                });
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
                cx.update(|cx| crate::show_window(&view, cx));
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
                continue;
            }
            cx.update(|cx| {
                let Some(window) = cx.windows().first().copied() else {
                    println!("DRIVE no window for {step}");
                    return;
                };
                let _ = window.update(cx, |_, window, cx| {
                    perform(verb, argument, &view, window, cx)
                });
            });
            cx.background_executor()
                .timer(Duration::from_millis(40))
                .await;
        }
    })
    .detach();
}

fn numbers(argument: &str) -> Vec<f32> {
    argument
        .split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect()
}

fn perform(
    verb: &str,
    argument: &str,
    view: &Entity<QuickToss>,
    window: &mut Window,
    cx: &mut App,
) {
    // A window behind others isn't drawn by the system; events need it to be.
    window.draw(cx).clear(cx);
    match verb {
        "open" => view.update(cx, |this, cx| {
            let effects = this.state.update(Event::ChooseFolder);
            if let [Effect::PromptForFolder { scan }] = effects[..] {
                let folder = Some(PathBuf::from(argument));
                this.handle(Event::FolderPicked { scan, folder }, Some(window), cx);
            }
        }),
        "key" => {
            let keystroke = Keystroke::parse(argument).expect("a keystroke");
            let down = KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            };
            window.dispatch_event(PlatformInput::KeyDown(down), cx);
            window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
        }
        "click" | "down" | "up" => {
            let at = numbers(argument);
            let position = point(px(at[0]), px(at[1]));
            let moved = MouseMoveEvent {
                position,
                pressed_button: None,
                modifiers: Modifiers::default(),
            };
            window.dispatch_event(PlatformInput::MouseMove(moved), cx);
            if verb != "up" {
                let down = MouseDownEvent {
                    button: MouseButton::Left,
                    position,
                    click_count: 1,
                    ..Default::default()
                };
                window.dispatch_event(PlatformInput::MouseDown(down), cx);
            }
            if verb != "down" {
                let up = MouseUpEvent {
                    button: MouseButton::Left,
                    position,
                    click_count: 1,
                    ..Default::default()
                };
                window.dispatch_event(PlatformInput::MouseUp(up), cx);
            }
        }
        "scroll" => {
            let at = numbers(argument);
            let event = ScrollWheelEvent {
                position: point(px(at[0]), px(at[1])),
                delta: ScrollDelta::Pixels(point(px(0.), px(at[2]))),
                ..Default::default()
            };
            window.dispatch_event(PlatformInput::ScrollWheel(event), cx);
        }
        "resize" => {
            let to = numbers(argument);
            window.resize(size(px(to[0]), px(to[1])));
        }
        "theme" => {
            let mode = if argument == "dark" {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            };
            Theme::change(mode, Some(window), cx);
            crate::ui::theme::apply(cx);
        }
        "banner" => view.update(cx, |this, cx| {
            this.handle(Event::SettingsNotSaved, Some(window), cx)
        }),
        "update" => view.update(cx, |this, cx| {
            this.update = Some(UpdateStatus::Available {
                version: "9.9.9".into(),
            });
            cx.notify();
        }),
        "shot" => shoot(argument),
        "log" => {
            let this = view.read(cx);
            println!(
                "DRIVE {:?} index={} file={:?} kept={} tossed={} busy={} settings={} details={} \
                 main_focus={} in_view={} sound={} confirm={} banner={:?}",
                this.state.screen,
                this.state.session.current_index,
                this.current_file().map(|file| file.name.as_str()),
                this.state.session.kept.len(),
                this.state.session.tossed.len(),
                this.state.busy(),
                this.state.settings_open,
                this.state.show_details,
                this.focus_handle.is_focused(window),
                this.focus_handle.contains_focused(window, cx),
                this.state.settings.sound_effects,
                this.state.settings.confirm_toss,
                this.state.banner.as_ref().map(|banner| &banner.text),
            );
            let path = this.current_file().map(|file| file.path.clone());
            if let Some(Content::Text(page)) = path.and_then(|path| this.previews.get(&path)) {
                println!(
                    "DRIVE text in {:?}, from piece {:?} of {}",
                    page.list.viewport_bounds(),
                    page.list.logical_scroll_top().item_ix,
                    page.pieces.len(),
                );
            }
        }
        _ => println!("DRIVE unknown step {verb}"),
    }
}

#[cfg(target_os = "macos")]
fn shoot(file: &str) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;

    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let number = NSApplication::sharedApplication(main)
        .windows()
        .iter()
        .filter(|window| window.isVisible())
        .map(|window| window.windowNumber())
        .next();
    if let Some(number) = number {
        let done = std::process::Command::new("/usr/sbin/screencapture")
            .args(["-x", "-o", &format!("-l{number}"), file])
            .status();
        println!("DRIVE shot {file} {done:?}");
    }
}

#[cfg(not(target_os = "macos"))]
fn shoot(_file: &str) {}
