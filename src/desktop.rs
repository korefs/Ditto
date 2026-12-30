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
    let mut input = Enigo::new(&Settings::default()).map_err(|_| fail)?;
    SENDING.store(true, Ordering::SeqCst);
    let result = (|| {
        for _ in 0..back {
            input.key(Key::Backspace, Direction::Click)?;
        }
        if !add.is_empty() {
            input.text(add)?;
        }
        Ok::<_, enigo::InputError>(())
    })();
    SENDING.store(false, Ordering::SeqCst);
    result.map_err(|_| fail)
}

pub use input::{alt_keys, any_key, front, keys_held, translation_chord};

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
        fn CGEventSourceFlagsState(state: i32) -> u64;
    }
    pub fn front() -> isize {
        objc2::rc::autoreleasepool(|_| {
            objc2_app_kit::NSWorkspace::sharedWorkspace()
                .frontmostApplication()
                .map_or(0, |app| app.processIdentifier() as isize)
        })
    }
    fn down(code: u16) -> bool {
        // SAFETY: These CoreGraphics queries take only scalar arguments.
        unsafe { CGEventSourceKeyState(0, code) }
    }
    pub fn alt_keys() -> (bool, bool) {
        let alt = down(58); // left Option
        (alt, alt && any_key())
    }
    pub fn translation_chord() -> bool {
        down(55) && !(0..128).any(|k| !matches!(k, 55 | 58) && down(k))
    }
    pub fn any_key() -> bool {
        (0..128).any(|k| k != 58 && down(k))
    }
    pub fn keys_held() -> bool {
        // SAFETY: combined session state, Shift / Control / Option / Command.
        unsafe { CGEventSourceFlagsState(0) & 0x001e0000 != 0 }
    }
}
