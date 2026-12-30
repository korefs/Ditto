//! Desktop services shared by the Unix builds. The audio engine and overlay are
//! the same as on Windows. Only the OS-facing input and storage APIs differ.
use crate::i18n as t;
use crate::library::When;
use chrono::{Datelike, Local, Timelike};
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use std::path::{Path, PathBuf};
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, AtomicIsize, Ordering},
};

pub const ID: &str = crate::profile::CURRENT.id();
pub const MINIMIZED: &str = "--minimizado";
pub const SIZE: [f32; 2] = [1080., 700.];
pub const LEAST: [f32; 2] = [720., 460.];

pub fn data_dir() -> PathBuf {
    #[cfg(feature = "teste")]
    if let Some(path) = std::env::var_os("DITADOS_DIR") {
        return path.into();
    }
    base_dir().join(ID)
}

pub fn shared_dir() -> PathBuf {
    base_dir().join(crate::profile::Profile::Stable.id())
}

pub struct ShortcutLease {
    _lock: std::fs::File,
}

impl ShortcutLease {
    pub fn acquire() -> Option<Self> {
        let dir = shared_dir();
        std::fs::create_dir_all(&dir).ok()?;
        let file = std::fs::File::options().create(true).write(true).truncate(false)
            .open(dir.join("shortcuts.lock")).ok()?;
        file.try_lock().ok()?;
        Some(Self { _lock: file })
    }
}

fn base_dir() -> PathBuf {
    let home = std::env::home_dir().expect("home directory");
    #[cfg(target_os = "macos")]
    let base = home.join("Library/Application Support");
    #[cfg(target_os = "linux")]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"));
    base
}

pub fn only_instance(_: &str) -> bool {
    static LOCK: OnceLock<std::fs::File> = OnceLock::new();
    let dir = data_dir();
    let Ok(file) = std::fs::create_dir_all(&dir).and_then(|_| {
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("instance.lock"))
    }) else {
        return true;
    };
    if matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock)) {
        return false;
    }
    LOCK.set(file).is_ok()
}

pub fn now() -> When {
    let t = Local::now();
    When([
        t.year() as u16,
        t.month() as u16,
        t.day() as u16,
        t.hour() as u16,
        t.minute() as u16,
        t.second() as u16,
    ])
}

pub fn trash(paths: &[PathBuf]) -> bool {
    trash::delete_all(paths).is_ok()
}

pub fn show_in_folder(path: &Path) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
    #[cfg(target_os = "linux")]
    if let Some(parent) = path.parent() {
        let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
    }
}

static MAIN: AtomicIsize = AtomicIsize::new(0);
pub fn set_main_window(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let id = match cc.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xlib(w)) => w.window as isize,
        Ok(RawWindowHandle::Xcb(w)) => w.window.get() as isize,
        Ok(RawWindowHandle::AppKit(_)) => std::process::id() as isize,
        _ => 0,
    };
    MAIN.store(id, Ordering::Relaxed);
}

#[cfg(target_os = "linux")]
pub fn x11_window() -> bool {
    MAIN.load(Ordering::Relaxed) != 0
}

pub fn can_type(target: isize) -> bool {
    let main = MAIN.load(Ordering::Relaxed);
    main != 0 && target > 1 && target != main
}

pub static SENDING: AtomicBool = AtomicBool::new(false);

