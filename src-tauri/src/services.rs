// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! Finder's right-click "Squeeze with ..." item: a macOS Service (Info.plist `NSServices`) and
//! the object that receives the files.

use objc2::rc::Retained;
use objc2::runtime::AnyClass;
use objc2::{AllocAnyThread, ClassType, DefinedClass, MainThreadMarker, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSPasteboard, NSUpdateDynamicServices};
use objc2_foundation::{NSArray, NSObject, NSString, NSURL};
use std::path::PathBuf;

type Receive = Box<dyn Fn(Vec<PathBuf>) + Send + Sync>;

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and the class has no Drop.
    #[unsafe(super(NSObject))]
    #[name = "PdfServiceProvider"]
    #[ivars = Receive]
    pub struct Provider;

    impl Provider {
        // The selector is Info.plist's NSMessage plus AppKit's two fixed parts.
        #[unsafe(method(squeezePdfs:userData:error:))]
        fn squeeze(&self, pasteboard: &NSPasteboard, _data: Option<&NSString>, _error: *mut *mut NSString) {
            let files = files_on(pasteboard);
            if !files.is_empty() {
                (self.ivars())(files);
            }
        }
    }
);

impl Provider {
    pub fn new(receive: impl Fn(Vec<PathBuf>) + Send + Sync + 'static) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Box::new(receive) as Receive);
        // SAFETY: NSObject's init.
        unsafe { msg_send![super(this), init] }
    }
}

/// The PDF files a pasteboard names.
fn files_on(pasteboard: &NSPasteboard) -> Vec<PathBuf> {
    let classes: Retained<NSArray<AnyClass>> = NSArray::from_slice(&[NSURL::class()]);
    // SAFETY: NSURL reads itself from a pasteboard.
    let Some(objects) = (unsafe { pasteboard.readObjectsForClasses_options(&classes, None) }) else { return Vec::new() };
    objects
        .into_iter()
        .filter_map(|o| o.downcast::<NSURL>().ok())
        .filter_map(|u| u.to_file_path())
        .filter(|p| crate::is_pdf(p))
        .collect()
}

pub fn register(receive: impl Fn(Vec<PathBuf>) + Send + Sync + 'static) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let provider = Provider::new(receive);
    // SAFETY: the provider answers the selector Info.plist names; it lives as long as the app.
    unsafe {
        NSApplication::sharedApplication(mtm).setServicesProvider(Some(&provider));
        NSUpdateDynamicServices();
    }
    std::mem::forget(provider);
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2::runtime::ProtocolObject;
    use std::sync::{Arc, Mutex};

    #[test]
    fn the_service_reads_several_pdfs_from_its_pasteboard() {
        let got = Arc::new(Mutex::new(Vec::new()));
        let seen = got.clone();
        let provider = Provider::new(move |f| seen.lock().unwrap().extend(f));
        let board = NSPasteboard::pasteboardWithUniqueName();
        board.clearContents();
        let urls: Vec<_> = ["/tmp/a b.pdf", "/tmp/c.PDF", "/tmp/not.txt"]
            .iter()
            .map(|p| ProtocolObject::from_retained(NSURL::fileURLWithPath(&NSString::from_str(p))))
            .collect();
        assert!(board.writeObjects(&NSArray::from_retained_slice(&urls)));
        let error: *mut *mut NSString = std::ptr::null_mut();
        // SAFETY: the method's own signature.
        let _: () = unsafe { msg_send![&*provider, squeezePdfs: &*board, userData: None::<&NSString>, error: error] };
        assert_eq!(*got.lock().unwrap(), [PathBuf::from("/tmp/a b.pdf"), PathBuf::from("/tmp/c.PDF")]);
        let _: () = unsafe { msg_send![&*board, releaseGlobally] };
    }
}
