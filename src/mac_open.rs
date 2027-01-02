//! Finder document events. Leave winit's application delegate in control of the window.

use eframe::egui::Context;
use std::{
    collections::VecDeque,
    ffi::{CStr, OsStr, c_char, c_void},
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    sync::{Mutex, Once, OnceLock},
};

const LIMIT: usize = 32;
static FILES: Mutex<VecDeque<PathBuf>> = Mutex::new(VecDeque::new());
static UI: OnceLock<Context> = OnceLock::new();

/// Cold launches may receive the event before the renderer exists.
pub(super) fn bind(ctx: &Context) {
    let _ = UI.set(ctx.clone());
}

pub(super) fn take() -> Option<PathBuf> {
    FILES.lock().ok()?.pop_front()
}

// Use the Cocoa API without changing the Objective-C dependencies used by eframe.
pub(super) type Id = *mut c_void;
pub(super) type Sel = *const c_void;
#[cfg(target_arch = "aarch64")]
pub(super) type ObjcBool = bool;
#[cfg(not(target_arch = "aarch64"))]
pub(super) type ObjcBool = i8;

#[link(name = "objc")]
unsafe extern "C" {
    pub(super) fn objc_getClass(name: *const c_char) -> Id;
    fn objc_allocateClassPair(parent: Id, name: *const c_char, extra: usize) -> Id;
    fn objc_registerClassPair(class: Id);
    fn objc_disposeClassPair(class: Id);
    fn class_addMethod(class: Id, sel: Sel, imp: *const c_void, types: *const c_char) -> ObjcBool;
    pub(super) fn sel_registerName(name: *const c_char) -> Sel;
    pub(super) fn objc_msgSend();
}
#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    static NSApplicationWillFinishLaunchingNotification: Id;
}

// objc_msgSend takes the exact ABI of the invoked method (not a variadic call on arm64).
// Each use states its argument and result types from the Foundation headers.
macro_rules! send {
    ($target:expr, $name:literal $(, $ty:ty => $arg:expr)* ; $out:ty) => {{
        let method = std::mem::transmute::<
            unsafe extern "C" fn(),
            unsafe extern "C" fn(Id, Sel, $($ty),*) -> $out,
        >(objc_msgSend);
        method($target, sel_registerName($name.as_ptr()), $($arg),*)
    }};
}

/// Read the direct object's one-based descriptor list. Cocoa resolves aliases and
/// escapes. Copy the path while the autoreleased NSURL is still alive.
unsafe fn paths(list: Id) -> Vec<PathBuf> {
    let mut pending = Vec::new();
    unsafe {
        let n = send!(list, c"numberOfItems"; isize);
        for i in 1..=n.min(LIMIT as isize) {
            let item = send!(list, c"descriptorAtIndex:", isize => i; Id);
            let url = send!(item, c"fileURLValue"; Id);
            if send!(url, c"isFileURL"; ObjcBool) as u8 == 0 {
                continue;
            }
            let bytes = send!(url, c"fileSystemRepresentation"; *const c_char);
            if bytes.is_null() {
                continue;
            }
            let path = PathBuf::from(OsStr::from_bytes(CStr::from_ptr(bytes).to_bytes()));
            if path.is_absolute()
                && path.extension().is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("stitch") || ext.eq_ignore_ascii_case("stitchtemplate")
                })
                && !pending.contains(&path)
            {
                pending.push(path);
            }
        }
    }
    pending
}

const OPEN: &CStr = c"openDocuments:withReplyEvent:";
const LAUNCH: &CStr = c"launch:";

extern "C" fn documents(_: Id, _: Sel, event: Id, _: Id) {
    // The app owns project validation and unsaved work checks. Never mutate Studio
    // from a nested native event loop, e.g. while a save panel is still visible.
    let _ = std::panic::catch_unwind(|| {
        let pending = unsafe {
            let list = send!(event, c"paramDescriptorForKeyword:", u32 => u32::from_be_bytes(*b"----"); Id);
            paths(list)
        };
        if pending.is_empty() {
            return;
        }
        if let Ok(mut files) = FILES.lock() {
            for p in pending {
                if files.len() < LIMIT && !files.contains(&p) {
                    files.push_back(p);
                }
            }
        }
        if let Some(ctx) = UI.get() {
            ctx.request_repaint();
        }
    });
}

