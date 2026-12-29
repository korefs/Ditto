use super::*;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Processor {
    #[default]
    Auto,
    Cpu,
    Gpu,
    Neural,
}

impl Processor {
    pub fn parse(key: Option<&str>) -> Self {
        match key {
            Some("cpu") => Self::Cpu,
            Some("gpu") => Self::Gpu,
            Some("ane") if apple_available() => Self::Neural,
            _ => Self::Auto,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Cpu => "cpu",
            Self::Gpu => "gpu",
            Self::Neural => "ane",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Auto => t::PROCESS_AUTO.get(),
            Self::Cpu => "CPU",
            Self::Gpu => "GPU",
            Self::Neural => "Neural Engine",
        }
    }
}

pub fn apple_available() -> bool {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    return apple::available();
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    false
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Cpu,
    Testing,
    NoGpu,
    Cuda,
    DirectCompute,
    AppleGpu,
    Neural,
    Unavailable,
}

impl Status {
    pub(super) fn processor(self) -> Processor {
        match self {
            Self::Neural => Processor::Neural,
            Self::Cuda | Self::DirectCompute | Self::AppleGpu => Processor::Gpu,
            _ => Processor::Cpu,
        }
    }
}

impl Model {
    pub(super) fn accelerated(&self) -> bool {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        if self.apple.is_some() {
            return true;
        }
        self.gpu
    }

    pub(super) fn measure(&mut self, signal: &[f32]) -> Option<Duration> {
        // Warm the decoder, materialize device weights, then time a full window.
        self.run(signal, "en")?;
        let start = Instant::now();
        self.run(signal, "en")?;
        let elapsed = start.elapsed();
        Some(elapsed)
    }
}

pub(super) fn faster(candidate: Duration, best: Duration) -> bool {
    // Avoid occupying video memory for a difference within timing noise.
    candidate.as_secs_f64() < best.as_secs_f64() * 0.95
}

pub(super) fn signal() -> Vec<f32> {
    // Identical local stimulus on every backend, independent of microphone input.
    (0..48000).map(|i| {
        let t = i as f32 / 16000.;
        let phase = std::f32::consts::TAU * (130. * t + 9. * t * t);
        0.12 * (phase.sin() + 0.4 * (phase * 3.).sin()) * (t * 13.).sin().abs()
    }).collect()
}

pub(super) fn cache_key(device: &str) -> String {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let key = format!("v1/{SHA}/{}/{threads}/{device}", std::env::consts::ARCH);
    format!("{:x}", Sha256::digest(key.as_bytes()))
}

pub(super) fn cached(path: &Path, key: &str) -> Option<Processor> {
    let data = std::fs::read_to_string(path).ok()?;
    let (machine, device) = data.split_once(' ')?;
    let choice = Processor::parse(Some(device));
    (machine == key && choice != Processor::Auto).then_some(choice)
}

