//! One file at a time. The file gets the room; everything else stays in the
//! two bars.

use gpui_kit::base::{h_flex, v_flex, Scrollbar, ScrollbarMode};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::controls::{bar_button, bar_title, decision, hint, legend, reading_font};
use super::theme::{color, palette};
use crate::app::{Keep, QuickToss, StartOver, ToggleDetails, ToggleSettings, Toss, Undo};
use crate::core::files::{format_size, FileKind};
use crate::core::session::Decision;
use crate::previews::{Content, TextPage, LINE_HEIGHT};

/// Under this width the decisions give some of theirs to the file's name.
const NARROW: Pixels = px(800.);

/// Wider than this and the eye loses its place going back to the next line.
const PAGE: Pixels = px(900.);

/// Above the first line and below the last.
const PAGE_PADDING: Pixels = px(18.);

const PICTURE_RADIUS: Pixels = px(8.);

impl QuickToss {
    pub(super) fn render_triage(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let narrow = window.viewport_size().width <= NARROW;
        v_flex()
            .size_full()
            .child(self.render_triage_bar(window, cx))
            .child(self.render_stage(narrow, cx))
            .child(self.render_dock(narrow, cx))
    }

    fn render_triage_bar(&mut self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let session = &self.state.session;
        let total = session.files.len();
        let position = (session.current_index + 1).min(total);
        // Which folder you're in: obvious when you picked it, less so twenty
        // files later, and it's the difference between confident tossing and
        // second-guessing.
        let folder: SharedString = session
            .folder_path
            .as_deref()
            .map(folder_name)
            .unwrap_or_default()
            .into();

        self.bar(window, cx)
            .child(bar_title(
                folder,
                Some(format!("{position} of {total}")),
                cx,
            ))
            .child(
                bar_button("back", "\u{2039} Folders", None, false, cx)
                    .accessibility_label("Folders")
                    .on_click(
                        cx.listener(|this, _, window, cx| this.start_over(&StartOver, window, cx)),
                    ),
            )
            .child(div().flex_1())
            .child(
                bar_button("undo", "Undo", None, !session.can_undo(), cx)
                    .on_click(cx.listener(|this, _, window, cx| this.on_undo(&Undo, window, cx))),
            )
            .child(
                bar_button("details", "File details", Some(IconName::Eye), false, cx)
                    .tooltip(|window, cx| Tooltip::new("File details (I)").build(window, cx))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.toggle_details(&ToggleDetails, window, cx)
                    })),
            )
            .child(
                bar_button("settings", "Settings", Some(IconName::Settings), false, cx).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.toggle_settings(&ToggleSettings, window, cx)
                    }),
                ),
            )
            .child(
                div()
                    .id("progress")
                    .role(Role::ProgressIndicator)
                    .aria_label("Files gone through")
                    .aria_min_numeric_value(0.)
                    .aria_max_numeric_value(total as f64)
                    .aria_numeric_value(session.current_index as f64)
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(3.))
                    .child(
                        div()
                            .h_full()
                            .w(relative(session.progress()))
                            .bg(color(p.accent)),
                    ),
            )
    }

    // ---- the file ---------------------------------------------------------

    fn render_stage(&mut self, narrow: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let path = self.current_file().map(|file| file.path.clone());
        let content = path.as_deref().and_then(|path| self.previews.get(path));

        let body = match content {
            None => div()
                .text_color(color(palette(cx).muted))
                .child("Loading preview\u{2026}")
                .into_any_element(),

            Some(Content::Picture(image)) => img(image.clone())
                // An id of its own per file: it is what lets a GIF play, and
                // what makes the next one start at its first frame.
                .id(SharedString::from(format!("picture-{:?}", image.id)))
                .max_w_full()
                .max_h_full()
                .rounded(PICTURE_RADIUS)
                .into_any_element(),

            Some(Content::Text(page)) => render_page(page, cx).into_any_element(),

            Some(Content::Unavailable) => self.render_no_preview(cx).into_any_element(),
        };

        let outline = match content {
            Some(Content::Picture(image)) => Some(render_outline(image.clone(), cx)),
            _ => None,
        };
        let padding = px(if narrow { 14. } else { 20. });

        div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .items_center()
            .justify_center()
            .p(padding)
            .child(body)
            .children(outline.map(|outline| outline.absolute().inset(padding)))
            .children(
                self.state
                    .flash
                    .map(|decision| self.render_flash(decision, cx)),
            )
            .children(self.render_banner(px(14.), cx))
    }

    /// The end of the line for a file macOS can't draw: name it, and point at
    /// the one key that will open it properly.
    fn render_no_preview(&self, cx: &App) -> impl IntoElement {
        let p = palette(cx);
        let extension = self
            .current_file()
            .map(|file| file.extension.trim_start_matches('.').to_uppercase())
            .unwrap_or_default();

        v_flex()
            .items_center()
            .gap(px(14.))
            .text_size(px(16.))
            .text_color(color(p.muted))
            .child(
                Icon::new(IconName::File)
                    .size(px(64.))
                    .text_color(color(p.muted)),
            )
            .child(if extension.is_empty() {
                "No preview for this one".to_string()
            } else {
                format!("No preview for {extension} files")
            })
            .child(hint("O", "Open it", cx))
    }

    /// The beat of feedback between pressing a key and the file moving.
    fn render_flash(&self, decision: Decision, cx: &App) -> impl IntoElement {
        let p = palette(cx);
        let (label, tint) = match decision {
            Decision::Toss => ("Tossed", p.toss),
            Decision::Keep => ("Kept", p.keep),
        };

        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("flash")
                    .role(Role::Status)
                    .aria_label(label)
                    .px(px(26.))
                    .py(px(12.))
                    .rounded_full()
                    .bg(color(tint))
                    .text_color(color(p.on_decision))
                    .text_size(px(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .shadow_lg()
                    .child(label),
            )
    }

    // ---- what it is, and what to do with it -------------------------------

    fn render_dock(&mut self, narrow: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(file) = self.current_file().cloned() else {
            return div().into_any_element();
        };
        let p = palette(cx);
        let busy = self.state.busy();
        let update = self.render_update(cx);

        v_flex()
            .flex_none()
            .bg(color(p.pane))
            .border_t_1()
            .border_color(color(p.line))
            .when(self.state.show_details, |this| {
                this.child(
                    h_flex()
                        .gap(px(14.))
                        .px(px(18.))
                        .py(px(7.))
                        .bg(color(p.ground))
                        .border_b_1()
                        .border_color(color(p.line))
                        .text_size(px(13.))
                        .text_color(color(p.muted))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(file.path.display().to_string()),
                        )
                        .child(div().flex_none().child(format!(
                            "{} \u{00b7} {}",
                            file.extension,
                            file.kind.label()
                        ))),
                )
            })
            .child(
                h_flex()
                    .items_center()
                    .gap(px(if narrow { 12. } else { 20. }))
                    .px(px(18.))
                    .pt(px(12.))
                    .pb(px(6.))
                    .child(decision(Decision::Toss, narrow, busy, cx).on_click(
                        cx.listener(|this, _, window, cx| this.on_toss(&Toss, window, cx)),
                    ))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .child(
                                div()
                                    .max_w_full()
                                    .truncate()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(file.name.clone()),
                            )
                            .child(
                                div()
                                    .max_w_full()
                                    .truncate()
                                    .text_size(px(14.))
                                    .text_color(color(p.muted))
                                    .child(format!(
                                        "{} \u{00b7} {} \u{00b7} {}",
                                        format_size(file.size),
                                        format_modified(&file.modified),
                                        kind_label(file.kind)
                                    )),
                            ),
                    )
                    .child(decision(Decision::Keep, narrow, busy, cx).on_click(
                        cx.listener(|this, _, window, cx| this.on_keep(&Keep, window, cx)),
                    )),
            )
            .child(
                h_flex()
                    .px(px(18.))
                    .pt(px(6.))
                    .pb(px(10.))
                    .gap(px(14.))
                    .items_center()
                    .map(|this| match update {
                        // The notice takes the end of the row, so that it never
                        // covers Keep.
                        Some(update) => this.justify_between().child(legend(cx)).child(update),
                        None => this.justify_center().child(legend(cx)),
                    }),
            )
            .into_any_element()
    }
}

