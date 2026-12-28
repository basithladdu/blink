//! The capture shortcuts: registering and naming them. The settings and welcome windows change
//! them; the tray releases them while one of those is open (`begin_shortcut_edit`).

use super::*;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Ctrl+Print Screen, ShareX's region-capture key. Bare Print Screen is the classic choice
/// (Greenshot, Lightshot), but since Windows 11 23H2 it opens the Snipping Tool by default and a
/// registered hotkey on it silently never fires; Ctrl+Print Screen always reaches us.
pub(crate) const DEFAULT_KEY: (u32, u32) = (MOD_CONTROL, VK_SNAPSHOT as u32);
pub(super) const MAIN_HOTKEY: i32 = 1;
/// Hotkey ids of the quick shortcuts.
pub(super) const COPY_HOTKEY: i32 = 10;
pub(super) const SAVE_HOTKEY: i32 = 11;

/// Win+Shift+S and Print Screen belong to Windows, so another app cannot register them. A
/// low-level keyboard hook catches just those two and presses F24 instead, which the tray has
/// registered: a real hotkey, so Windows lets the capture screen take the keyboard. Nothing in
/// Windows is changed. When Blink is off or closed, both keys open the Snipping Tool again.
const TAKEN_HOTKEYS: [(i32, u32); 2] = [(12, 0), (13, MOD_WIN | MOD_SHIFT)];
static TAKE_KEYS: AtomicBool = AtomicBool::new(false);

pub(super) fn take_keys(on: bool) {
    static HOOK: std::sync::Once = std::sync::Once::new();
    TAKE_KEYS.store(on, Ordering::Relaxed);
    if !on {
        return;
    }
    HOOK.call_once(|| {
        let tray = APP.with(|app| app.borrow().tray);
        for (id, mods) in TAKEN_HOTKEYS {
            unsafe { RegisterHotKey(tray, id, mods | MOD_NOREPEAT, VK_F24 as u32) };
        }
        // Its own thread: every key press on the PC waits for this hook, so it must never be
        // behind a capture that is being drawn.
        let _ = std::thread::Builder::new().name("keys".into()).spawn(|| unsafe {
            use windows_sys::Win32::System::Threading::*;
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
            if SetWindowsHookExW(WH_KEYBOARD_LL, Some(keys_hook), GetModuleHandleW(null()), 0).is_null() {
                crate::debug::mark("win.key_hook_failed");
                return;
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {}
        });
    });
}

/// Whether a hotkey stands for Win+Shift+S or Print Screen.
pub(super) fn is_taken(id: i32) -> bool {
    TAKEN_HOTKEYS.iter().any(|(taken, _)| *taken == id)
}

/// The settings or welcome window saved a change: the tray, another process, uses it at once.
pub(crate) fn tell_tray() {
    unsafe {
        let tray = FindWindowW(CLASS, w!("Blink"));
        if !tray.is_null() {
            PostMessageW(tray, SETTINGS_SAVED, 0, 0);
        }
    }
}

unsafe extern "system" fn keys_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    /// The key whose press was taken, so its repeats and release are taken too.
    static TAKEN: AtomicU32 = AtomicU32::new(0);
    const S: u32 = 0x53;
    const PRINT: u32 = VK_SNAPSHOT as u32;
    unsafe {
        let key = if code == HC_ACTION as i32 { (*(lp as *const KBDLLHOOKSTRUCT)).vkCode } else { 0 };
        if key == S || key == PRINT {
            let down = matches!(wp as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            if TAKEN.load(Ordering::Relaxed) == key {
                if !down {
                    TAKEN.store(0, Ordering::Relaxed);
                }
                return 1;
            }
            let held = |key: u16| GetAsyncKeyState(key as i32) < 0;
            let win = held(VK_LWIN) || held(VK_RWIN);
            let shift = held(VK_SHIFT);
            if down
                && TAKE_KEYS.load(Ordering::Relaxed)
                && !held(VK_CONTROL)
                && !held(VK_MENU)
                && win == (key == S)
                && shift == (key == S)
            {
                TAKEN.store(key, Ordering::Relaxed);
                let press = |flags| INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_F24, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
                };
                let keys = [press(0), press(KEYEVENTF_KEYUP)];
                SendInput(2, keys.as_ptr(), size_of::<INPUT>() as i32);
                return 1;
            }
        }
        CallNextHookEx(null_mut(), code, wp, lp)
    }
}

