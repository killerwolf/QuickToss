//! What QuickToss looks like.
//!
//! The shape of the app is unchanged from the Electron build — welcome, one
//! file at a time, a summary at the end, the same keys throughout — but the
//! chrome is quiet: a bar above, a bar below, and the file has the rest.

mod controls;
mod done;
mod settings;
pub mod theme;
mod triage;
mod welcome;

use gpui_kit::base::h_flex;
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use self::theme::{color, palette};
use crate::app::{QuickToss, KEY_CONTEXT};
use crate::core::state::{Banner, Screen, Tone};
use crate::platform::update::UpdateStatus;

impl Render for QuickToss {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.previews.release(window, cx);
        let p = palette(cx);

        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_toss))
            .on_action(cx.listener(Self::on_keep))
            .on_action(cx.listener(Self::on_undo))
            .on_action(cx.listener(Self::toggle_details))
            .on_action(cx.listener(Self::toggle_settings))
            .on_action(cx.listener(Self::open_externally))
            .on_action(cx.listener(Self::choose_folder))
            .on_action(cx.listener(Self::start_over))
            .on_action(cx.listener(Self::dismiss))
            .on_action(cx.listener(Self::on_space))
            .on_action(cx.listener(Self::close_window))
            .on_action(cx.listener(Self::minimize))
            .on_action(cx.listener(Self::zoom))
            .capture_any_mouse_up(cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .relative()
            .size_full()
            .bg(color(p.ground))
            .text_color(color(p.text))
            .text_size(px(14.))
            .line_height(relative(1.4))
            .child(match self.state.screen {
                Screen::Welcome => self.render_welcome(window, cx).into_any_element(),
                Screen::Viewing => self.render_triage(window, cx).into_any_element(),
                Screen::Complete => self.render_done(window, cx).into_any_element(),
            })
            // While there is a file, the notices have places of their own, off
            // the file's controls.
            .when(self.state.screen != Screen::Viewing, |this| {
                this.children(self.render_update(cx).map(|update| {
                    div()
                        .absolute()
                        .bottom(px(18.))
                        .right(px(18.))
                        .child(update)
                }))
                .children(self.render_banner(px(64.), cx))
            })
            .children(self.render_settings(cx))
    }
}

impl QuickToss {
    fn render_banner(&mut self, bottom: Pixels, cx: &App) -> Option<impl IntoElement> {
        let Banner { text, tone, .. } = self.state.banner.clone()?;
        let p = palette(cx);

        let (role, icon, tint) = match tone {
            Tone::Neutral => (Role::Status, IconName::Info, p.text),
            Tone::Problem => (Role::Alert, IconName::TriangleAlert, p.toss),
        };

        Some(
            div()
                .absolute()
                .bottom(bottom)
                .left_0()
                .right_0()
                .px(px(20.))
                .flex()
                .justify_center()
                .child(
                    h_flex()
                        .id("banner")
                        .role(role)
                        .aria_label(text.clone())
                        .max_w_full()
                        .items_center()
                        .gap(px(10.))
                        .rounded(px(12.))
                        .border_1()
                        .border_color(color(match tone {
                            Tone::Neutral => p.edge,
                            Tone::Problem => p.toss,
                        }))
                        .bg(color(p.pane))
                        .shadow_lg()
                        .px(px(16.))
                        .py(px(9.))
                        .child(
                            Icon::new(icon)
                                .size(px(18.))
                                .flex_none()
                                .text_color(color(tint)),
                        )
                        .child(div().min_w_0().child(text)),
                ),
        )
    }

    fn render_update(&mut self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let UpdateStatus::Available { version } = self.update.clone()? else {
            return None;
        };
        let p = palette(cx);

        Some(
            h_flex()
                .flex_none()
                .items_center()
                .gap(px(10.))
                .rounded_full()
                .border_1()
                .border_color(color(p.line))
                .bg(color(p.pane))
                .pl(px(14.))
                .pr(px(3.))
                .py(px(2.))
                .text_size(px(13.))
                .child(format!("Version {version} is out"))
                .child(
                    controls::small("get-update", "Get it", cx)
                        .rounded_full()
                        .on_click(cx.listener(|this, _, _, cx| this.open_release_page(cx))),
                ),
        )
    }
}
