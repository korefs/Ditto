//! Local, directional OPUS-MT models. Only the selected direction stays in memory.
use crate::{
    i18n as t,
    models::{self, Kind},
};
use ct2rs_sys::{ComputeType, Config, Device, TranslationOptions, Translator};
use sentencepiece_rs::SentencePieceProcessor;
use std::{
    fs::File,
    io,
    path::Path,
    sync::mpsc::{self, Sender},
    time::Duration,
};

const fn pack(key: &'static str, url: &'static str, bytes: u64, sha: &'static str) -> Kind {
    Kind {
        key,
        name: "OPUS-MT",
        about: t::TRANSLATION,
        url,
        bytes,
        sha,
        recipe: None,
    }
}

macro_rules! big {
    ($key:literal, $file:literal, $size:literal, $sha:literal) => {
        pack($key, concat!("https://huggingface.co/crash-sv/scribe-translate-ct2/resolve/366ea5f4bd2bc417a7430006408a0c6cd72a9f91/opus-mt-tc-big-en-pt-ct2/", $file), $size, $sha)
    };
}

// The Brazilian Portuguese model is distributed as individual files. Fetch the weights last.
pub(crate) static EXTRAS: [Kind; 3] = [
    big!(
        "opus-config",
        "config.json",
        233,
        "72901fbd8abd89fb5cf4a388f26fc681f5c4c58a1e1a88b30b879f107270e7ee"
    ),
    big!(
        "opus-vocab",
        "shared_vocabulary.json",
        1063207,
        "c27223d6d29d670bfab4f6b7e073694ba1479ca9a3a9e723a5d0996989a84ff0"
    ),
    big!(
        "opus-spm",
        "source.spm",
        802741,
        "7a7fcf812cf03a5785daa35d4932bbbe69e7e605c0fe56fce5a3f731d6c355aa"
    ),
];
pub static PAIRS: [(&str, &str, Kind); 6] = [
    (
        "pt",
        "en",
        pack(
            "opus-pt-en",
            "https://argos-net.com/v1/translate-pt_en-1_9.argosmodel",
            69447231,
            "ae76df6f650895c16f2b582065014fab496755ca846ecb19fae81d51f332a38e",
        ),
    ),
    (
        "en",
        "pt",
        big!(
            "opus-en-pt",
            "model.bin",
            235625373,
            "5c2b607d9f0c00e935a00a497aa4c523225288697fbca57ddb7f9ee96fe80006"
        ),
    ),
    (
        "es",
        "en",
        pack(
            "opus-es-en",
            "https://argos-net.com/v1/translate-es_en-1_0.argosmodel",
            87381097,
            "1b963aa0e0cb6e5ce874f0aa1a1949a19bc4d762e833532239a8834340f6b378",
        ),
    ),
    (
        "en",
        "es",
        pack(
            "opus-en-es",
            "https://argos-net.com/v1/translate-en_es-1_0.argosmodel",
            87503191,
            "d698d0ef87ad70d5d184b7fa6965905bf4368f09a2bb9ffb165a79bac96af0c4",
        ),
    ),
    (
        "it",
        "en",
        pack(
            "opus-it-en",
            "https://argos-net.com/v1/translate-it_en-1_0.argosmodel",
            87190224,
            "d2dd23b8b702f612b8127f07c7a0391f5f2a8b93344e6ddc9dd93c81824e85cb",
        ),
    ),
    (
        "en",
        "it",
        pack(
            "opus-en-it",
            "https://argos-net.com/v1/translate-en_it-1_0.argosmodel",
            87660780,
            "dde2180001a47904ecbbd688a41e35db8a040e4fd5b52e4f29b4bb499516ab32",
        ),
    ),
];

pub fn find(key: &str) -> Option<&'static Kind> {
    PAIRS.iter().find(|(_, _, k)| k.key == key).map(|p| &p.2)
}

pub fn pair(from: &str, to: &str) -> Option<&'static Kind> {
    PAIRS
        .iter()
        .find(|(a, b, _)| *a == from && *b == to)
        .map(|p| &p.2)
}

pub fn extras(k: &Kind) -> &'static [Kind] {
    if k.key == "opus-en-pt" { &EXTRAS } else { &[] }
}