/// A text file, to be read: dark on light or light on dark, at a size and
/// spacing meant for reading, using the whole height there is.
fn render_page(page: &TextPage, cx: &App) -> impl IntoElement {
    let p = palette(cx);
    let pieces = page.pieces.clone();
    let laid_out = page.clone();
    let scrolled = page.list.clone();

    v_flex()
        .id("page")
        .role(Role::Document)
        .aria_label("File contents")
        .size_full()
        .max_w(PAGE)
        .rounded(px(8.))
        .border_1()
        .border_color(color(p.line))
        .bg(color(p.pane))
        .overflow_hidden()
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                // Here and not on the list, which doesn't hand its text style
                // down to what it draws.
                .font_family(reading_font(cx))
                .text_size(px(14.))
                .line_height(LINE_HEIGHT)
                .text_color(color(p.text))
                .child(
                    list(page.list.clone(), move |index, _, _| {
                        div()
                            .px(px(20.))
                            .min_h(LINE_HEIGHT)
                            .child(pieces[index].clone())
                            .into_any_element()
                    })
                    .size_full()
                    .py(PAGE_PADDING),
                )
                // Over the part of a line the bottom edge would slice through.
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            let scroll = scrolled.logical_scroll_top().offset_in_item;
                            let cut = cut_line(bounds.size.height, scroll);
                            let mut strip = bounds;
                            strip.origin.y = bounds.bottom() - cut;
                            strip.size.height = cut;
                            window.paint_quad(fill(strip, color(p.pane)));
                        },
                    )
                    .absolute()
                    .top_0()
                    .bottom_0()
                    // Short of the page's rounded corners.
                    .left(px(8.))
                    .right(px(8.)),
                )
                .child(canvas(move |_, _, _| laid_out.guess_heights(), |_, _, _, _| {}).absolute())
                .child(
                    div().absolute().inset_0().child(
                        Scrollbar::vertical(&page.list)
                            .id("page-scrollbar")
                            .mode(ScrollbarMode::Always)
                            .styles(move |styles| {
                                styles
                                    .track(|track| track.bg(transparent_black()))
                                    .track_hover(|track| track.bg(transparent_black()))
                                    .track_active(|track| track.bg(transparent_black()))
                                    .thumb(|thumb| thumb.bg(color(p.edge)).radius(px(4.)))
                                    .thumb_hover(|thumb| thumb.bg(color(p.muted)).radius(px(4.)))
                                    .thumb_active(|thumb| thumb.bg(color(p.muted)).radius(px(4.)))
                            }),
                    ),
                ),
        )
        .when(page.truncated, |this| {
            this.child(
                div()
                    .border_t_1()
                    .border_color(color(p.line))
                    .px(px(20.))
                    .py(px(8.))
                    .text_size(px(13.))
                    .text_color(color(p.muted))
                    .child("Showing the first 256 KB \u{2014} press O to open the whole file."),
            )
        })
}

