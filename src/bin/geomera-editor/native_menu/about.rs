use super::{Editor, main_thread};
use objc2::AnyThread;
use objc2_app_kit::{
    NSAlert, NSAlertSecondButtonReturn, NSApplication, NSAutoresizingMaskOptions, NSFont, NSImage,
    NSScrollView, NSTextView,
};
use objc2_foundation::{NSBundle, NSData, NSPoint, NSRect, NSSize, NSString};

const ICON: &[u8] = include_bytes!("../../../../assets/geomera.png");
const LICENSE: &str = include_str!("../../../../LICENSE");

pub(super) fn install_app_icon(app: &NSApplication) {
    if NSBundle::mainBundle()
        .objectForInfoDictionaryKey(&NSString::from_str("CFBundleIconFile"))
        .is_some()
    {
        return;
    }
    if let Some(icon) = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(ICON)) {
        // Keep the full bitmap representation while bounding AppKit's backing cache.
        icon.setSize(NSSize::new(256.0, 256.0));
        // SAFETY: The PNG was decoded as an NSImage and AppKit retains it.
        unsafe { app.setApplicationIconImage(Some(&icon)) };
    }
}

impl Editor {
    pub(super) fn show_about(&self) {
        let alert = NSAlert::new(main_thread());
        alert
            .window()
            .setTitle(&NSString::from_str("About Geomera"));
        alert.setMessageText(&NSString::from_str("Geomera"));
        alert.setInformativeText(&NSString::from_str(concat!(
            "Version ",
            env!("CARGO_PKG_VERSION"),
            "\n\nCreated by Hugo Sereno Ferreira\nLicensed under the Apache License, Version 2.0"
        )));
        alert.addButtonWithTitle(&NSString::from_str("OK"));
        alert.addButtonWithTitle(&NSString::from_str("View License…"));

        if self.run_dialog(|| alert.runModal()) == NSAlertSecondButtonReturn {
            self.run_dialog(show_license);
        }
    }
}

fn show_license() {
    let mtm = main_thread();
    let frame = NSRect::new(NSPoint::ZERO, NSSize::new(560.0, 300.0));
    let scroll = NSScrollView::initWithFrame(mtm.alloc(), frame);
    scroll.setHasVerticalScroller(true);
    let text_frame = NSRect::new(NSPoint::ZERO, scroll.contentSize());
    let text = NSTextView::initWithFrame(mtm.alloc(), text_frame);
    text.setEditable(false);
    text.setRichText(false);
    text.setVerticallyResizable(true);
    text.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
    text.setTextContainerInset(NSSize::new(8.0, 8.0));
    text.setString(&NSString::from_str(LICENSE));
    text.setFont(NSFont::userFixedPitchFontOfSize(11.0).as_deref());
    scroll.setDocumentView(Some(&text));

    let alert = NSAlert::new(mtm);
    alert
        .window()
        .setTitle(&NSString::from_str("Geomera License"));
    alert.setMessageText(&NSString::from_str("Apache License 2.0"));
    alert.setAccessoryView(Some(&scroll));
    alert.addButtonWithTitle(&NSString::from_str("Close"));
    alert.runModal();
}