pub fn installed(k: &Kind) -> bool {
    k.path().is_some() && extras(k).iter().all(|p| p.path().is_some())
}

struct Model {
    translator: Translator,
    tokenizer: SentencePieceProcessor,
    brazil: bool,
}

fn verified(k: &Kind, path: &Path) -> Option<()> {
    (path.metadata().ok()?.len() == k.bytes && models::hash(path).ok()? == k.sha).then_some(())
}

// Keep decimals, URLs and punctuation runs together.
fn sentences(mut text: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        text = text.trim_start();
        if text.is_empty() {
            return None;
        }
        let end = text
            .char_indices()
            .find_map(|(i, ch)| {
                if ch == '\n' || (ch.is_whitespace() && text[..i].ends_with(['.', '!', '?'])) {
                    Some(i)
                } else {
                    None
                }
            })
            .unwrap_or(text.len());
        let (sentence, rest) = text.split_at(end);
        text = rest;
        Some(sentence)
    })
}

impl Model {
    fn load(k: &Kind, path: &Path, gpu: bool) -> Option<Self> {
        verified(k, path)?;
        let tmp = tempfile::tempdir().ok()?;
        let dir = tmp.path();
        let brazil = !extras(k).is_empty();
        if brazil {
            std::fs::copy(path, dir.join("model.bin")).ok()?;
            for (part, name) in EXTRAS.iter().zip([
                "config.json",
                "shared_vocabulary.json",
                "sentencepiece.model",
            ]) {
                let src = path.with_file_name(part.filename());
                verified(part, &src)?;
                std::fs::copy(src, dir.join(name)).ok()?;
            }
        } else {
            let mut zip = zip::ZipArchive::new(File::open(path).ok()?).ok()?;
            for i in 0..zip.len() {
                let mut file = zip.by_index(i).ok()?;
                let filename = file.name().ok()?;
                let name = filename.rsplit('/').next()?;
                if matches!(
                    name,
                    "sentencepiece.model"
                        | "model.bin"
                        | "config.json"
                        | "shared_vocabulary.json"
                        | "shared_vocabulary.txt"
                ) {
                    let mut out = File::create(dir.join(name)).ok()?;
                    io::copy(&mut file, &mut out).ok()?;
                }
            }
        }
        let tokenizer = SentencePieceProcessor::open(dir.join("sentencepiece.model")).ok()?;
        let config = Config {
            device: if gpu { Device::CUDA } else { Device::CPU },
            compute_type: if gpu {
                ComputeType::INT8_FLOAT16
            } else {
                ComputeType::INT8
            },
            num_threads_per_replica: if gpu { 1 } else { 4 },
            ..Default::default()
        };
        let translator = Translator::new(dir, &config).ok()?;
        Some(Self {
            translator,
            tokenizer,
            brazil,
        })
    }

    fn run(&self, text: &str) -> Option<String> {
        let mut output = Vec::new();
        let opts = TranslationOptions::<String, String> {
            beam_size: 4,
            max_decoding_length: 256,
            ..Default::default()
        };
        for sentence in sentences(text) {
            let tokens = self.tokenizer.encode(sentence).ok()?;
            for chunk in tokens.chunks(160) {
                let mut input = chunk.to_vec();
                if self.brazil {
                    input.insert(0, ">>pob<<".into());
                }
                let batch = self
                    .translator
                    .translate_batch(&[input], &opts, None)
                    .ok()?;
                let words = batch.first()?.hypotheses.first()?;
                if words.is_empty() || words.len() >= 256 {
                    return None;
                }
                let line = words.concat().replace('▁', " ");
                if line.trim().is_empty() {
                    return None;
                }
                output.push(line.trim().to_owned());
            }
        }
        (!output.is_empty()).then(|| output.join(" "))
    }
}

struct Request {
    kind: &'static Kind,
    gpu: bool,
    work: Option<(String, Sender<Option<String>>)>,
}

