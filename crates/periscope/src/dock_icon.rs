//! The Dock icon for unbundled (`cargo run`) launches. Bundled `.app` builds
//! provide `Assets.car` (macOS 26 Liquid Glass) and `periscope.icns`, so we
//! leave their Dock icon to AppKit instead of overwriting it with a flat PNG.

use std::path::Path;

const ICON: &[u8] = include_bytes!("../../../packaging/icon/periscope-1024.png");

fn is_bundled_exe_path(exe: &Path) -> bool {
    let Some(macos_dir) = exe.parent() else {
        return false;
    };
    let Some(contents_dir) = macos_dir.parent() else {
        return false;
    };
    let Some(bundle_dir) = contents_dir.parent() else {
        return false;
    };
    macos_dir.file_name().and_then(|s| s.to_str()) == Some("MacOS")
        && contents_dir.file_name().and_then(|s| s.to_str()) == Some("Contents")
        && bundle_dir.extension().and_then(|s| s.to_str()) == Some("app")
}

/// Call on the main thread once the application has started.
pub fn set() {
    use objc2::{AllocAnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    if std::env::current_exe()
        .map(|p| is_bundled_exe_path(&p))
        .unwrap_or(false)
    {
        return;
    }

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(ICON);
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
        unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn the_icon_decodes() {
        use objc2::AllocAnyThread;
        use objc2_app_kit::NSImage;
        use objc2_foundation::NSData;

        let data = NSData::with_bytes(super::ICON);
        let image = NSImage::initWithData(NSImage::alloc(), &data).expect("a PNG AppKit reads");
        assert_eq!(image.size().width, 1024.);
    }

    #[test]
    fn detects_bundled_app_executable() {
        assert!(super::is_bundled_exe_path(Path::new(
            "/Applications/Periscope.app/Contents/MacOS/periscope"
        )));
        assert!(super::is_bundled_exe_path(Path::new(
            "dist/Periscope Dev.app/Contents/MacOS/periscope"
        )));
        assert!(!super::is_bundled_exe_path(Path::new(
            "target/debug/periscope"
        )));
    }
}
