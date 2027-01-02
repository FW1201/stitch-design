//! The menu bar of a Mac. Every entry ends in the same commands as the buttons in the window.
use super::mac_open::{Id, ObjcBool, Sel, objc_getClass, objc_msgSend, sel_registerName};
use super::*;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    ptr::null_mut,
    sync::{Mutex, OnceLock},
};

static ASKED: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static UI: OnceLock<eg::Context> = OnceLock::new();

/// What was chosen since the last frame.
pub(super) fn take() -> Vec<usize> {
    ASKED
        .lock()
        .map(|mut v| std::mem::take(&mut *v))
        .unwrap_or_default()
}

unsafe extern "C" {
    fn objc_allocateClassPair(parent: Id, name: *const c_char, extra: usize) -> Id;
    fn objc_registerClassPair(class: Id);
    fn object_getClass(object: Id) -> Id;
    fn class_addMethod(class: Id, sel: Sel, imp: *const c_void, types: *const c_char) -> ObjcBool;
}
const COMMAND: usize = 1 << 20;
const OPTION: usize = 1 << 19;
const CONTROL: usize = 1 << 18;
const SHIFT: usize = 1 << 17;

/// Where an entry goes: to this program, or to AppKit by the name of its action.
enum Go {
    Here(usize),
    Cocoa(&'static CStr),
}
type Entry = (&'static str, &'static str, usize, Go);
const LINE: Entry = ("", "", 0, Go::Here(0));

fn here(name: &'static str, key: &'static str, mask: usize, act: usize) -> Entry {
    (name, key, mask, Go::Here(act))
}
fn cocoa(name: &'static str, key: &'static str, mask: usize, action: &'static CStr) -> Entry {
    (name, key, mask, Go::Cocoa(action))
}
fn bar() -> Vec<(&'static str, Vec<Entry>)> {
    let mut file: Vec<_> = FILE_MENU
        .iter()
        .map(|&(name, key, act)| here(name, key, COMMAND, act))
        .collect();
    file.extend([
        LINE,
        here("列印繡花樣張…", "P", COMMAND, PRINT),
        here("關閉", "W", COMMAND, CLOSE),
    ]);
    vec![
        (
            "Stitch Design",
            vec![
                here("關於 Stitch Design", "", 0, ABOUT),
                LINE,
                cocoa("隱藏 Stitch Design", "H", COMMAND, c"hide:"),
                cocoa("隱藏其他", "H", COMMAND | OPTION, c"hideOtherApplications:"),
                cocoa("全部顯示", "", 0, c"unhideAllApplications:"),
                LINE,
                // The default entry would skip the question about unsaved work.
                here("結束 Stitch Design", "Q", COMMAND, CLOSE),
            ],
        ),
        ("檔案", file),
        (
            "編輯",
            vec![
                here("復原", "Z", COMMAND, UNDO),
                here("重做", "Z", COMMAND | SHIFT, REDO),
                LINE,
                cocoa("剪下", "X", COMMAND, c"cut:"),
                cocoa("複製", "C", COMMAND, c"copy:"),
                cocoa("貼上", "V", COMMAND, c"paste:"),
                cocoa("全選", "A", COMMAND, c"selectAll:"),
                LINE,
                here("群組", "G", COMMAND, GROUP),
                here("解散群組", "G", COMMAND | SHIFT, UNGROUP),
            ],
        ),
        (
            "顯示",
            vec![
                here("放大", "+", COMMAND, ZOOM_IN),
                here("縮小", "-", COMMAND, ZOOM_OUT),
                here("看全部", "0", COMMAND, FIT),
                LINE,
                here("格線", "", 0, GRID),
                here("移框路線", "", 0, JUMPS),
                here("專注畫布", "\u{f709}", 0, FOCUS),
                LINE,
                here("找功能…", "K", COMMAND, FIND),
                cocoa("進入全螢幕", "F", COMMAND | CONTROL, c"toggleFullScreen:"),
            ],
        ),
        (
            "視窗",
            vec![
                cocoa("縮到最小", "M", COMMAND, c"performMiniaturize:"),
                cocoa("縮放", "", 0, c"performZoom:"),
            ],
        ),
        (
            "說明",
            HELP_MENU
                .iter()
                .filter(|e| e.1 != ABOUT)
                .map(|&(name, act)| here(name, "", 0, act))
                .collect(),
        ),
    ]
}

fn ask(act: usize) {
    // A save panel runs its own loop. Nothing may be queued up behind it.
    let busy = unsafe {
        let app = send!(objc_getClass(c"NSApplication".as_ptr()), c"sharedApplication"; Id);
        !send!(app, c"modalWindow"; Id).is_null()
    };
    if busy {
        return;
    }
    if let Ok(mut v) = ASKED.lock()
        && v.len() < 16
    {
        v.push(act);
    }
    if let Some(ctx) = UI.get() {
        ctx.request_repaint();
    }
}
extern "C" fn chosen(_: Id, _: Sel, item: Id) {
    let _ = std::panic::catch_unwind(|| ask(unsafe { send!(item, c"tag"; isize) } as usize));
}
macro_rules! edit {
    ($($name:ident => $act:expr),*) => {
        $(extern "C" fn $name(_: Id, _: Sel, _: Id) {
            let _ = std::panic::catch_unwind(|| ask($act));
        })*
    };
}
edit!(cut => CUT, copy => COPY, paste => PASTE, every => ALL);

unsafe fn text(s: &str) -> Id {
    let s = CString::new(s).unwrap_or_default();
    unsafe {
        send!(objc_getClass(c"NSString".as_ptr()), c"stringWithUTF8String:", *const c_char => s.as_ptr(); Id)
    }
}
unsafe fn menu(name: &str) -> Id {
    unsafe {
        let m = send!(objc_getClass(c"NSMenu".as_ptr()), c"alloc"; Id);
        send!(m, c"initWithTitle:", Id => text(name); Id)
    }
}
/// Builds the whole bar. `target` receives the entries of this program.
unsafe fn build(target: Id) -> Id {
    unsafe {
        let class = objc_getClass(c"NSMenuItem".as_ptr());
        let root = menu("");
        for (title, entries) in bar() {
            let sub = menu(title);
            for (name, key, mask, go) in entries {
                if name.is_empty() {
                    let line = send!(class, c"separatorItem"; Id);
                    send!(sub, c"addItem:", Id => line; ());
                    continue;
                }
                let action = match &go {
                    Go::Here(_) => c"stitchMenu:",
                    Go::Cocoa(action) => action,
                };
                let item = send!(class, c"alloc"; Id);
                let item = send!(item, c"initWithTitle:action:keyEquivalent:",
                    Id => text(name), Sel => sel_registerName(action.as_ptr()),
                    Id => text(&key.to_lowercase()); Id);
                send!(item, c"setKeyEquivalentModifierMask:", usize => mask; ());
                if let Go::Here(act) = go {
                    send!(item, c"setTag:", isize => act as isize; ());
                    send!(item, c"setTarget:", Id => target; ());
                }
                send!(sub, c"addItem:", Id => item; ());
                send!(item, c"release"; ());
            }
            let holder = send!(class, c"alloc"; Id);
            let holder = send!(holder, c"initWithTitle:action:keyEquivalent:",
                Id => text(title), Sel => std::ptr::null(), Id => text(""); Id);
            send!(holder, c"setSubmenu:", Id => sub; ());
            send!(root, c"addItem:", Id => holder; ());
            send!(holder, c"release"; ());
            send!(sub, c"release"; ());
        }
        root
    }
}
/// Called once on the main thread, after the window exists.
pub(super) fn install(ctx: &eg::Context) {
    if UI.set(ctx.clone()).is_err() {
        return;
    }
    unsafe {
        let pool = send!(objc_getClass(c"NSAutoreleasePool".as_ptr()), c"new"; Id);
        let app = send!(objc_getClass(c"NSApplication".as_ptr()), c"sharedApplication"; Id);
        let class = objc_allocateClassPair(
            objc_getClass(c"NSObject".as_ptr()),
            c"StitchDesignMenuTarget".as_ptr(),
            0,
        );
        if !class.is_null() {
            let add = |class, name: &CStr, imp| {
                class_addMethod(
                    class,
                    sel_registerName(name.as_ptr()),
                    imp,
                    c"v@:@".as_ptr(),
                )
            };
            add(class, c"stitchMenu:", chosen as *const c_void);
            objc_registerClassPair(class);
            // The entries do not retain their target. It lives as long as the program.
            let target = send!(class, c"new"; Id);
            // A text box in a save panel answers these itself. Otherwise they arrive here.
            // The application itself refuses entries it does not know, its delegate does not.
            let last = object_getClass(send!(app, c"delegate"; Id));
            for (name, imp) in [
                (c"cut:", cut as *const c_void),
                (c"copy:", copy as *const c_void),
                (c"paste:", paste as *const c_void),
                (c"selectAll:", every as *const c_void),
            ] {
                add(last, name, imp);
            }
            // Dictation and emoji have no use on a canvas and only lengthen the menu.
            let prefs =
                send!(objc_getClass(c"NSUserDefaults".as_ptr()), c"standardUserDefaults"; Id);
            let yes = send!(objc_getClass(c"NSNumber".as_ptr()), c"numberWithBool:", ObjcBool => true as ObjcBool; Id);
            let off = send!(objc_getClass(c"NSMutableDictionary".as_ptr()), c"dictionary"; Id);
            for key in [
                "NSDisabledDictationMenuItem",
                "NSDisabledCharacterPaletteMenuItem",
            ] {
                send!(off, c"setObject:forKey:", Id => yes, Id => text(key); ());
            }
            send!(prefs, c"registerDefaults:", Id => off; ());
            let root = build(target);
            send!(app, c"setMainMenu:", Id => root; ());
            let sub =
                |i: isize| send!(send!(root, c"itemAtIndex:", isize => i; Id), c"submenu"; Id);
            send!(app, c"setWindowsMenu:", Id => sub(4); ());
            send!(app, c"setHelpMenu:", Id => sub(5); ());
            send!(root, c"release"; ());
        }
        send!(pool, c"drain"; ());
    }
}
impl Studio {
    /// Turns what was chosen in the menu bar into the keys and commands of the window.
    pub(super) fn menu_input(&mut self, ctx: &eg::Context, raw: &mut RawInput) {
        self.nav.asked = 0;
        for act in take() {
            let (key, shift) = match act {
                UNDO => (Key::Z, false),
                REDO => (Key::Z, true),
                ALL => (Key::A, false),
                CUT | COPY | PASTE => {
                    ctx.send_viewport_cmd(match act {
                        CUT => ViewportCommand::RequestCut,
                        COPY => ViewportCommand::RequestCopy,
                        _ => ViewportCommand::RequestPaste,
                    });
                    continue;
                }
                CLOSE => {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                    continue;
                }
                _ => {
                    self.nav.asked = act;
                    continue;
                }
            };
            let modifiers = Modifiers {
                shift,
                mac_cmd: true,
                command: true,
                ..Default::default()
            };
            raw.modifiers = modifiers;
            for pressed in [true, false] {
                raw.events.push(Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                });
            }
        }
    }
}