// Start loading while the person speaks. A failed device retries the same text on CPU.
fn submit(job: Request) -> Option<()> {
    static TX: std::sync::OnceLock<mpsc::SyncSender<Request>> = std::sync::OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<Request>(2);
        std::thread::spawn(move || {
            let mut cache = None;
            loop {
                let r = match rx.recv_timeout(Duration::from_secs(180)) {
                    Ok(r) => r,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        cache = None;
                        continue;
                    }
                    Err(_) => break,
                };
                let key = (r.kind.key, r.gpu);
                let mut translate = || {
                    let path = r.kind.path()?;
                    if cache.as_ref().is_none_or(|(id, _, _)| *id != key) {
                        cache = None;
                        for gpu in [true, false].into_iter().filter(|g| !g || r.gpu) {
                            if let Some(model) = Model::load(r.kind, &path, gpu) {
                                cache = Some((key, gpu, model));
                                break;
                            }
                        }
                    }
                    let (text, _) = r.work.as_ref()?;
                    let (_, gpu, model) = cache.as_ref()?;
                    if let Some(result) = model.run(text) {
                        return Some(result);
                    }
                    if !gpu {
                        return None;
                    }
                    let cpu = Model::load(r.kind, &path, false)?;
                    let result = cpu.run(text);
                    cache = Some((key, false, cpu));
                    result
                };
                let result = translate();
                if let Some((_, reply)) = r.work {
                    let _ = reply.send(result);
                }
            }
        });
        tx
    });
    tx.try_send(job).ok()
}

pub(crate) fn prepare(kind: &'static Kind, gpu: bool) {
    submit(Request {
        kind,
        gpu,
        work: None,
    });
}

pub(crate) fn translate(
    kind: &'static Kind,
    gpu: bool,
    text: String,
    mut busy: impl FnMut() -> bool,
) -> Option<String> {
    let (tx, rx) = mpsc::channel();
    submit(Request {
        kind,
        gpu,
        work: Some((text, tx)),
    })?;
    let started = std::time::Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_millis(30)) {
            Ok(result) => return result,
            Err(mpsc::RecvTimeoutError::Timeout)
                if started.elapsed() < Duration::from_secs(8) && !busy() =>
            {
                continue;
            }
            Err(_) => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_directions_only() {
        assert!(pair("pt", "").is_none());
        assert!(pair("pt", "es").is_none());
        for (a, b, k) in &PAIRS {
            assert_ne!(a, b);
            assert_eq!(pair(a, b).unwrap().key, k.key);
            assert!(pair(b, a).is_some());
            assert_eq!(k.sha.len(), 64);
            assert!(k.url.starts_with("https://"));
            assert_eq!(!extras(k).is_empty(), (*a, *b) == ("en", "pt"));
        }
    }

    #[test]
    fn split_without_damaging_decimals_or_domains() {
        assert_eq!(
            sentences("  Use 1.5 at example.com. Really?!\nYes. ").collect::<Vec<_>>(),
            ["Use 1.5 at example.com.", "Really?!", "Yes."]
        );
        assert_eq!(sentences(" \n").count(), 0);
    }

    #[test]
    fn invalid_archive_is_not_loaded() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        assert!(Model::load(pair("pt", "en").unwrap(), tmp.path(), false).is_none());
    }

    #[test]
    #[ignore = "requires the six optional downloads in DITTO_OPUS_TEST"]
    fn local_models() {
        let dir = std::path::PathBuf::from(std::env::var_os("DITTO_OPUS_TEST").unwrap());
        for (from, to, k) in &PAIRS {
            let input = match *from {
                "pt" => "Pode me mandar o link da reunião?",
                "es" => "Buenos días, ¿cómo estás?",
                "it" => "Buongiorno, come stai?",
                _ => "Can you hear me now?",
            };
            let model = Model::load(k, &dir.join(k.filename()), false).expect(k.key);
            let translated = model.run(input).expect(k.key);
            let now = std::time::Instant::now();
            assert_eq!(model.run(input).as_deref(), Some(translated.as_str()));
            eprintln!("{from} -> {to} {translated} ({:?})", now.elapsed());
            assert_ne!(translated, input);
            assert!(model.run("   ").is_none());
            if *from == "pt" {
                assert!(translated.to_lowercase().contains("meeting"));
            }
            if *to == "pt" {
                assert!(translated.to_lowercase().contains("ouvir"));
            }
        }
    }
}