extern "C" fn launch(observer: Id, _: Sel, _: Id) {
    // AppKit has installed its defaults and has yet to dispatch the launch event.
    // Replace only kCoreEventClass/kAEOpenDocuments, preserving winit's delegate.
    unsafe {
        let manager =
            send!(objc_getClass(c"NSAppleEventManager".as_ptr()), c"sharedAppleEventManager"; Id);
        send!(manager, c"setEventHandler:andSelector:forEventClass:andEventID:",
              Id => observer, Sel => sel_registerName(OPEN.as_ptr()),
              u32 => u32::from_be_bytes(*b"aevt"), u32 => u32::from_be_bytes(*b"odoc"); ());
    }
}

/// Called on the main thread before eframe constructs NSApplication.
pub(super) fn install() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let class = objc_allocateClassPair(
            objc_getClass(c"NSObject".as_ptr()),
            c"StitchDesignDocumentObserver".as_ptr(),
            0,
        );
        if class.is_null() {
            return;
        }
        for (selector, imp, types) in [
            (LAUNCH, launch as *const c_void, c"v@:@"),
            (OPEN, documents as *const c_void, c"v@:@@"),
        ] {
            if class_addMethod(
                class,
                sel_registerName(selector.as_ptr()),
                imp,
                types.as_ptr(),
            ) as u8
                == 0
            {
                objc_disposeClassPair(class);
                return;
            }
        }
        objc_registerClassPair(class);
        let pool = send!(objc_getClass(c"NSAutoreleasePool".as_ptr()), c"new"; Id);
        // The notification center does not retain this observer. Keep the +new
        // reference for the whole process, including subsequent Finder opens.
        let observer = send!(class, c"new"; Id);
        let center = send!(objc_getClass(c"NSNotificationCenter".as_ptr()), c"defaultCenter"; Id);
        send!(center, c"addObserver:selector:name:object:",
              Id => observer, Sel => sel_registerName(LAUNCH.as_ptr()),
              Id => NSApplicationWillFinishLaunchingNotification, Id => std::ptr::null_mut(); ());
        send!(pool, c"drain"; ());
    });
}

#[cfg(test)]
#[test]
fn cocoa_open_documents_copies_paths_and_filters_other_types() {
    // Real Foundation descriptors, no NSApplication, Finder or file accesses.
    unsafe {
        let pool = send!(objc_getClass(c"NSAutoreleasePool".as_ptr()), c"new"; Id);
        let class = objc_getClass(c"NSAppleEventDescriptor".as_ptr());
        let list = send!(class, c"listDescriptor"; Id);
        for name in [
            c"/tmp/藍 色 #1%.STITCH",
            c"/tmp/藍 色 #1%.STITCH",
            c"/tmp/other.dst",
            c"/tmp/sample.stitchtemplate",
        ] {
            let path = send!(objc_getClass(c"NSString".as_ptr()), c"stringWithUTF8String:", *const c_char => name.as_ptr(); Id);
            let url = send!(objc_getClass(c"NSURL".as_ptr()), c"fileURLWithPath:isDirectory:", Id => path, ObjcBool => false as ObjcBool; Id);
            let item = send!(class, c"descriptorWithFileURL:", Id => url; Id);
            send!(list, c"insertDescriptor:atIndex:", Id => item, isize => 0; ());
        }
        let null = std::ptr::null_mut();
        let event = send!(class, c"appleEventWithEventClass:eventID:targetDescriptor:returnID:transactionID:",
                          u32 => u32::from_be_bytes(*b"aevt"), u32 => u32::from_be_bytes(*b"odoc"),
                          Id => null, i16 => -1, i32 => 0; Id);
        send!(event, c"setParamDescriptor:forKeyword:", Id => list, u32 => u32::from_be_bytes(*b"----"); ());
        documents(null, null, event, null);
        send!(pool, c"drain"; ());
    }
    assert_eq!(take(), Some("/tmp/藍 色 #1%.STITCH".into()));
    assert_eq!(take(), Some("/tmp/sample.stitchtemplate".into()));
    assert_eq!(take(), None);
}