/// The capture a hotkey id starts.
pub(super) fn trigger_of(id: i32) -> settings::Trigger {
    match id {
        COPY_HOTKEY => settings::Trigger::Copy,
        SAVE_HOTKEY => settings::Trigger::Save,
        _ => settings::Trigger::Main,
    }
}

/// Registers the quick shortcuts the settings give a key of their own, replacing earlier
/// registrations. Returns why one couldn't be registered, if one couldn't.
fn register_quick(main: (u32, u32)) -> Option<String> {
    let (tray, mut saved) = APP.with(|app| {
        let app = app.borrow();
        (app.tray, app.capture_settings.clone())
    });
    saved.shortcut = Some(main);
    let mut problem = None;
    for (id, trigger, quick, name) in [
        (COPY_HOTKEY, settings::Trigger::Copy, saved.quick_copy, "quick-copy"),
        (SAVE_HOTKEY, settings::Trigger::Save, saved.quick_save, "quick-save"),
    ] {
        unsafe { UnregisterHotKey(tray, id) };
        if quick != settings::Quick::Own {
            continue;
        }
        let Some(keys) = crate::shortcuts::quick_accelerator(&saved, trigger) else { continue };
        let label = crate::shortcuts::hotkey_label(&keys);
        let registered = crate::shortcuts::to_virtual_key(&keys)
            .is_some_and(|(mods, key)| unsafe { RegisterHotKey(tray, id, mods | MOD_NOREPEAT, key) } != 0);
        if !registered {
            problem = Some(format!("The {name} shortcut {label} is taken by Windows or another app."));
        }
    }
    problem
}

/// Releases every shortcut on the first shortcut-editing window, so existing keys can be chosen.
/// Win+Shift+S and Print Screen stay: people try them while the welcome window is still open.
pub(super) fn begin_shortcut_edit() {
    let Some(tray) = APP.with(|app| {
        let mut app = app.borrow_mut();
        app.shortcut_windows += 1;
        (app.shortcut_windows == 1).then(|| {
            app.shortcut = None;
            app.tray
        })
    }) else {
        return;
    };
    unsafe {
        UnregisterHotKey(tray, MAIN_HOTKEY);
        UnregisterHotKey(tray, COPY_HOTKEY);
        UnregisterHotKey(tray, SAVE_HOTKEY);
    }
}

/// Takes the shortcuts back after the last shortcut-editing window closes, using the saved keys.
pub(super) fn end_shortcut_edit() {
    refresh_capture_settings();
    let last = APP.with(|app| {
        let mut app = app.borrow_mut();
        if app.shortcut_windows == 0 {
            return false;
        }
        app.shortcut_windows -= 1;
        app.shortcut_windows == 0
    });
    if !last {
        return;
    }
    let (key, takeover) = APP.with(|app| {
        let app = app.borrow();
        (app.capture_settings.shortcut.unwrap_or(DEFAULT_KEY), app.capture_settings.takeover)
    });
    take_keys(takeover);
    // `register` also registers the quick shortcuts, which derive from the main one.
    if !register(key) {
        // The default stands in until Settings gets a shortcut that works. Startup opens
        // Settings when the saved one is taken, so closing it without a fix ends up here too.
        let message = if key != DEFAULT_KEY && register(DEFAULT_KEY) {
            format!(
                "The capture shortcut {} is taken, so {} captures for now. Choose another in Settings.",
                shortcut_name(key),
                shortcut_name(DEFAULT_KEY)
            )
        } else {
            format!("The capture shortcut {} is taken. Choose another in Settings.", shortcut_name(key))
        };
        notify_error(&message);
    }
}

