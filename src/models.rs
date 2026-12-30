//! Os modelos opcionais: quais existem, onde ficam e como baixar. Eles não vão dentro do programa porque são grandes.
use crate::i18n as t;
use crate::engine::{Settings, Shared, lock};
use crate::win;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Duration;

pub struct Kind {
    pub key: &'static str,
    pub name: &'static str,
    pub about: t::Label,
    pub(crate) url: &'static str, // presa a uma versão: o dono trocar o arquivo não muda o que se baixa
    pub bytes: u64,
    pub(crate) sha: &'static str,
    pub(crate) recipe: Option<&'static [u8]>, // o que falta para o motor conseguir abrir
}

pub static KIRINKI: Kind = Kind {
    key: "kirinki-global",
    name: "Kirinki-Global",
    about: t::KIRINKI_DESC,
    url: "https://huggingface.co/FeanorLabs/Kirinki-Global/resolve/89ee3f888432076d31830bc5373405cdd62b317a/portable/kirinki-global-v1.zip",
    bytes: 133_233_274,
    sha: "ac0e9efac7337aac28cd6973a9b3bb8741a36a7e578417e9153ed451063d39e9",
    recipe: None,
};

pub static COREML: Kind = Kind {
    key: "kirinki-coreml",
    name: "Core ML",
    about: t::COREML_ABOUT,
    url: "https://huggingface.co/FeanorLabs/Kirinki-Global/resolve/89ee3f888432076d31830bc5373405cdd62b317a/coreml/kirinki-global-v1-badcb260076e723a.zip",
    bytes: 135_108_008,
    sha: "badcb260076e723a58c4e72f22c154459ff66406c8f55ce33a70bf4373e16b75",
    recipe: None,
};

pub static KINDS: [Kind; 3] = [
    Kind {
        key: "cohere-nano",
        name: "Cohere Nano",
        about: t::COHERE_DESC,
        url: "https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf/resolve/e964315c3683c5c767418452ccce0819f455ac11/cohere-transcribe-2.0-nano-Q8_0.gguf",
        bytes: 527_797_280,
        sha: "2afb16bce03e75f2c25aefc3dbc0eaba8734a98a6ddb3bba50147d6b6fcbcd89",
        recipe: None,
    },
    Kind {
        key: "parakeet-ptbr",
        name: "Parakeet PT-BR",
        about: t::PT_DESC,
        url: "https://huggingface.co/luizhrocha/parakeet-tdt-0.6b-v3-ptBR-gguf/resolve/056f1fb9fadc94fd152735192d80e0d55ade3a30/ptbr-plus-q8_0.gguf",
        bytes: 940_663_808,
        sha: "5a6993e4e023d608abd2eff8b2b87797e2d151e5bd836b546db4e04741ccdf4d",
        recipe: Some(include_bytes!("../assets/parakeet-ptbr.recipe")),
    },
    Kind {
        key: "parakeet-v3",
        name: "Parakeet v3",
        about: t::V3_DESC,
        url: "https://huggingface.co/handy-computer/parakeet-tdt-0.6b-v3-gguf/resolve/d8d8c32cb2017c57e5307767343e97870f8a7f53/parakeet-tdt-0.6b-v3-Q8_0.gguf",
        bytes: 739_508_576,
        sha: "5859f77944efcd8eafa23a6350731960b2b55b2203df51f319665c807d802cc7",
        recipe: None,
    },
];

/// Escolhas que não são um modelo da lista.
pub const NONE: &str = "nenhum";
pub const FILE: &str = "arquivo";

fn dir() -> PathBuf {
    if cfg!(feature = "teste") && let Some(d) = std::env::var_os("DITADOS_DIR") {
        return PathBuf::from(d).join("models");
    }
    #[cfg(unix)]
    return win::shared_dir().join("models");
    #[cfg(windows)]
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(crate::profile::Profile::Stable.id()).join("models")
}