/// A line around a picture. A white page and the ground behind it are nearly
/// the same white: without it, the page has no sides. Not a border on the
/// element, which is as wide as the room it has rather than as the picture.
fn render_outline(image: std::sync::Arc<RenderImage>, cx: &App) -> Canvas<()> {
    let edge = color(palette(cx).edge);
    canvas(
        |_, _, _| (),
        move |room, _, window, _| {
            let around = fitted(room, image.size(0).map(|side| px(side.0 as f32)));
            window.paint_quad(quad(
                around,
                Corners::all(PICTURE_RADIUS).clamp_radii_for_quad_size(around.size),
                transparent_black(),
                px(1.),
                edge,
                BorderStyle::default(),
            ));
        },
    )
}

/// Where a picture this size is drawn: in the middle of the room it has, never
/// larger than it is.
fn fitted(room: Bounds<Pixels>, picture: Size<Pixels>) -> Bounds<Pixels> {
    let scale = (room.size.width / picture.width)
        .min(room.size.height / picture.height)
        .min(1.);
    let size = picture.map(|side| side * scale);
    Bounds::centered_at(room.center(), size)
}

/// How much of a text pane this tall is less than a whole line, at its bottom,
/// when the line at its top is scrolled by `scroll`.
fn cut_line(height: Pixels, scroll: Pixels) -> Pixels {
    px((height - PAGE_PADDING + scroll)
        .as_f32()
        .rem_euclid(LINE_HEIGHT.as_f32()))
}