fn choose(
    model: &mut Model,
    choice: Processor,
    cache: &Path,
    valid: impl Fn() -> bool,
) -> Option<Status> {
    if choice == Processor::Cpu {
        return Some(Status::Cpu);
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if apple_available() {
        return apple::choose(model, choice, cache, valid);
    }
    let name = unsafe {
        let ptr = ditto_gpu_open(model.handle.as_ptr());
        if ptr.is_null() {
            return Some(if choice == Processor::Auto { Status::NoGpu } else { Status::Unavailable });
        }
        CStr::from_ptr(ptr).to_string_lossy().into_owned()
    };
    let gpu = if name.starts_with("CUDA ") { Status::Cuda } else { Status::DirectCompute };
    let key = cache_key(&name);
    let requested = if choice == Processor::Auto { cached(cache, &key) } else { Some(choice) };
    if requested == Some(Processor::Cpu) {
        return Some(Status::Cpu);
    }
    if !valid() {
        return None;
    }
    let signal = signal();
    let cpu = if requested.is_none() { Some(model.measure(&signal)?) } else { None };
    if !valid() {
        return None;
    }
    model.gpu = true;
    model.run(&signal, "en")?;
    if !unsafe { ditto_gpu_used(model.handle.as_ptr()) } {
        return None;
    }
    if let Some(cpu) = cpu {
        let start = Instant::now();
        model.run(&signal, "en")?;
        let elapsed = start.elapsed();
        if !unsafe { ditto_gpu_used(model.handle.as_ptr()) } || !valid() {
            return None;
        }
        let result = if faster(elapsed, cpu) { gpu } else { Status::Cpu };
        let _ = std::fs::write(cache, format!("{key} {}", result.processor().key()));
        return Some(result);
    }
    Some(gpu)
}

pub(super) fn prepare(
    view: Shared,
    id: ClientId,
    choice: Processor,
    weights: Arc<Vec<u8>>,
    wake: impl Fn(),
) {
    let cache = crate::win::data_dir().join("kirinki-benchmark");
    if let Some(dir) = cache.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let valid = || current(&lock(&view), &id);
    if !valid() {
        return;
    }
    let mut model = Model::from_weights(weights);
    let result = model.as_mut().and_then(|m| choose(m, choice, &cache, valid));
    let (tx, rx) = mpsc::channel();
    let client = Client(Arc::new(tx));
    let new_id = Arc::downgrade(&client.0);
    let selected = result.unwrap_or(if choice == Processor::Auto { Status::Cpu } else { Status::Unavailable });
    {
        let mut v = lock(&view);
        if !current(&v, &id) {
            return;
        }
        v.processing = selected;
        if selected.processor() != Processor::Cpu {
            v.kirinki = Some(client);
        }
    }
    wake();
    if selected.processor() == Processor::Cpu {
        return;
    }
    let weak = Arc::downgrade(&view);
    drop(view);
    if let Some(mut model) = model {
        serve(&mut model, rx, || {
            if let Some(view) = weak.upgrade() {
                let mut v = lock(&view);
                if current(&v, &new_id) {
                    v.processing = Status::Unavailable;
                    drop(v);
                    wake();
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_settings_default_to_auto_and_remember_explicit_cpu() {
        assert_eq!(Processor::parse(None), Processor::Auto);
        assert_eq!(Processor::parse(Some("???")), Processor::Auto);
        for p in [Processor::Auto, Processor::Cpu, Processor::Gpu] {
            assert_eq!(Processor::parse(Some(p.key())), p);
        }
    }

    #[test]
    fn auto_requires_a_measurable_win_and_a_matching_device() {
        let ms = Duration::from_millis;
        assert!(!faster(ms(99), ms(100)));
        assert!(faster(ms(80), ms(100)));
        let file = tempfile::NamedTempFile::new().unwrap();
        let key = cache_key("a");
        std::fs::write(file.path(), format!("{key} gpu")).unwrap();
        assert_eq!(cached(file.path(), &key), Some(Processor::Gpu));
        assert_eq!(cached(file.path(), &cache_key("b")), None);
        std::fs::write(file.path(), format!("{key} invalid")).unwrap();
        assert_eq!(cached(file.path(), &key), None);
    }

    #[test]
    #[ignore = "requires an accelerator and DITTO_KIRINKI_TEST with extracted weights and audio.pcm"]
    fn accelerated_portuguese() {
        let root = std::path::PathBuf::from(std::env::var_os("DITTO_KIRINKI_TEST").unwrap());
        let mut model = Model::open(&root.join("kirinki-global-v1.kbin")).unwrap();
        let pcm = std::fs::read(root.join("audio.pcm")).unwrap();
        let pcm = pcm.chunks_exact(4).map(|s| f32::from_le_bytes(s.try_into().unwrap())).collect::<Vec<_>>();
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("benchmark");
        let start = Instant::now();
        let reference = model.hear(&pcm, "pt").unwrap();
        println!("CPU {:?} {reference}", start.elapsed());
        let status = choose(&mut model, Processor::Auto, &cache, || true).unwrap();
        println!("Automatic {status:?}");
        assert!(cache.is_file());
        if status == Status::Cpu {
            model = Model::from_weights(model.weights.clone()).unwrap();
            choose(&mut model, Processor::Gpu, &cache, || true).unwrap();
        }
        let start = Instant::now();
        let transcript = model.hear(&pcm, "pt").unwrap();
        println!("Accelerated {:?} {transcript}", start.elapsed());
        assert!(model.accelerated());
        assert_eq!(reference, transcript);

        // Simulate the device disappearing. The current chunk must still use Kirinki.
        if model.gpu {
            unsafe { ditto_gpu_close(model.handle.as_ptr()) };
            assert_eq!(model.hear(&pcm, "pt").unwrap(), reference);
            assert!(!model.accelerated());
        }
    }
}