impl Kind {
    pub fn filename(&self) -> String {
        let ext = if self.key.starts_with("opus-") {
            match self.key {
                "opus-en-pt" => "bin", "opus-config" | "opus-vocab" => "json", "opus-spm" => "spm", _ => "zip",
            }
        } else if self.key == KIRINKI.key { "kbin" } else if self.key == COREML.key { "zip" } else { "gguf" };
        format!("{}.{ext}", self.key)
    }

    /// Inclui apenas modelos de correção. O Kirinki é um reconhecedor independente.
    pub fn find(key: &str) -> Option<&'static Kind> {
        KINDS.iter().find(|k| k.key == key)
    }

    /// O arquivo, se já está no PC: numa pasta "models" ao lado do programa, ou onde o Ditto baixa.
    /// Até a 0.9.0 as duas pastas se chamavam "modelos", e quem já tem um modelo lá não precisa baixar de novo.
    pub fn path(&self) -> Option<PathBuf> {
        let file = self.filename();
        let near = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("models")));
        if cfg!(feature = "teste") {
            return within(&dir(), &file);
        }
        let portable = (crate::profile::CURRENT == crate::profile::Profile::Dev)
            .then(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("app/models"));
        near.into_iter().chain([dir()]).chain(portable).find_map(|d| within(&d, &file))
    }
}

fn within(models: &Path, file: &str) -> Option<PathBuf> {
    [models.join(file), models.with_file_name("modelos").join(file)].into_iter().find(|p| p.is_file())
}

/// O modelo que vai corrigir, se a pessoa quer um e ele está no PC.
pub fn chosen(s: &Settings) -> Option<PathBuf> {
    match s.fixer.as_str() {
        FILE => s.fixer_file.clone().filter(|p| p.is_file()),
        key => Kind::find(key)?.path(),
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Stage {
    Getting(f32),
    Checking,
    Failed(String),
}

/// O que está sendo baixado. Só um de cada vez.
#[derive(Clone)]
pub struct Fetch {
    pub key: &'static str,
    pub stage: Stage,
    pub stop: Arc<AtomicBool>,
}

static ONE: Mutex<()> = Mutex::new(()); // quem foi cancelado ainda leva um instante para largar o arquivo

/// Baixa em segundo plano e, no fim, passa a usar.
pub fn fetch(kind: &'static Kind, view: Shared, wake: impl Fn() + Send + Sync + 'static) {
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut v = lock(&view);
        if v.fetch.as_ref().is_some_and(|f| !matches!(f.stage, Stage::Failed(_))) {
            return;
        }
        v.fetch = Some(Fetch { key: kind.key, stage: Stage::Getting(0.0), stop: stop.clone() });
    }
    std::thread::spawn(move || {
        let tell = |stage: Stage| {
            // só mexe no aviso que é deste download
            if let Some(f) = &mut lock(&view).fetch && Arc::ptr_eq(&f.stop, &stop) {
                f.stage = stage;
            }
            wake();
        };
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        match get(kind, &dir(), &stop, &tell) {
            Ok(()) => {
                let mut v = lock(&view);
                if !v.fetch.as_ref().is_some_and(|f| Arc::ptr_eq(&f.stop, &stop)) {
                    return;
                }
                v.fetch = None;
                if crate::translate::find(kind.key).is_some() {
                    drop(v);
                    wake();
                    return;
                }
                if kind.key == KIRINKI.key || kind.key == COREML.key {
                    let activate = kind.key == KIRINKI.key || v.settings.kirinki;
                    drop(v);
                    wake();
                    if activate {
                        crate::kirinki::select(view, true, wake);
                    }
                    return;
                }
                v.settings.fixer = kind.key.into();
                let path = chosen(&v.settings);
                drop(v);
                crate::fix::open(path);
                wake();
            }
            Err(_) if stop.load(Relaxed) => wake(), // quem cancelou já tirou o aviso
            Err(e) => tell(Stage::Failed(e)),
        }
    });
}

#[cfg(windows)]
fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1e9).replace('.', ",")
}

