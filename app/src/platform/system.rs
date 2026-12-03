//! Small things only the system knows or can do.

/// Whether the person asked macOS to keep animation to a minimum.
#[cfg(target_os = "macos")]
pub fn reduce_motion() -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

#[cfg(not(target_os = "macos"))]
pub fn reduce_motion() -> bool {
    false
}

/// The standard About panel. Takes its name, version and icon from the bundle.
#[cfg(target_os = "macos")]
pub fn show_about() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;

    if let Some(main) = MainThreadMarker::new() {
        NSApplication::sharedApplication(main).orderFrontStandardAboutPanel(None);
    }
}

#[cfg(not(target_os = "macos"))]
pub fn show_about() {}
