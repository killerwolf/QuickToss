//! After the last file.

use gpui_kit::base::{h_flex, v_flex};
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::controls::{call_to_action, secondary};
use super::theme::{color, palette};
use crate::app::{QuickToss, Undo};
use crate::core::state::Event;

impl QuickToss {
    pub(super) fn render_done(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = palette(cx);
        let tossed = self.state.session.tossed.len();
        let kept = self.state.session.kept.len();

        v_flex()
            .size_full()
            .child(self.plain_bar(window, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .items_center()
                    .justify_center()
                    .gap(px(22.))
                    .p(px(20.))
                    .child(
                        div()
                            .text_size(px(34.))
                            .line_height(relative(1.2))
                            .font_weight(FontWeight::BOLD)
                            .child("All done"),
                    )
                    .child(
                        div()
                            .text_size(px(17.))
                            .text_color(color(p.muted))
                            .child(summary_line(tossed, kept)),
                    )
                    .child(
                        h_flex()
                            .w(px(400.))
                            .rounded(px(14.))
                            .border_1()
                            .border_color(color(p.line))
                            .bg(color(p.pane))
                            .child(stat(tossed, "Tossed", p.toss))
                            .child(
                                stat(kept, "Kept", p.keep)
                                    .border_l_1()
                                    .border_color(color(p.line)),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(px(12.))
                            .child(
                                call_to_action("another", "Choose another folder", cx)
                                    .child(Icon::new(IconName::FolderOpen).size(px(20.)))
                                    .child("Choose another folder")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.handle(Event::ChooseAnother, Some(window), cx);
                                    })),
                            )
                            .when(self.state.session.can_undo(), |this| {
                                this.child(
                                    secondary("undo-last", "Undo last", IconName::Undo, cx)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.on_undo(&Undo, window, cx)
                                        })),
                                )
                            }),
                    ),
            )
    }
}

fn stat(count: usize, label: &'static str, tint: u32) -> Div {
    v_flex()
        .flex_1()
        .items_center()
        .p(px(20.))
        .child(
            div()
                .text_size(px(36.))
                .line_height(relative(1.2))
                .font_weight(FontWeight::BOLD)
                .text_color(color(tint))
                .child(count.to_string()),
        )
        .child(div().text_size(px(14.)).child(label))
}

fn summary_line(tossed: usize, kept: usize) -> &'static str {
    if tossed > kept {
        "That folder is a lot lighter than it was."
    } else if kept > tossed {
        "Mostly keepers \u{2014} at least now you know."
    } else {
        "An even split. Decisive."
    }
}

#[cfg(test)]
mod tests {
    use super::summary_line;

    #[test]
    fn the_summary_matches_the_tally() {
        assert_eq!(
            summary_line(2, 1),
            "That folder is a lot lighter than it was."
        );
        assert_eq!(
            summary_line(1, 2),
            "Mostly keepers \u{2014} at least now you know."
        );
        assert_eq!(summary_line(1, 1), "An even split. Decisive.");
    }
}