fn get(kind: &Kind, dir: &Path, stop: &AtomicBool, tell: &(dyn Fn(Stage) + Sync)) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| t::fmt!("Não consegui criar a pasta dos modelos: {e}", "Could not create the model folder: {e}", "No se pudo crear la carpeta de modelos: {e}", "无法创建模型文件夹：{e}"))?;
    let lease = OpenOptions::new().write(true).create(true).truncate(false)
        .open(dir.join(format!("{}.lock", kind.key))).map_err(|e| e.to_string())?;
    lease.try_lock().map_err(|_| t::MODEL_BUSY.get().to_owned())?;
    for part in crate::translate::extras(kind) {
        if stop.load(Relaxed) { return Err(String::new()); }
        get(part, dir, stop, &|_| {})?;
        if stop.load(Relaxed) { return Err(String::new()); }
    }
    let part = dir.join(format!("{}.downloading", kind.key));
    let ready = dir.join(kind.filename());
    if ready.is_file() { return Ok(()); }
    let len = || fs::metadata(&part).map_or(0, |m| m.len());
    if len() > kind.bytes {
        let _ = fs::remove_file(&part);
    }
    // com receita, por um instante existem dois
    #[cfg(windows)]
    let need = kind.bytes - len() + if kind.recipe.is_some() || kind.key == KIRINKI.key { kind.bytes } else { 0 } + 300_000_000;
    #[cfg(windows)]
    if let Some(free) = win::free_space(dir) && free < need {
        return Err(t::fmt!("Falta espaço no disco: precisa de {} livres", "Not enough space. Free up {}.", "No hay espacio suficiente. Libera {}.", "磁盘空间不足。需要 {} 可用空间。", gb(need)));
    }
    let mut tries = 0;
    while len() < kind.bytes {
        let had = len();
        tell(Stage::Getting(had as f32 / kind.bytes as f32));
        let r = stream(kind, &part, had, stop, tell);
        if stop.load(Relaxed) {
            let _ = fs::remove_file(&part);
            return Err(String::new());
        }
        if let Err(e) = r {
            return Err(t::fmt!("Não consegui gravar o modelo: {e}", "Could not write the model: {e}", "No se pudo escribir el modelo: {e}", "无法写入模型：{e}"));
        }
        // a internet caiu no meio: continua de onde parou
        tries = if len() > had { 0 } else { tries + 1 };
        if len() < kind.bytes {
            if tries == 3 {
                return Err(t::NETWORK_ERROR.get().into());
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }
    tell(Stage::Checking);
    if hash(&part).map_err(|e| t::fmt!("Não consegui ler o modelo: {e}", "Could not read the model: {e}", "No se pudo leer el modelo: {e}", "无法读取模型：{e}"))? != kind.sha {
        let _ = fs::remove_file(&part);
        return Err(t::CORRUPT_MODEL.get().into());
    }
    if kind.recipe.is_some() || kind.key == KIRINKI.key {
        let new = dir.join(format!("{}.building", kind.key));
        let result = match kind.recipe {
            Some(recipe) => build(recipe, &part, &new),
            None => crate::kirinki::unpack(&part, &new),
        };
        if let Err(e) = result {
            let _ = fs::remove_file(&new);
            return Err(t::fmt!("Não consegui preparar o modelo: {e}", "Could not prepare the model: {e}", "No se pudo preparar el modelo: {e}", "无法准备模型：{e}"));
        }
        let _ = fs::remove_file(&part);
        fs::rename(&new, &ready)
    } else {
        fs::rename(&part, &ready)
    }
    .map_err(|e| t::fmt!("Não consegui guardar o modelo: {e}", "Could not save the model: {e}", "No se pudo guardar el modelo: {e}", "无法保存模型：{e}"))
}

/// O curl que já vem no Windows. O que ele manda passa por aqui: se o Ditto fechar, ele para sozinho.
fn stream(kind: &Kind, part: &Path, had: u64, stop: &AtomicBool, tell: &(dyn Fn(Stage) + Sync)) -> std::io::Result<()> {
    #[cfg(windows)]
    const NO_WINDOW: u32 = 0x0800_0000;
    #[cfg(windows)]
    let curl = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32").join("curl.exe");
    #[cfg(unix)]
    let curl = "curl";
    let mut cmd = Command::new(curl);
    #[cfg(windows)]
    cmd.creation_flags(NO_WINDOW);
    cmd.args(["-q", "-fsSL", "--connect-timeout", "20", "--speed-limit", "1000", "--speed-time", "45", "-C", &had.to_string()]);
    // nos testes, um servidor neste PC
    let test = if cfg!(feature = "teste") { std::env::var("DITADO_BAIXAR").ok() } else { None };
    match test {
        Some(base) => cmd.arg(format!("{base}/{}", kind.key)),
        None => cmd.args(["--proto", "=https", "--proto-redir", "=https", kind.url]),
    };
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let mut from = child.stdout.take().unwrap();
    let mut to = OpenOptions::new().create(true).append(true).open(part)?;
    let (got, over) = (AtomicU64::new(had), AtomicBool::new(false));
    let r = std::thread::scope(|s| {
        let copy = s.spawn(|| -> std::io::Result<()> {
            let mut buf = vec![0; 1 << 18];
            let r = loop {
                let n = match from.read(&mut buf) {
                    Ok(0) | Err(_) => break Ok(()),
                    Ok(n) => n,
                };
                if let Err(e) = to.write_all(&buf[..n]) {
                    break Err(e);
                }
                if got.fetch_add(n as u64, Relaxed) + n as u64 > kind.bytes {
                    break Ok(()); // não é o arquivo esperado: a conferência recusa
                }
            };
            over.store(true, Relaxed);
            r
        });
        while !over.load(Relaxed) {
            if stop.load(Relaxed) {
                let _ = child.kill(); // também acorda quem está lendo
            }
            tell(Stage::Getting(got.load(Relaxed) as f32 / kind.bytes as f32));
            std::thread::sleep(Duration::from_millis(120));
        }
        copy.join().unwrap()
    });
    let _ = child.kill();
    let _ = child.wait();
    r
}

pub(crate) fn hash(p: &Path) -> std::io::Result<String> {
    let (mut f, mut h, mut buf) = (File::open(p)?, Sha256::new(), vec![0; 1 << 20]);
    loop {
        match f.read(&mut buf)? {
            0 => return Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect()),
            n => h.update(&buf[..n]),
        }
    }
}