/// Lists the live menu bar and presses one entry, by its title or by its keys ("cmd+n").
#[cfg(debug_assertions)]
pub(super) fn check(name: &str) {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct At(f64, f64);
    unsafe {
        let app = send!(objc_getClass(c"NSApplication".as_ptr()), c"sharedApplication"; Id);
        let root = send!(app, c"mainMenu"; Id);
        let read = |s: Id| {
            let p = send!(s, c"UTF8String"; *const c_char);
            CStr::from_ptr(p).to_string_lossy().into_owned()
        };
        if let Some(key) = name.strip_prefix("cmd+") {
            let event = send!(objc_getClass(c"NSEvent".as_ptr()),
                c"keyEventWithType:location:modifierFlags:timestamp:windowNumber:context:characters:charactersIgnoringModifiers:isARepeat:keyCode:",
                usize => 10, At => At(0., 0.), usize => COMMAND, f64 => 0., isize => 0,
                Id => null_mut(), Id => text(key), Id => text(key), ObjcBool => false as ObjcBool,
                u16 => 0; Id);
            let hit = send!(root, c"performKeyEquivalent:", Id => event; ObjcBool) as u8;
            eprintln!("menu key {name} {hit}");
            return;
        }
        for i in 0..send!(root, c"numberOfItems"; isize) {
            let sub = send!(send!(root, c"itemAtIndex:", isize => i; Id), c"submenu"; Id);
            send!(sub, c"update"; ());
            for j in 0..send!(sub, c"numberOfItems"; isize) {
                let item = send!(sub, c"itemAtIndex:", isize => j; Id);
                let title = read(send!(item, c"title"; Id));
                let on = send!(item, c"isEnabled"; ObjcBool) as u8;
                let key = read(send!(item, c"keyEquivalent"; Id));
                if name == "list" && !title.is_empty() {
                    eprintln!("menu {i} {title} [{key}] {on}");
                }
                if title == name {
                    send!(sub, c"performActionForItemAtIndex:", isize => j; ());
                    eprintln!("menu pressed {name}");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_entry_has_its_own_keys_and_a_known_command() {
        let mut keys = vec![];
        for (_, entries) in bar() {
            for (name, key, mask, go) in entries {
                if name.is_empty() {
                    continue;
                }
                if let Go::Here(act) = go {
                    assert!(act != 0, "{name}");
                }
                if !key.is_empty() {
                    assert!(!keys.contains(&(key, mask)), "{name} repeats {key}");
                    keys.push((key, mask));
                }
            }
        }
    }
    #[test]
    fn commands_reach_the_window_as_keys_or_requests() {
        let ctx = eg::Context::default();
        let mut a = Studio::new();
        let mut raw = RawInput::default();
        ASKED.lock().unwrap().extend([REDO, FIT]);
        a.menu_input(&ctx, &mut raw);
        assert_eq!(a.nav.asked, FIT);
        assert!(matches!(
            raw.events[0],
            Event::Key { key: Key::Z, pressed: true, modifiers, .. } if modifiers.shift && modifiers.command
        ));
        // A command waits for one frame only, it must not fire after a dialog closes.
        a.menu_input(&ctx, &mut raw);
        assert_eq!(a.nav.asked, 0);
    }
}
