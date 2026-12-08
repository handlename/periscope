//! The Dock icon. The bundle's `periscope.icns` is what Finder shows, but the
//! Dock can keep an icon it cached for the bundle identifier earlier, and a
//! development build has no bundle at all; setting the image at launch covers
//! both.

const ICON: &[u8] = include_bytes!("../../../packaging/icon/periscope-1024.png");

/// Call on the main thread once the application has started.
pub fn set() {
    use objc2::{AllocAnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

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
    #[test]
    fn the_icon_decodes() {
        use objc2::AllocAnyThread;
        use objc2_app_kit::NSImage;
        use objc2_foundation::NSData;

        let data = NSData::with_bytes(super::ICON);
        let image = NSImage::initWithData(NSImage::alloc(), &data).expect("a PNG AppKit reads");
        assert_eq!(image.size().width, 1024.);
    }
}
