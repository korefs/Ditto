//! Only built on Apple silicon. The official archive stays intact on disk.
//! Extract a verified copy into a private directory while Core ML uses it.
use super::processor::{cache_key, cached, faster, signal};
use super::*;
use crate::models::COREML;
use std::ptr::NonNull;
use std::rc::Rc;

unsafe extern "C" {
    fn ditto_coreml_available() -> i32;
    fn ditto_coreml_open(path: *const c_char, neural: i32) -> *mut c_void;
    fn ditto_coreml_hear(model: *mut c_void, pcm: *const f32, n: usize, lang: *const c_char) -> *mut c_char;
    fn ditto_coreml_close(model: *mut c_void);
}

pub(super) fn available() -> bool {
    unsafe { ditto_coreml_available() == 1 }
}

pub(super) struct CoreMl {
    handle: NonNull<c_void>,
    _files: Rc<tempfile::TempDir>,
}

impl CoreMl {
    fn open(files: &Rc<tempfile::TempDir>, device: Processor) -> Option<Self> {
        let path = CString::new(files.path().as_os_str().as_encoded_bytes()).ok()?;
        let raw = unsafe { ditto_coreml_open(path.as_ptr(), i32::from(device == Processor::Neural)) };
        Some(Self { handle: NonNull::new(raw)?, _files: files.clone() })
    }

    pub(super) fn run(&mut self, pcm: &[f32], lang: &str) -> Option<String> {
        let lang = CString::new(lang).ok()?;
        unsafe {
            let raw = ditto_coreml_hear(self.handle.as_ptr(), pcm.as_ptr(), pcm.len(), lang.as_ptr());
            let text = NonNull::new(raw)?;
            let result = CStr::from_ptr(text.as_ptr()).to_str().ok().map(|s| s.trim().to_owned());
            libc::free(raw.cast());
            result
        }
    }
}

impl Drop for CoreMl {
    fn drop(&mut self) {
        unsafe { ditto_coreml_close(self.handle.as_ptr()) }
    }
}

fn extract(path: &Path) -> Option<Rc<tempfile::TempDir>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(COREML.bytes + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 != COREML.bytes || format!("{:x}", Sha256::digest(&bytes)) != COREML.sha {
        return None;
    }
    let dir = tempfile::tempdir().ok()?;
    zip::ZipArchive::new(io::Cursor::new(bytes)).ok()?.extract(dir.path()).ok()?;
    Some(Rc::new(dir))
}

pub(super) fn choose(model: &mut Model, choice: Processor, cache: &Path, valid: impl Fn() -> bool) -> Option<Status> {
    let path = COREML.path()?;
    let machine = std::process::Command::new("/usr/sbin/sysctl")
        .args(["-n", "hw.model", "kern.osrelease"]).output().ok()?;
    let key = cache_key(&format!("{}-{}", COREML.sha, String::from_utf8_lossy(&machine.stdout)));
    let requested = if choice == Processor::Auto { cached(cache, &key) } else { Some(choice) };
    if requested == Some(Processor::Cpu) {
        return Some(Status::Cpu);
    }
    let dir = extract(&path)?;
    let sample = signal();
    if let Some(p) = requested {
        model.apple = Some(CoreMl::open(&dir, p)?);
        model.run(&sample, "en")?;
        return Some(if p == Processor::Neural { Status::Neural } else { Status::AppleGpu });
    }
    let mut best = model.measure(&sample)?;
    let mut winner = Status::Cpu;
    let mut chosen = None;
    let mut tested = false;
    for status in [Status::Neural, Status::AppleGpu] {
        if !valid() {
            return None;
        }
        let Some(core) = CoreMl::open(&dir, status.processor()) else { continue };
        model.apple = Some(core);
        let elapsed = model.measure(&sample);
        let candidate = model.apple.take();
        if let Some(elapsed) = elapsed {
            tested = true;
            if faster(elapsed, best) {
                best = elapsed;
                chosen = candidate;
                winner = status;
            }
        }
    }
    if tested && valid() {
        let _ = std::fs::write(cache, format!("{key} {}", winner.processor().key()));
    }
    model.apple = chosen;
    Some(winner)
}