/// A folder's name, or where it is when it has none, as the top of a disk.
fn folder_name(path: &std::path::Path) -> String {
    match path.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => path.display().to_string(),
    }
}

fn kind_label(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Image => "Image",
        FileKind::Document => "Document",
        FileKind::Video => "Video",
        FileKind::Other => "File",
    }
}

/// "Sep 10, 2026 at 22:41" — the same information the Electron build's
/// `Intl.DateTimeFormat` produced, in local time.
fn format_modified(modified: &std::time::SystemTime) -> String {
    let datetime: chrono::DateTime<chrono::Local> = (*modified).into();
    datetime.format("%b %-d, %Y at %H:%M").to_string()
}

#[cfg(test)]
mod tests {
    // By name: gpui's glob brings a `test` macro that would shadow Rust's.
    use super::{cut_line, fitted, folder_name, format_modified, kind_label};
    use crate::core::files::FileKind;
    use gpui_kit::{bounds, point, px, size};
    use std::path::Path;

    #[test]
    fn the_sliced_line_is_measured_whatever_the_height_and_the_scroll() {
        let cut = |height: f32, scroll: f32| cut_line(px(height), px(scroll));
        // 18 above, then ten whole lines, and what is left over.
        assert_eq!(cut(18. + 220., 0.), px(0.));
        assert_eq!(cut(18. + 227., 0.), px(7.));
        // Scrolling moves the lines up, and more of the last one shows.
        assert_eq!(cut(18. + 227., 5.), px(12.));
        assert_eq!(cut(18. + 227., 22. * 3.), px(7.));
        // Scrolled to the end, only the space below the last line is covered.
        assert_eq!(cut(18. + 227. + 11., 0.), px(18.));
    }

    #[test]
    fn the_outline_goes_where_the_picture_does() {
        let room = bounds(point(px(20.), px(50.)), size(px(1000.), px(600.)));
        // Too tall: as high as the room, and in the middle of it.
        assert_eq!(
            fitted(room, size(px(800.), px(1200.))),
            bounds(point(px(320.), px(50.)), size(px(400.), px(600.)))
        );
        // Smaller than the room: its own size.
        assert_eq!(
            fitted(room, size(px(100.), px(40.))),
            bounds(point(px(470.), px(330.)), size(px(100.), px(40.)))
        );
    }

    #[test]
    fn dates_read_like_the_old_build() {
        use chrono::TimeZone;
        let when = chrono::Local
            .with_ymd_and_hms(2026, 9, 10, 22, 41, 0)
            .unwrap();
        assert_eq!(format_modified(&when.into()), "Sep 10, 2026 at 22:41");
    }

    #[test]
    fn kinds_are_named_in_words() {
        assert_eq!(kind_label(FileKind::Image), "Image");
        assert_eq!(kind_label(FileKind::Document), "Document");
        assert_eq!(kind_label(FileKind::Video), "Video");
        assert_eq!(kind_label(FileKind::Other), "File");
    }

    #[test]
    fn a_folder_always_has_something_to_be_called() {
        assert_eq!(folder_name(Path::new("/tmp/Downloads")), "Downloads");
        assert_eq!(folder_name(Path::new("/")), "/");
    }
}