/// O mesmo modelo, com o cabeçalho e a ordem que o motor entende. A receita vem de `tools/recipe.py`.
fn build(recipe: &[u8], from: &Path, to: &Path) -> std::io::Result<()> {
    let num = |at: usize, n: usize| recipe[at..at + n].iter().rev().fold(0u64, |a, b| a << 8 | *b as u64);
    let head = 4 + num(0, 4) as usize;
    let mut from = File::open(from)?;
    let mut to = BufWriter::with_capacity(1 << 20, File::create(to)?);
    to.write_all(&recipe[4..head])?;
    let mut read = |at: u64, len: u64| -> std::io::Result<Vec<u8>> {
        let mut b = vec![0; len as usize];
        from.seek(SeekFrom::Start(at))?;
        from.read_exact(&mut b)?;
        Ok(b)
    };
    for i in 0..num(head, 4) as usize {
        let p = head + 4 + 25 * i;
        let len = num(p + 17, 8);
        let mut a = read(num(p + 1, 8), len)?;
        if recipe[p] == 1 {
            let b = read(num(p + 9, 8), len)?;
            let f = |x: &[u8]| f32::from_le_bytes([x[0], x[1], x[2], x[3]]);
            a = a.chunks_exact(4).zip(b.chunks_exact(4)).flat_map(|(a, b)| (f(a) + f(b)).to_le_bytes()).collect();
        }
        a.resize(a.len().next_multiple_of(32), 0);
        to.write_all(&a)?;
    }
    to.into_inner().map_err(|e| e.into_error())?.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_downloads_do_not_touch_another_profiles_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let kind = &KINDS[0];
        let lock = File::create(dir.path().join(format!("{}.lock", kind.key))).unwrap();
        lock.try_lock().unwrap();
        let part = dir.path().join(format!("{}.downloading", kind.key));
        fs::write(&part, b"partial").unwrap();
        let stop = AtomicBool::new(true);
        assert_eq!(get(kind, dir.path(), &stop, &|_| {}), Err(t::MODEL_BUSY.get().into()));
        assert_eq!(fs::read(part).unwrap(), b"partial");
        drop(lock);
        fs::write(dir.path().join(format!("{}.gguf", kind.key)), b"installed").unwrap();
        assert!(get(kind, dir.path(), &stop, &|_| panic!()).is_ok());
    }

    #[test]
    fn cancelled_translation_does_not_start_another_file() {
        let dir = tempfile::tempdir().unwrap();
        let k = crate::translate::pair("en", "pt").unwrap();
        let stop = AtomicBool::new(true);
        assert!(get(k, dir.path(), &stop, &|_| panic!()).is_err());
        assert!(!dir.path().join(k.filename()).exists());
        for extra in crate::translate::extras(k) {
            assert!(!dir.path().join(format!("{}.lock", extra.key)).exists());
        }
    }

    #[test]
    fn acha_o_modelo_tambem_na_pasta_de_antes() {
        let d = std::env::temp_dir().join(format!("ditto-pastas-{}", std::process::id()));
        let (new, old) = (d.join("models"), d.join("modelos"));
        fs::create_dir_all(&new).unwrap();
        fs::create_dir_all(&old).unwrap();
        assert_eq!(within(&new, "a.gguf"), None);
        fs::write(old.join("a.gguf"), "x").unwrap();
        assert_eq!(within(&new, "a.gguf"), Some(old.join("a.gguf")));
        fs::write(new.join("a.gguf"), "x").unwrap();
        assert_eq!(within(&new, "a.gguf"), Some(new.join("a.gguf")));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_receita_copia_e_soma() {
        let d = std::env::temp_dir().join(format!("ditto-receita-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a"), d.join("b"));
        fs::write(&a, [1f32, 2.0, 10.0, 20.0].map(f32::to_le_bytes).concat()).unwrap();
        let mut r = [4u32.to_le_bytes().as_slice(), b"GGUF", &2u32.to_le_bytes()].concat();
        for (k, x, y, n) in [(0u8, 8u64, 0u64, 4u64), (1, 0, 8, 8)] {
            r.push(k);
            r.extend([x, y, n].map(u64::to_le_bytes).concat());
        }
        build(&r, &a, &b).unwrap();
        let out = fs::read(&b).unwrap();
        fs::remove_dir_all(&d).unwrap();
        assert_eq!(out.len(), 4 + 64);
        assert_eq!(&out[..8], [b"GGUF".as_slice(), &10f32.to_le_bytes()].concat());
        assert_eq!(&out[36..44], [11f32, 22.0].map(f32::to_le_bytes).concat());
    }

    #[test]
    fn a_receita_que_vai_no_programa_esta_inteira() {
        let r = KINDS[1].recipe.unwrap();
        let head = 4 + u32::from_le_bytes(r[..4].try_into().unwrap()) as usize;
        let n = u32::from_le_bytes(r[head..head + 4].try_into().unwrap()) as usize;
        assert_eq!(r.len(), head + 4 + 25 * n);
        assert_eq!(&r[4..8], b"GGUF");
    }
}
