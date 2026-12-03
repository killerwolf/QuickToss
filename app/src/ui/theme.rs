//! The colors, light and dark. The only place that names one.

use gpui_kit::component::{ActiveTheme, Theme};
use gpui_kit::{rgb, App, Hsla, Window};

#[derive(Clone, Copy)]
pub struct Palette {
    /// Behind the file.
    pub ground: u32,
    /// The bars, the cards, and the page a text is read on.
    pub pane: u32,
    /// Between two surfaces. Decoration: nothing depends on seeing it.
    pub line: u32,
    /// Around a control, where it is what makes the control visible.
    pub edge: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub toss: u32,
    pub keep: u32,
    pub on_decision: u32,
    pub key: u32,
    pub switch_off: u32,
}

pub const LIGHT: Palette = Palette {
    ground: 0xf3f3f5,
    pane: 0xffffff,
    line: 0xd9d9de,
    edge: 0x85858d,
    text: 0x1d1d1f,
    muted: 0x5f5f66,
    accent: 0x0a63d8,
    on_accent: 0xffffff,
    toss: 0xb3261e,
    keep: 0x17663a,
    on_decision: 0xffffff,
    key: 0xececf0,
    switch_off: 0x77777f,
};

pub const DARK: Palette = Palette {
    ground: 0x1c1c1e,
    pane: 0x2a2a2d,
    line: 0x434348,
    edge: 0x85858d,
    text: 0xf5f5f7,
    muted: 0xb0b0b8,
    accent: 0x4c9bff,
    on_accent: 0x06121f,
    toss: 0xff9c94,
    keep: 0x86e0a8,
    on_decision: 0x12160f,
    key: 0x3a3a3f,
    switch_off: 0x77777f,
};

/// The palette for the appearance the window is in.
pub fn palette(cx: &App) -> Palette {
    if cx.theme().is_dark() {
        DARK
    } else {
        LIGHT
    }
}

pub fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// Take the system's light or dark appearance.
pub fn follow_system(window: &mut Window, cx: &mut App) {
    Theme::sync_system_appearance(Some(window), cx);
    apply(cx);
}

/// Give the kit's own controls our colors. Their theme is rebuilt each time the
/// appearance changes, so this comes after.
pub fn apply(cx: &mut App) {
    let p = palette(cx);
    let theme = Theme::global_mut(cx);

    theme.colors.background = color(p.ground);
    theme.colors.foreground = color(p.text);
    theme.colors.ring = color(p.accent);
    theme.tokens.background = color(p.ground).into();
    theme.tokens.primary = color(p.accent).into();
    theme.tokens.switch = color(p.switch_off).into();
    theme.tokens.switch_thumb = color(0xffffff).into();
    theme.tokens.popover = color(p.pane).into();
    theme.tokens.popover_foreground = color(p.text).into();
}

#[cfg(test)]
mod tests {
    use super::{Palette, DARK, LIGHT};

    /// How two colors contrast, by the WCAG formula: 1 to 21.
    fn contrast(a: u32, b: u32) -> f64 {
        let luminance = |hex: u32| {
            let channel = |shift: u32| {
                let c = f64::from((hex >> shift) & 0xff) / 255.;
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    fn both(check: impl Fn(&Palette)) {
        check(&LIGHT);
        check(&DARK);
    }

    #[test]
    fn the_formula_agrees_with_the_known_extremes() {
        assert!((contrast(0x000000, 0xffffff) - 21.).abs() < 0.01);
        assert!((contrast(0x777777, 0xffffff) - 4.48).abs() < 0.01);
    }

    #[test]
    fn a_text_file_is_read_at_the_highest_level() {
        both(|p| assert!(contrast(p.text, p.pane) >= 7.));
    }

    #[test]
    fn all_text_can_be_read() {
        both(|p| {
            for (text, on) in [
                (p.text, p.ground),
                (p.text, p.key),
                (p.muted, p.ground),
                (p.muted, p.pane),
                (p.on_accent, p.accent),
                (p.on_decision, p.toss),
                (p.on_decision, p.keep),
                (p.toss, p.pane),
                (p.keep, p.pane),
            ] {
                let ratio = contrast(text, on);
                assert!(ratio >= 4.5, "{text:06x} on {on:06x}: {ratio:.2}");
            }
        });
    }

    #[test]
    fn controls_can_be_seen() {
        both(|p| {
            for (part, on) in [
                (p.edge, p.pane),
                (p.accent, p.pane),
                (p.accent, p.ground),
                (p.switch_off, 0xffffff),
            ] {
                let ratio = contrast(part, on);
                assert!(ratio >= 3., "{part:06x} on {on:06x}: {ratio:.2}");
            }
        });
    }
}