pub fn type_keys(back: usize, add: &str) -> Result<(), &'static str> {
    // Never leave a clipboard copy of the transcript.
    let fail = t::TYPE_ACCESS.get();
    // Only the setup screen should ask for access, never a chunk of live text.
    let settings = Settings {
        #[cfg(target_os = "macos")]
        open_prompt_to_get_permissions: false,
        ..Settings::default()
    };
    let mut input = Enigo::new(&settings).map_err(|_| fail)?;
    SENDING.store(true, Ordering::SeqCst);
    let result = (|| {
        for _ in 0..back {
            input.key(Key::Backspace, Direction::Click)?;
        }
        if !add.is_empty() {
            input.text(add)?;
            // Enigo 0.6 posts Unicode as a key-down with virtual key 0, without a key-up.
            #[cfg(target_os = "macos")]
            input.raw(0, Direction::Release)?;
        }
        Ok::<_, enigo::InputError>(())
    })();
    // Enigo waits for pending macOS key events in Drop. Keep them marked as ours
    // until then, so the shortcut watcher doesn't report an edit between chunks.
    #[cfg(target_os = "macos")]
    drop(input);
    SENDING.store(false, Ordering::SeqCst);
    result.map_err(|_| fail)
}

pub use input::{front, keys_held};
#[cfg(target_os = "linux")]
pub use input::{alt_keys, any_key, translation_chord};
#[cfg(target_os = "macos")]
pub(crate) use input::OptionKeys;

#[cfg(target_os = "linux")]
mod input {
    use std::sync::OnceLock;
    use x11rb::{connection::Connection, protocol::xproto::ConnectionExt, rust_connection::RustConnection};
    struct X11 {
        connection: RustConnection,
        alt: usize,
        meta: Option<usize>,
    }
    fn display() -> Option<&'static X11> {
        static CONNECTION: OnceLock<Option<X11>> = OnceLock::new();
        CONNECTION
            .get_or_init(|| {
                let (connection, _) = x11rb::connect(None).ok()?;
                let info = connection.setup();
                let start = info.min_keycode;
                let map = connection
                    .get_keyboard_mapping(start, info.max_keycode - start + 1)
                    .ok()?
                    .reply()
                    .ok()?;
                let alt = start as usize
                    + map
                        .keysyms
                        .chunks(map.keysyms_per_keycode as usize)
                        .position(|keys| keys[0] == 0xffe9)?; // XK_Alt_L
                let meta = map.keysyms.chunks(map.keysyms_per_keycode as usize)
                    .position(|keys| keys[0] == 0xffeb).map(|i| start as usize + i); // XK_Super_L
                Some(X11 { connection, alt, meta })
            })
            .as_ref()
    }
    pub fn front() -> isize {
        display()
            .and_then(|x| Some(x.connection.get_input_focus().ok()?.reply().ok()?.focus as isize))
            .unwrap_or(0)
    }
    pub fn alt_keys() -> (bool, bool) {
        let Some(x) = display() else { return (false, false) };
        let Some(mut bits) = x.connection.query_keymap().ok().and_then(|c| c.reply().ok()).map(|r| r.keys) else {
            return (false, false);
        };
        let mask = 1 << (x.alt % 8);
        let alt = bits[x.alt / 8] & mask != 0;
        bits[x.alt / 8] &= !mask;
        (alt, bits.iter().any(|&b| b != 0))
    }
    pub fn translation_chord() -> bool {
        let Some(x) = display() else { return false };
        let Some(meta) = x.meta else { return false };
        let Some(mut bits) = x.connection.query_keymap().ok().and_then(|c| c.reply().ok()).map(|r| r.keys) else { return false };
        if bits[meta / 8] & (1 << (meta % 8)) == 0 { return false }
        for k in [meta, x.alt] { bits[k / 8] &= !(1 << (k % 8)); }
        bits.iter().all(|&b| b == 0)
    }
    pub fn any_key() -> bool {
        alt_keys().1
    }
    pub fn keys_held() -> bool {
        let (alt, other) = alt_keys();
        alt || other
    }
}