pub(super) fn register(key: (u32, u32)) -> bool {
    let tray = APP.with(|app| app.borrow().tray);
    if unsafe { RegisterHotKey(tray, MAIN_HOTKEY, key.0 | MOD_NOREPEAT, key.1) } == 0 {
        return false;
    }
    APP.with(|app| app.borrow_mut().shortcut = Some(key));
    // Derive quick shortcuts from the key that was just registered.
    if let Some(problem) = register_quick(key) {
        notify_error(&problem);
    }
    true
}

/// A shortcut as the tray menu shows it: modifiers in Windows' usual order, then the key.
pub(crate) fn shortcut_name((mods, key): (u32, u32)) -> String {
    let mut parts: Vec<String> = [
        (MOD_CONTROL, "Ctrl"),
        (MOD_ALT, "Alt"),
        (MOD_SHIFT, "Shift"),
        (MOD_WIN, "Win"),
    ]
    .into_iter()
    .filter(|(flag, _)| mods & flag != 0)
    .map(|(_, name)| name.to_owned())
    .collect();
    let scan = unsafe { MapVirtualKeyW(key, MAPVK_VK_TO_VSC_EX) };
    let mut name = [0u16; 40];
    let length = unsafe {
        GetKeyNameTextW(
            ((scan & 0xff) << 16 | u32::from(scan > 255) << 24) as i32,
            name.as_mut_ptr(),
            40,
        )
    };
    parts.push(if length > 0 {
        String::from_utf16_lossy(&name[..length as usize])
    } else if key == VK_SNAPSHOT as u32 {
        // GetKeyNameText has no name for Print Screen on some layouts.
        "Print Screen".to_owned()
    } else {
        format!("Key {key}")
    });
    parts.join("+")
}

thread_local! {
    /// The window procedure `forward_print_screen` replaced, and where it sends Print Screen.
    static PRINT_SCREEN: RefCell<Option<(isize, async_channel::Sender<gpui::Keystroke>)>> = const { RefCell::new(None) };
}

/// GPUI drops keys it has no name for, and Print Screen is one; Windows also sends it only as
/// a key-up. So the settings and welcome windows, whose shortcut fields must be able to record
/// it, call this once on their only window: it subclasses the window and dispatches each Print
/// Screen key-up, with the modifiers held, as a "printscreen" key-down that
/// `shortcuts::accelerator` understands.
pub(crate) fn forward_print_screen(window: &gpui::Window, cx: &gpui::App) {
    let (sender, receiver) = async_channel::unbounded();
    let hwnd = editor_hwnd(window);
    let previous = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, print_screen_procedure as *const () as isize) };
    PRINT_SCREEN.with(|slot| *slot.borrow_mut() = Some((previous, sender)));
    window
        .spawn(cx, async move |cx| {
            while let Ok(keystroke) = receiver.recv().await {
                let _ = cx.update(|window, cx| window.dispatch_keystroke(keystroke, cx));
            }
        })
        .detach();
}

unsafe extern "system" fn print_screen_procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let previous = PRINT_SCREEN.with(|slot| {
        let slot = slot.borrow();
        let (previous, sender) = slot.as_ref().expect("set before the window procedure is replaced");
        if matches!(msg, WM_KEYUP | WM_SYSKEYUP) && wp == VK_SNAPSHOT as usize {
            let modifiers = gpui::Modifiers {
                control: held(VK_CONTROL),
                alt: held(VK_MENU),
                shift: held(VK_SHIFT),
                platform: held(VK_LWIN) || held(VK_RWIN),
                function: false,
            };
            // An empty key_char: with none, GPUI would make the key's name the typed text, and
            // the settings window's command field would insert "printscreen".
            let key_char = Some(String::new());
            let _ = sender.try_send(gpui::Keystroke { modifiers, key: "printscreen".into(), key_char });
        }
        *previous
    });
    // WNDPROC is an optional function pointer, the same size as the isize GWLP_WNDPROC returned.
    unsafe { CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(previous), hwnd, msg, wp, lp) }
}
