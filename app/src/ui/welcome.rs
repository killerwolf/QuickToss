//! Before a folder is open.

use std::sync::{Arc, LazyLock};

use gpui_kit::base::v_flex;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Icon, IconName};
use gpui_kit::*;

use super::controls::{call_to_action, legend};
use super::theme::{color, palette};
use crate::app::{ChooseFolder, QuickToss};

static ICON: LazyLock<Arc<Image>> = LazyLock::new(|| {
    let png = include_bytes!("../../../assets/icon-256.png");
    Arc::new(Image::from_bytes(ImageFormat::Png, png.to_vec()))
});

impl QuickToss {
    pub(super) fn render_welcome(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = palette(cx);
        let opening = self.state.scanning();
        let label = if opening {
            "Opening\u{2026}"
        } else {
            "Choose a folder"
        };

        v_flex()
            .size_full()
            .child(self.plain_bar(window, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .items_center()
                    .justify_center()
                    .gap(px(20.))
                    .p(px(20.))
                    .child(img(ICON.clone()).size(px(104.)))
                    .child(
                        div()
                            .text_size(px(34.))
                            .line_height(relative(1.2))
                            .font_weight(FontWeight::BOLD)
                            .child("QuickToss"),
                    )
                    .child(
                        div()
                            .max_w(px(480.))
                            .text_center()
                            .text_size(px(17.))
                            .text_color(color(p.muted))
                            .child(
                                "Point it at a folder and go through it one file at a time. \
                                 Nothing leaves your Mac, and anything you toss waits in the Trash.",
                            ),
                    )
                    .child(
                        call_to_action("choose-folder", label, cx)
                            .disabled(opening)
                            .child(if opening {
                                Spinner::new().color(color(p.on_accent)).into_any_element()
                            } else {
                                Icon::new(IconName::FolderOpen)
                                    .size(px(20.))
                                    .into_any_element()
                            })
                            .child(label)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.choose_folder(&ChooseFolder, window, cx)
                            })),
                    )
                    .child(div().mt(px(8.)).child(legend(cx))),
            )
    }
}
