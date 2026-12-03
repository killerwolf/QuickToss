//! The settings, over whatever screen they were opened from.

use gpui_kit::base::{h_flex, v_flex, FocusTrapElement};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::IconName;
use gpui_kit::*;

use super::controls::bar_button;
use super::theme::{color, palette};
use crate::app::{QuickToss, ToggleSettings};
use crate::core::state::Event;

impl QuickToss {
    pub(super) fn render_settings(&mut self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if !self.state.settings_open {
            return None;
        }
        let p = palette(cx);

        let card = v_flex()
            .id("settings-card")
            .role(Role::Dialog)
            .aria_label("Settings")
            .track_focus(&self.settings_focus)
            .focus_trap("settings-trap", &self.settings_focus)
            .w(px(450.))
            .px(px(20.))
            .py(px(18.))
            .gap(px(14.))
            .rounded(px(13.))
            .border_1()
            .border_color(color(p.line))
            .bg(color(p.pane))
            .shadow_lg()
            // Swallow clicks inside the card so they don't reach the
            // backdrop's dismiss handler.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(17.))
                            .font_weight(FontWeight::BOLD)
                            .child("Settings"),
                    )
                    .child(
                        bar_button(
                            "close-settings",
                            "Close settings",
                            Some(IconName::Close),
                            false,
                            cx,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_settings(&ToggleSettings, window, cx)
                        })),
                    ),
            )
            .child(
                v_flex()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(color(p.line))
                    .bg(color(p.ground))
                    .child(self.render_option(
                        "sound-effects",
                        "Sound effects",
                        "A short cue on every decision.",
                        self.state.settings.sound_effects,
                        Event::SetSoundEffects,
                        cx,
                    ))
                    .child(
                        self.render_option(
                            "confirm-toss",
                            "Confirm before tossing",
                            "Ask before a file goes to the Trash.",
                            self.state.settings.confirm_toss,
                            Event::SetConfirmToss,
                            cx,
                        )
                        .border_t_1()
                        .border_color(color(p.line)),
                    ),
            );

        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(hsla(0., 0., 0., 0.42))
                // Nothing behind it can be hovered, pressed or scrolled, so the
                // click that closes the settings doesn't also land on Toss.
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        window.prevent_default();
                        this.toggle_settings(&ToggleSettings, window, cx)
                    }),
                )
                // The title bar still moves the window.
                .child(
                    self.drag_area("settings-bar", cx)
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0(),
                )
                .child(card),
        )
    }

    fn render_option(
        &self,
        id: &'static str,
        title: &'static str,
        description: &'static str,
        checked: bool,
        event: fn(bool) -> Event,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = palette(cx);
        h_flex()
            .items_center()
            .gap(px(16.))
            .p(px(14.))
            .child(
                v_flex()
                    .flex_1()
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(color(p.muted))
                            .child(description),
                    ),
            )
            .child(
                Switch::new(id)
                    .checked(checked)
                    .accessibility_label(title)
                    .on_click(cx.listener(move |this, value: &bool, window, cx| {
                        this.handle(event(*value), Some(window), cx);
                    })),
            )
    }
}
