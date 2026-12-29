//! Kirinki-Global. Cada worker mantém os pesos vivos e serializa o acesso ao seu decoder.
use crate::engine::{Shared, lock};
use crate::i18n as t;
use crate::models::KIRINKI;
use sha2::{Digest, Sha256};
use std::ffi::{CStr, CString, c_char, c_void};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::{
    Arc, Weak,
    mpsc::{self, Receiver, Sender},
};

mod processor;
pub use processor::{Processor, Status, apple_available};
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod apple;
mod stream;
pub(crate) use stream::Stream;

const LEN: usize = 138_551_104;
const SHA: &str = "d306e155b15787e1377e360eee16c978c4688ed9dd666cf6cd9229a87d32049e";

pub(crate) fn unpack(from: &Path, to: &Path) -> io::Result<()> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(from)?)?;
    let mut entry = zip.by_name("kirinki-global-v1.kbin")?;
    if entry.size() != LEN as u64 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut file = io::BufWriter::new(std::fs::File::create(to)?);
    if io::copy(&mut entry, &mut file)? != LEN as u64 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    file.flush()?;
    file.get_ref().sync_all()?;
    if crate::models::hash(to)? != SHA {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

unsafe extern "C" {
    fn ditto_kirinki_open(data: *const u8, bytes: usize, threads: i32) -> *mut c_void;
    fn ditto_kirinki_hear(model: *mut c_void, pcm: *const f32, len: usize, lang: *const c_char, gpu: bool) -> *const c_char;
    fn ditto_gpu_open(model: *mut c_void) -> *const c_char;
    fn ditto_gpu_close(model: *mut c_void);
    fn ditto_gpu_used(model: *mut c_void) -> bool;
    fn ditto_kirinki_close(model: *mut c_void);
}

struct Model {
    handle: std::ptr::NonNull<c_void>,
    weights: Arc<Vec<u8>>,
    gpu: bool,
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    apple: Option<apple::CoreMl>,
}

impl Model {
    fn open(path: &Path) -> Option<Self> {
        if !crate::fix::able() {
            return None;
        }
        let mut weights = Vec::with_capacity(LEN + 1);
        std::fs::File::open(path).ok()?.take(LEN as u64 + 1).read_to_end(&mut weights).ok()?;
        if weights.len() != LEN || format!("{:x}", Sha256::digest(&weights)) != SHA {
            return None;
        }
        Self::from_weights(Arc::new(weights))
    }

    fn from_weights(weights: Arc<Vec<u8>>) -> Option<Self> {
        let threads = if cfg!(target_arch = "aarch64") {
            0 // O SDK escolhe os núcleos de desempenho.
        } else {
            std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 8)) as i32
        };
        // O SDK empresta a memória imutável até close. O Vec nunca muda de tamanho.
        let raw = unsafe { ditto_kirinki_open(weights.as_ptr(), weights.len(), threads) };
        Some(Self {
            handle: std::ptr::NonNull::new(raw)?,
            weights,
            gpu: false,
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            apple: None,
        })
    }

    fn hear(&mut self, pcm: &[f32], lang: &str) -> Option<String> {
        let text = self.run(pcm, lang);
        if self.gpu && (text.is_none() || !unsafe { ditto_gpu_used(self.handle.as_ptr()) }) {
            self.gpu = false;
            unsafe { ditto_gpu_close(self.handle.as_ptr()) };
            return self.run(pcm, lang).filter(|s| !s.is_empty());
        }
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        if text.is_none() && self.apple.take().is_some() {
            return self.run(pcm, lang).filter(|s| !s.is_empty());
        }
        text.filter(|s| !s.is_empty())
    }

    // Empty transcripts are valid for the synthetic benchmark signal.
    fn run(&mut self, pcm: &[f32], lang: &str) -> Option<String> {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        if let Some(core) = &mut self.apple {
            return core.run(pcm, lang);
        }
        let lang = CString::new(lang).ok()?;
        // A resposta pertence ao decoder até a próxima chamada. Copiamos ainda no worker.
        unsafe {
            let text = ditto_kirinki_hear(self.handle.as_ptr(), pcm.as_ptr(), pcm.len(), lang.as_ptr(), self.gpu);
            if text.is_null() {
                return None;
            }
            let s = CStr::from_ptr(text).to_str().ok()?.trim();
            Some(s.to_owned())
        }
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        // Este é o único dono do handle. Os pesos ainda estão vivos.
        unsafe { ditto_kirinki_close(self.handle.as_ptr()) }
    }
}

struct Request {
    pcm: Weak<Vec<f32>>,
    lang: String,
    answer: Sender<Option<String>>,
}

#[derive(Clone)]
pub(crate) struct Client(Arc<Sender<Request>>);

impl Client {
    fn request(&self, pcm: &Arc<Vec<f32>>, lang: &str) -> Receiver<Option<String>> {
        let (answer, rx) = mpsc::channel();
        let _ = self.0.send(Request { pcm: Arc::downgrade(pcm), lang: lang.into(), answer });
        rx
    }
}

