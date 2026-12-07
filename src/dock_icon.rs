use objc2::AllocAnyThread;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSImage};
use objc2_foundation::NSData;

const ICON_PNG: &[u8] = include_bytes!("../assets/icon-512.png");

pub fn set_dock_icon() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let png = NSData::with_bytes(ICON_PNG);
    let Some(icon) = NSImage::initWithData(NSImage::alloc(), &png) else {
        return;
    };
    unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&icon)) };
}
