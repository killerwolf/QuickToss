//! QuickToss — clean out a cluttered folder the way you'd swipe through a
//! dating app: one file at a time, left to toss, right to keep.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod core;
#[cfg(debug_assertions)]
mod drive;
mod platform;
mod previews;
mod ui;

use gpui_kit::component::Root;
use gpui_kit::*;

use app::{
    ChooseFolder, CloseWindow, Dismiss, Keep, Minimize, OpenExternally, QuickToss, Space,
    StartOver, ToggleDetails, ToggleSettings, Toss, Undo, Zoom, KEY_CONTEXT,
};

actions!(quicktoss, [About, Hide, HideOthers, ShowAll, Quit]);

/// The keys, unchanged from the Electron build, plus `O` to open the file in
/// whatever app owns it — the escape hatch for anything QuickToss can't draw.
fn key_bindings() -> Vec<KeyBinding> {
    let context = Some(KEY_CONTEXT);

    vec![
        KeyBinding::new("left", Toss, context),
        KeyBinding::new("backspace", Toss, context),
        KeyBinding::new("right", Keep, context),
        KeyBinding::new("space", Space, context),
        KeyBinding::new("cmd-z", Undo, context),
        KeyBinding::new("i", ToggleDetails, context),
        KeyBinding::new("o", OpenExternally, context),
        KeyBinding::new("cmd-o", ChooseFolder, context),
        KeyBinding::new("cmd-,", ToggleSettings, context),
        KeyBinding::new("escape", Dismiss, context),
        KeyBinding::new("cmd-shift-o", StartOver, context),
        KeyBinding::new("cmd-w", CloseWindow, context),
        KeyBinding::new("cmd-m", Minimize, context),
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("cmd-alt-h", HideOthers, None),
    ]
}

fn window_options(cx: &mut App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1100.), px(760.)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("QuickToss".into()),
            // The app's own bar is the title bar; the system draws its three
            // buttons in it.
            appears_transparent: true,
            traffic_light_position: Some(point(px(19.), px(19.))),
        }),
        app_owns_titlebar_drag: true,
        window_min_size: Some(size(px(720.), px(560.))),
        ..Default::default()
    }
}

/// The menu bar a Mac app is expected to have. Every item is something the app
/// already did; the menus make it findable, with its shortcut beside it.
///
/// Toss, Keep and the other single-key commands stay out: as menu shortcuts
/// they would be taken before the focused control could see the key.
fn menus() -> Vec<Menu> {
    let menu = |name: &'static str, items| Menu {
        name: name.into(),
        items,
        disabled: false,
    };

    vec![
        menu(
            "QuickToss",
            vec![
                MenuItem::action("About QuickToss", About),
                MenuItem::separator(),
                MenuItem::action("Settings\u{2026}", ToggleSettings),
                MenuItem::separator(),
                MenuItem::os_submenu("Services", SystemMenuType::Services),
                MenuItem::separator(),
                MenuItem::action("Hide QuickToss", Hide),
                MenuItem::action("Hide Others", HideOthers),
                MenuItem::action("Show All", ShowAll),
                MenuItem::separator(),
                MenuItem::action("Quit QuickToss", Quit),
            ],
        ),
        menu(
            "File",
            vec![
                MenuItem::action("Open Folder\u{2026}", ChooseFolder),
                MenuItem::action("Back to Folders", StartOver),
                MenuItem::separator(),
                MenuItem::action("Close Window", CloseWindow),
            ],
        ),
        menu("Edit", vec![MenuItem::action("Undo", Undo)]),
        menu(
            "Window",
            vec![
                MenuItem::action("Minimize", Minimize),
                MenuItem::action("Zoom", Zoom),
            ],
        ),
    ]
}

/// The one view, which outlives the window: closing the window puts the folder
/// you were going through away, and reopening it brings it back.
struct MainView(Entity<QuickToss>);

impl Global for MainView {}

fn main() {
    let app = gpui_kit::application().with_assets(gpui_kit::assets::Assets);

    // A click on the Dock icon, or opening the app again, with no window up.
    app.on_reopen(|cx| {
        if cx.windows().is_empty() {
            if let Some(MainView(view)) = cx.try_global::<MainView>() {
                show_window(&view.clone(), cx);
            }
        }
        cx.activate(true);
    });

    app.run(|cx: &mut App| {
        gpui_kit::init(cx);
        cx.bind_keys(key_bindings());

        cx.on_action(|_: &Quit, cx: &mut App| cx.quit());
        cx.on_action(|_: &Hide, cx: &mut App| cx.hide());
        cx.on_action(|_: &HideOthers, cx: &mut App| cx.hide_other_apps());
        cx.on_action(|_: &ShowAll, cx: &mut App| cx.unhide_other_apps());
        cx.on_action(|_: &About, _: &mut App| platform::system::show_about());
        cx.set_menus(menus());

        let view = cx.new(QuickToss::new);
        show_window(&view, cx);
        #[cfg(debug_assertions)]
        drive::start(view.clone(), cx);
        cx.set_global(MainView(view));

        cx.activate(true);
    });
}

fn show_window(view: &Entity<QuickToss>, cx: &mut App) {
    let options = window_options(cx);
    let view = view.clone();

    // At once, not in a task: two clicks on the Dock icon must not both find no
    // window and open one each.
    cx.open_window(options, |window, cx| {
        view.update(cx, |this, cx| this.attach(window, cx));
        cx.new(|cx| Root::new(AnyView::from(view), window, cx))
    })
    .expect("failed to open the QuickToss window");
}

#[cfg(test)]
mod tests {
    use super::{key_bindings, menus};
    use gpui_kit::MenuItem;
    use std::collections::HashMap;

    /// The keys people already know. K01, K02.
    #[test]
    fn every_key_still_does_what_it_did() {
        let bound: HashMap<String, String> = key_bindings()
            .iter()
            .map(|binding| {
                let keys: Vec<String> = binding
                    .keystrokes()
                    .iter()
                    .map(|key| key.inner().unparse())
                    .collect();
                (keys.join(" "), binding.action().name().to_string())
            })
            .collect();

        for (key, action) in [
            ("left", "Toss"),
            ("backspace", "Toss"),
            ("right", "Keep"),
            ("space", "Space"),
            ("cmd-z", "Undo"),
            ("i", "ToggleDetails"),
            ("o", "OpenExternally"),
            ("cmd-o", "ChooseFolder"),
            ("cmd-,", "ToggleSettings"),
            ("escape", "Dismiss"),
            ("cmd-shift-o", "StartOver"),
            ("cmd-q", "Quit"),
        ] {
            assert_eq!(
                bound.get(key).map(String::as_str),
                Some(format!("quicktoss::{action}").as_str()),
                "{key}"
            );
        }
    }

    #[test]
    fn the_menu_bar_has_the_menus_a_mac_app_has() {
        let menus = menus();
        let names: Vec<&str> = menus.iter().map(|menu| menu.name.as_ref()).collect();
        assert_eq!(names, ["QuickToss", "File", "Edit", "Window"]);

        let last = menus[0].items.last();
        assert!(matches!(last, Some(MenuItem::Action { name, .. }) if name == "Quit QuickToss"));
    }
}