/// Uma gravação que já começou conserva seu cliente até terminar.
pub fn select(view: Shared, on: bool, wake: impl Fn() + Send + 'static) {
    let (tx, rx) = mpsc::channel::<Request>();
    let client = Client(Arc::new(tx));
    let id = Arc::downgrade(&client.0);
    let choice = {
        let mut v = lock(&view);
        v.settings.kirinki = on;
        v.kirinki = on.then_some(client);
        v.kirinki_loading = on;
        v.processing = Status::Cpu;
        v.settings.processor
    };
    if !on {
        return;
    }
    std::thread::spawn(move || {
        let model = KIRINKI.path().and_then(|p| Model::open(&p));
        {
            let mut v = lock(&view);
            if current(&v, &id) {
                v.kirinki_loading = false;
                if model.is_none() {
                    v.settings.kirinki = false;
                    v.kirinki = None;
                    v.say(t::KIRINKI_FAILED.get());
                } else if choice != Processor::Cpu {
                    v.processing = Status::Testing;
                }
            }
        }
        wake();
        let Some(mut model) = model else { return };
        // Keep the CPU available during driver startup, compilation and timing.
        if choice != Processor::Cpu && current(&lock(&view), &id) {
            let weights = model.weights.clone();
            std::thread::spawn(move || processor::prepare(view, id, choice, weights, wake));
        } else {
            drop(view);
        }
        serve(&mut model, rx, || {});
    });
}

type ClientId = Weak<Sender<Request>>;

fn current(view: &crate::engine::View, id: &ClientId) -> bool {
    view.kirinki.as_ref().is_some_and(|c| id.ptr_eq(&Arc::downgrade(&c.0)))
}

fn serve(model: &mut Model, rx: Receiver<Request>, fallback: impl Fn()) {
    for req in rx {
        if let Some(pcm) = req.pcm.upgrade() {
            let accelerated = model.accelerated();
            let _ = req.answer.send(model.hear(&pcm, &req.lang));
            if accelerated && !model.accelerated() {
                fallback();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        engine,
        live::{Live, Open},
    };

    #[test]
    fn rejects_incomplete_weights_before_opening_the_decoder() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        assert!(Model::open(tmp.path()).is_none());
    }

    #[test]
    fn cancelled_requests_release_the_audio() {
        let (tx, rx) = mpsc::channel();
        let client = Client(Arc::new(tx));
        let pcm = Arc::new(vec![0.; 512]);
        let _answer = client.request(&pcm, "pt");
        drop(pcm);
        assert!(rx.recv().unwrap().pcm.upgrade().is_none());
    }

    #[test]
    fn switching_recognizers_keeps_the_correction_preference() {
        let mut settings = engine::Settings::default();
        assert!(!settings.kirinki);
        settings.kirinki = true;
        settings.fixer = "parakeet-ptbr".into();
        let view = Arc::new(std::sync::Mutex::new(engine::View::new(settings, vec![])));
        select(view.clone(), false, || {});
        let v = lock(&view);
        assert!(!v.settings.kirinki);
        assert_eq!(v.settings.fixer, "parakeet-ptbr");
        assert!(crate::models::Kind::find(KIRINKI.key).is_none());
    }

    #[test]
    fn silence_never_schedules_recognition() {
        let (tx, rx) = mpsc::channel();
        let client = Client(Arc::new(tx));
        let tiny = engine::load_models().unwrap();
        let mut live = Live::recognizer(&tiny, "pt", 16000, 0., true, Some(client)).unwrap();
        live.push_16k(&vec![0.; 32000]);
        assert!(live.finish().is_empty());
        assert!(rx.try_recv().is_err());
    }

    // Local smoke test with the official archive and public FLEURS pt_br test
    // 10103427908302527934.wav converted to mono 16 kHz, little-endian f32.
    #[test]
    #[ignore = "requires DITTO_KIRINKI_TEST with model.zip and audio.pcm"]
    fn portable_model_transcribes_live_and_file() {
        let root = std::path::PathBuf::from(std::env::var_os("DITTO_KIRINKI_TEST").unwrap());
        let archive = root.join("model.zip");
        assert_eq!(crate::models::hash(&archive).unwrap(), KIRINKI.sha);
        let tmp = tempfile::tempdir().unwrap();
        let model = tmp.path().join(KIRINKI.filename());
        unpack(&archive, &model).unwrap();
        let pcm: Vec<f32> = std::fs::read(root.join("audio.pcm"))
            .unwrap()
            .chunks_exact(4)
            .map(|s| f32::from_le_bytes(s.try_into().unwrap()))
            .collect();
        let tiny = engine::load_models().unwrap();
        let (tx, rx) = mpsc::channel();
        let client = Client(Arc::new(tx));
        let worker = std::thread::spawn(move || serve(&mut Model::open(&model).unwrap(), rx, || {}));
        let mut live = Live::recognizer(&tiny, "pt", 16000, 2., true, Some(client.clone())).unwrap();
        live.push_16k(&pcm[..48000]);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(15);
        while live.open.open.is_empty() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(30));
            live.push_16k(&[]);
        }
        assert!(live.open.open.to_lowercase().contains("romantismo"), "{:?}", live.open.open);
        live.push_16k(&pcm[48000..]);
        let spoken = live.finish();
        assert!(spoken.iter().all(|s| s.mic && s.at >= 2.0));
        let mut file = Stream::new(client, &tiny, "pt", 0., false, false).unwrap();
        let mut imported = Vec::new();
        for x in pcm.chunks(16000) {
            file.push(x, &mut imported, &mut Open::default());
        }
        file.finish(&mut imported);
        assert!(imported.iter().all(|s| !s.mic));
        for output in [spoken, imported] {
            let text = output.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ");
            println!("{text}");
            assert_eq!(text.matches("Goethe").count(), 1);
            assert!(text.contains("Schlegel"));
        }
        worker.join().unwrap();

        // A stopped worker must recover the same utterance without inserting it twice.
        let (tx, rx) = mpsc::channel();
        drop(rx);
        let mut backup = Live::recognizer(&tiny, "pt", 16000, 0., true, Some(Client(Arc::new(tx)))).unwrap();
        backup.push_16k(&pcm);
        let fallback = backup.finish().into_iter().map(|s| s.text).collect::<Vec<_>>().join(" ");
        assert_eq!(fallback.to_lowercase().matches("romantismo").count(), 1);
    }
}