#[cfg(target_os = "macos")]
mod input {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceKeyState(state: i32, code: u16) -> bool;
        fn CGEventSourceCounterForEventType(state: i32, event_type: u32) -> u32;
        fn CGEventSourceFlagsState(state: i32) -> u64;
    }
    pub fn front() -> isize {
        objc2::rc::autoreleasepool(|_| {
            objc2_app_kit::NSWorkspace::sharedWorkspace()
                .frontmostApplication()
                .map_or(0, |app| app.processIdentifier() as isize)
        })
    }
    const HID: i32 = 1;
    const KEY_DOWN: u32 = 10;
    const LEFT_OPTION: u16 = 58;
    const LEFT_COMMAND: u16 = 55;
    const SHIFT: u64 = 0x0002_0000;
    const CONTROL: u64 = 0x0004_0000;
    const OPTION: u64 = 0x0008_0000;
    const COMMAND: u64 = 0x0010_0000;
    const FUNCTION: u64 = 0x0080_0000;
    const LEFT_OPTION_FLAG: u64 = 0x20;
    const RIGHT_OPTION_FLAG: u64 = 0x40;
    const LEFT_COMMAND_FLAG: u64 = 0x08;
    const RIGHT_COMMAND_FLAG: u64 = 0x10;

    // The combined session can retain a synthetic key-down after text insertion.
    // Count physical key presses instead. Modifiers generate flags-changed events,
    // so holding Option alone never advances this counter.
    #[derive(Default)]
    pub(crate) struct OptionKeys {
        presses: Option<u32>,
    }

    impl OptionKeys {
        pub(crate) fn poll(&mut self) -> (bool, bool, bool) {
            // SAFETY: CoreGraphics only receives scalar arguments.
            unsafe {
                let flags = CGEventSourceFlagsState(HID);
                self.update(
                    CGEventSourceCounterForEventType(HID, KEY_DOWN),
                    flags,
                    CGEventSourceKeyState(HID, LEFT_OPTION),
                    CGEventSourceKeyState(HID, LEFT_COMMAND),
                )
            }
        }

        pub(crate) fn update(&mut self, count: u32, flags: u64, option: bool, command: bool) -> (bool, bool, bool) {
            let pressed = self.presses.replace(count).is_some_and(|previous| previous != count);
            let left = option || flags & (OPTION | LEFT_OPTION_FLAG) == (OPTION | LEFT_OPTION_FLAG);
            let translate = command || flags & (COMMAND | LEFT_COMMAND_FLAG) == (COMMAND | LEFT_COMMAND_FLAG);
            let extra = pressed || flags & (SHIFT | CONTROL | FUNCTION | RIGHT_OPTION_FLAG | RIGHT_COMMAND_FLAG) != 0;
            let other = extra || translate || flags & COMMAND != 0 || (!left && flags & OPTION != 0);
            (left, other, left && translate && !extra)
        }
    }

    pub fn keys_held() -> bool {
        // Wait for all session modifiers to clear before typing in another app.
        unsafe { CGEventSourceFlagsState(0) & (SHIFT | CONTROL | OPTION | COMMAND) != 0 }
    }

    #[test]
    fn only_new_physical_presses_spoil_option() {
        let mut keys = OptionKeys::default();
        assert_eq!(keys.update(23, 0, false, false), (false, false, false));
        let left = OPTION | LEFT_OPTION_FLAG;
        assert_eq!(keys.update(23, left, false, false), (true, false, false));
        assert_eq!(keys.update(23, left, true, false), (true, false, false));
        assert_eq!(keys.update(24, left, true, false), (true, true, false));
        assert_eq!(keys.update(24, 0, false, false), (false, false, false));
        assert_eq!(keys.update(24, left, true, false), (true, false, false));
        assert_eq!(keys.update(24, OPTION | RIGHT_OPTION_FLAG, false, false), (false, true, false));
        assert_eq!(keys.update(24, left | SHIFT, true, false), (true, true, false));
        assert_eq!(keys.update(24, left | CONTROL, true, false), (true, true, false));
        assert_eq!(keys.update(24, left | COMMAND | RIGHT_COMMAND_FLAG, true, false), (true, true, false));
        assert_eq!(keys.update(24, left | COMMAND | LEFT_COMMAND_FLAG, true, true), (true, true, true));
        assert_eq!(keys.update(25, left | COMMAND | LEFT_COMMAND_FLAG, true, true), (true, true, false));
    }
}
