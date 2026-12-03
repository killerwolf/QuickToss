//! The few controls the screens share.

use gpui_kit::base::{h_flex, Button};
use gpui_kit::component::{ActiveTheme, Icon, IconName};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::theme::{color, palette, Palette};
use crate::app::QuickToss;
use crate::core::session::Decision;

/// The height of the bar along the top, which is also the title bar.
pub const BAR: Pixels = px(52.);

/// A ring around whatever has the keyboard, with a gap so it also shows around
/// a button of its own color.
fn focus_ring(p: Palette, behind: u32) -> Vec<BoxShadow> {
    [(p.accent, 4.), (behind, 2.)]
        .map(|(hex, spread)| BoxShadow {
            color: color(hex),
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(spread),
            inset: false,
        })
        .into()
}

fn button(id: &'static str, label: &str, p: Palette, behind: u32) -> Button {
    Button::new(id)
        .accessibility_label(label.to_string())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .line_height(relative(1.2))
        .focus_visible(move |style| style.shadow(focus_ring(p, behind)))
}

/// An outlined button. `on` is what it sits on.
fn outlined(id: &'static str, label: &str, on: u32, p: Palette) -> Button {
    button(id, label, p, on)
        .h(px(32.))
        .gap(px(7.))
        .rounded(px(7.))
        .border_1()
        .border_color(color(p.edge))
        .bg(color(p.pane))
        .text_size(px(14.))
        .text_color(color(p.text))
}

fn press_feedback(button: Button, p: Palette) -> Button {
    button
        .hover(move |style| style.bg(color(p.key)))
        .active(move |style| style.bg(color(p.line)))
}

/// A button in the bar: words, or an icon with its name for assistive
/// technology.
pub fn bar_button(
    id: &'static str,
    label: &'static str,
    icon: Option<IconName>,
    disabled: bool,
    cx: &App,
) -> Button {
    let p = palette(cx);
    let button = outlined(id, label, p.pane, p).disabled(disabled);
    let button = if disabled {
        button.opacity(0.45)
    } else {
        press_feedback(button, p)
    };

    match icon {
        Some(icon) => button
            .w(px(32.))
            .child(Icon::new(icon).size(px(18.)).text_color(color(p.text))),
        None => button.px(px(11.)).child(label),
    }
}

/// A large button beside the main one.
pub fn secondary(id: &'static str, label: &'static str, icon: IconName, cx: &App) -> Button {
    let p = palette(cx);
    press_feedback(outlined(id, label, p.ground, p), p)
        .h(px(46.))
        .px(px(18.))
        .gap(px(10.))
        .rounded(px(10.))
        .text_size(px(16.))
        .child(Icon::new(icon).size(px(18.)))
        .child(label)
}

/// A small one, inside a notice.
pub fn small(id: &'static str, label: &'static str, cx: &App) -> Button {
    let p = palette(cx);
    press_feedback(outlined(id, label, p.pane, p), p)
        .h(px(26.))
        .px(px(9.))
        .text_size(px(13.))
        .child(label)
}

/// The one thing to do on a screen.
pub fn call_to_action(id: &'static str, label: &'static str, cx: &App) -> Button {
    let p = palette(cx);
    button(id, label, p, p.ground)
        .h(px(46.))
        .px(px(22.))
        .gap(px(10.))
        .rounded(px(10.))
        .bg(color(p.accent))
        .text_color(color(p.on_accent))
        .text_size(px(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .hover(|style| style.opacity(0.92))
        .active(|style| style.opacity(0.84))
}

/// Toss or Keep.
pub fn decision(which: Decision, narrow: bool, busy: bool, cx: &App) -> Button {
    let p = palette(cx);
    let (id, label, icon, fill) = match which {
        Decision::Toss => ("toss", "Toss", IconName::Delete, p.toss),
        Decision::Keep => ("keep", "Keep", IconName::Check, p.keep),
    };

    button(id, label, p, p.pane)
        .w(px(if narrow { 140. } else { 200. }))
        .h(px(52.))
        .gap(px(12.))
        .rounded(px(11.))
        .bg(color(fill))
        .text_color(color(p.on_decision))
        .text_size(px(18.))
        .font_weight(FontWeight::SEMIBOLD)
        .disabled(busy)
        .when(!busy, |this| {
            this.hover(|style| style.opacity(0.92))
                .active(|style| style.opacity(0.84))
        })
        .child(Icon::new(icon).size(px(20.)))
        .child(label)
}

pub fn hint(key: &'static str, label: &'static str, cx: &App) -> impl IntoElement {
    let p = palette(cx);
    h_flex()
        .flex_none()
        .items_center()
        .gap(px(7.))
        .child(
            div()
                .px(px(7.))
                .py(px(1.))
                .min_w(px(24.))
                .rounded(px(5.))
                .border_1()
                .border_color(color(p.line))
                .bg(color(p.key))
                .text_center()
                .text_color(color(p.text))
                .font_weight(FontWeight::MEDIUM)
                .child(key),
        )
        .child(label)
}

pub fn legend(cx: &App) -> Div {
    h_flex()
        .gap(px(20.))
        .flex_wrap()
        .justify_center()
        .text_size(px(13.))
        .text_color(color(palette(cx).muted))
        .child(hint("\u{2190}", "Toss", cx))
        .child(hint("\u{2192}", "Keep", cx))
        .child(hint("\u{2318}Z", "Undo", cx))
        .child(hint("I", "Details", cx))
        .child(hint("O", "Open", cx))
}

impl QuickToss {
    /// The bar along the top. The system's buttons sit in its left end, and
    /// the rest of it moves the window, as a title bar does.
    pub(super) fn bar(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = palette(cx);
        self.drag_area("bar", cx)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .w_full()
            .pr(px(14.))
            // In full screen the system's buttons are not there.
            .pl(px(if window.is_fullscreen() { 14. } else { 90. }))
            .bg(color(p.pane))
            .border_b_1()
            .border_color(color(p.line))
    }

    pub(super) fn drag_area(&self, id: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id(id)
            .h(BAR)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    // A press on a button of the bar is the button's.
                    if window.default_prevented() {
                        return;
                    }
                    // And a press here goes no further: over the settings, it
                    // would close them.
                    window.prevent_default();
                    cx.stop_propagation();
                    if event.click_count == 2 {
                        window.titlebar_double_click();
                    } else {
                        this.bar_pressed = true;
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, _| {
                if std::mem::take(&mut this.bar_pressed) && event.dragging() {
                    window.start_window_move();
                }
            }))
    }

    /// The bar of a screen that has no folder open.
    pub(super) fn plain_bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.bar(window, cx)
            .child(bar_title("QuickToss".into(), None, cx))
    }
}

/// The title in the middle of the bar, clear of the buttons on either side.
pub fn bar_title(title: SharedString, below: Option<String>, cx: &App) -> impl IntoElement {
    let p = palette(cx);
    div()
        .absolute()
        .inset_0()
        .px(px(200.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .line_height(relative(1.25))
        .child(
            div()
                .max_w_full()
                .truncate()
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .children(below.map(|below| {
            div()
                .text_size(px(12.))
                .text_color(color(p.muted))
                .child(below)
        }))
}

/// The font a text file is read in.
pub fn reading_font(cx: &App) -> SharedString {
    cx.theme().mono_font_family.clone()
}
