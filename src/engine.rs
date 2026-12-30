//! Ouve e transcreve. Uma thread grava ao vivo, outra transcreve arquivos; a janela só manda e desenha o `View`.
use crate::i18n as t;
use crate::behind::{Back, Glass};
use crate::chime;
use crate::fix::{self, Take};
use crate::models::{self, Fetch};
use crate::hold::{SURE, TYPING};
use crate::quiet::{self, During};
use crate::glow::Look;
use crate::ring::{Style, WINDOW};
use crate::typist::Typist;
use std::sync::atomic::Ordering::Relaxed;
use crate::library::{Item, Library, When, title_of};
use crate::live::{Live, Open, Para, Sentence, add_words, paragraphs};
use crate::media::{self, Sound};
use crate::wav::{Mix, RATE};
use crate::win;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample};
use std::any::Any;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tinyasr::{DEFAULT_BEAM, Files, Models, Transcription, lid};

pub const LANGS: [(&str, t::Label); 4] = [("pt", t::PORTUGUESE), ("en", t::ENGLISH), ("es", t::SPANISH), ("it", t::ITALIAN)];

/// As duas fontes de som.
pub const MIC: usize = 0;
pub const PC: usize = 1;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Loading,
    Idle,
    Listening,
    Finishing,
    Broken,
}

pub enum Cmd {
    Toggle,
    Cancel,
    Translate,
    Hold,    // segurou o Alt: começa, se nada estiver gravando
    HandsFree(Arc<()>), // toque duplo: mantém o ditado até o próximo toque
    Release, // soltou: para, se foi o Alt que começou
    Slip,    // era um atalho ou um toque no Alt: desfaz sem deixar rastro
}

#[derive(Clone)]
pub struct Settings {
    pub lang: String,
    pub translate_to: String,
    pub translate_gpu: bool,
    pub kirinki: bool,
    pub processor: crate::kirinki::Processor,
    pub mic: Option<String>, // None: o padrão do Windows
    pub hear: [bool; 2],     // muda também durante a gravação
    pub type_out: bool,
    pub preview: bool, // o texto aparece embaixo do anel e só é digitado no fim
    pub sounds: usize, // qual de `chime::SETS`
    pub volume: f32,   // dos sons; 0 desliga
    pub during: During,
    pub share: f32, // para quanto `During::Lower` abaixa
    pub ring: Style,
    pub glow: Look, // as cores valem para todas as animações, o resto para as que descem
    pub glass: Glass,
    pub fixer: String, // quem corrige no fim: um de `models::KINDS`, `models::FILE` ou `models::NONE`
    pub fixer_file: Option<PathBuf>,
    pub open_listening: bool,
    pub tray: bool, // minimizar tira da barra de tarefas
}

impl Default for Settings {
    fn default() -> Self {
        Settings { lang: "pt".into(), translate_to: String::new(), translate_gpu: false, kirinki: false, processor: Default::default(), mic: None, hear: [true, false], type_out: true, preview: true, sounds: chime::DEFAULT, volume: chime::VOLUME, during: During::Lower, share: quiet::SHARE, ring: Style::Sway, glow: Look::default(), glass: Glass::default(), fixer: models::KINDS[0].key.into(), fixer_file: None, open_listening: true, tray: crate::profile::CURRENT.tray_by_default() }
    }
}

impl Settings {
    /// O padrão de até a 0.8.0: quem já usava e nunca mexeu numa coisa continua vendo ela como era.
    pub fn before() -> Self {
        Settings { ring: Style::Pulse, glass: Glass { back: Back::Black, blur: 0.5, tint: 0.5, ..Glass::default() }, ..Settings::default() }
    }
}

/// A gravação em andamento.
pub struct Now {
    pub translation: Option<String>,
    pub since: Instant,
    pub paras: Vec<Para>,
    pub open: Vec<Open>,
    pub level: [f32; 2],
    pub wave: Vec<f32>, // o som deste instante, da fonte mais alta
    pub hz: u32,
}

#[derive(Clone, PartialEq)]
pub enum JobState {
    Waiting,
    Running(f32),
    Failed(String),
}

/// Um arquivo a transcrever. `id`: já é uma gravação da biblioteca (de novo, ou a que ficou sem texto).
#[derive(Clone)]
pub struct Job {
    pub key: u64,
    pub path: PathBuf,
    pub name: String,
    pub id: Option<String>,
    pub lang: Option<String>,
    pub state: JobState,
}

pub struct View {
    pub phase: Phase,
    pub settings: Settings,
    pub now: Option<Now>,
    pub jobs: Vec<Job>,
    pub items: Vec<Item>,
    pub fresh: Option<String>, // acabou de ficar pronta: a janela mostra
    pub note: Option<(String, Instant)>,
    pub fixer: fix::State,
    pub(crate) kirinki: Option<crate::kirinki::Client>,
    pub kirinki_loading: bool,
    pub processing: crate::kirinki::Status,
    pub fetch: Option<Fetch>,
    next_key: u64,
}

impl View {
    pub fn new(settings: Settings, items: Vec<Item>) -> View {
        View { phase: Phase::Loading, settings, now: None, jobs: Vec::new(), items, fresh: None, note: None, fixer: fix::State::Off, kirinki: None, kirinki_loading: false, processing: Default::default(), fetch: None, next_key: 1 }
    }
    pub fn say(&mut self, s: impl Into<String>) {
        self.note = Some((s.into(), Instant::now()));
    }
    fn put(&mut self, item: Item) {
        self.items.retain(|i| i.id != item.id);
        let at = self.items.partition_point(|i| i.when > item.when);
        self.items.insert(at, item);
    }
}

pub type Shared = Arc<Mutex<View>>;

pub fn lock(v: &Shared) -> MutexGuard<'_, View> {
    v.lock().unwrap_or_else(|e| e.into_inner())
}

/// (id, nome) dos microfones.
pub fn mics() -> Vec<(String, String)> {
    let Ok(devices) = cpal::default_host().input_devices() else { return Vec::new() };
    devices.filter_map(|d| Some((d.id().ok()?.to_string(), d.description().ok()?.name().to_string()))).collect()
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 4))
}

// os modelos vão dentro do programa: ele abre de qualquer pasta
static ASR: &[u8] = include_bytes!("../models/en-es-it-pt.tzf");
pub(crate) static VAD: &[u8] = include_bytes!("../models/silero_vad.onnx");
static LID: &[u8] = include_bytes!("../models/tinylid.bin");

pub fn load_models() -> Result<Models, String> {
    let mut m = Models::load(Files { asr: ASR, vad: VAD }).map_err(|e| t::fmt!("Não consegui abrir o modelo: {e}", "Could not open the model: {e}", "No se pudo abrir el modelo: {e}", "无法打开模型：{e}"))?;
    m.set_threads(threads());
    Ok(m)
}

type Wake = Arc<dyn Fn() + Send + Sync>;

/// O que a janela usa para mandar no motor.
#[derive(Clone)]
pub struct Engine {
    pub view: Shared,
    pub lib: Library,
    cmds: Sender<Cmd>,
    work: Sender<()>,
}

impl Engine {
    pub fn start(view: Shared, lib: Library, wake: impl Fn() + Send + Sync + 'static) -> Engine {
        let wake: Wake = Arc::new(wake);
        let (cmds, rx) = channel();
        let (work, more) = channel();
        let e = Engine { view: view.clone(), lib: lib.clone(), cmds, work };
        for path in lib.orphans() {
            let id = path.file_stem().and_then(|s| s.to_str()).map(String::from);
            e.add(path, id, None);
        }
        if lock(&view).settings.kirinki {
            let w = wake.clone();
            crate::kirinki::select(view.clone(), true, move || w());
        }
        std::thread::spawn(move || {
            let broken = |e: String| {
                let mut v = lock(&view);
                (v.phase, v.now) = (Phase::Broken, None);
                v.say(e);
                drop(v);
                wake();
            };
            let m: &'static Models = match load_models() {
                Ok(m) => Box::leak(Box::new(m)), // vive até o programa fechar, para as duas threads
                Err(e) => return broken(e),
            };
            {
                let (view, lib, wake) = (view.clone(), lib.clone(), wake.clone());
                std::thread::spawn(move || transcriber(m, &view, &lib, &more, &wake));
            }
            // só agora, para não atrasar o que deixa a pessoa falar
            let w = wake.clone();
            fix::start(view.clone(), move || w());
            while rx.try_recv().is_ok() {} // apertos dados enquanto carregava
            lock(&view).phase = Phase::Idle;
            wake();
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| recorder(m, &view, &lib, &rx, &wake))).is_err() {
                broken(t::RESTART.get().into());
            }
        });
        e
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.cmds.send(c);
    }

    /// Põe um arquivo na fila. Devolve a chave dele.
    pub fn add(&self, path: PathBuf, id: Option<String>, lang: Option<String>) -> u64 {
        let mut v = lock(&self.view);
        let key = v.next_key;
        v.next_key += 1;
        let old = id.as_ref().and_then(|id| v.items.iter().find(|i| i.id == *id)).map(|i| i.title.clone());
        let name = old.unwrap_or_else(|| path.file_stem().map_or(t::FILE.get().into(), |s| s.to_string_lossy().into_owned()));
        v.jobs.push(Job { key, path, name, id, lang, state: JobState::Waiting });
        drop(v);
        let _ = self.work.send(());
        key
    }
}

fn recorder(models: &Models, view: &Shared, lib: &Library, cmds: &Receiver<Cmd>, wake: &Wake) {
    // o que ainda falta escrever, à espera de a pessoa soltar as teclas; se ela já segura o Alt
    // para a próxima frase, a gravação nova continua dali
    let mut typist: Option<Typist> = None;
    let mut next: Option<Cmd> = None; // a pessoa quis falar de novo antes de a correção acabar
    loop {
        let cmd = if let Some(c) = next.take() {
            Ok(c)
        } else if typist.is_some() {
            cmds.recv_timeout(Duration::from_millis(15))
        } else {
            cmds.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match cmd {
            Ok(c @ (Cmd::Toggle | Cmd::Hold | Cmd::Translate | Cmd::HandsFree(_))) => {
                let target = win::front();
                let (types, late) = {
                    let s = &lock(view).settings;
                    (s.type_out, s.preview || matches!(c, Cmd::Translate))
                };
                let types = types && (late || win::can_type(target));
                let before = typist.take().filter(|t| t.target == target).map(Typist::again);
                typist = types.then(|| before.unwrap_or_else(|| Typist::new(target)));
                if let Some(t) = &mut typist {
                    t.late = late;
                }
                TYPING.store(types, Relaxed);
                one(models, view, lib, cmds, wake, c, &mut typist, &mut next);
            }
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if let Some(t) = &mut typist {
            let r = match t.step() {
                Ok(false) if win::front() == t.target => continue, // só uma tecla apertada
                Ok(false) => Err(t::CHANGED_WINDOW.get()),
                r => r,
            };
            typist = None;
            if let Err(e) = r {
                lock(view).say(e);
                wake();
            }
        }
        TYPING.store(false, Relaxed);
    }
}

/// Uma gravação, do começo até estar salva.
#[allow(clippy::too_many_arguments)]
fn one(models: &Models, view: &Shared, lib: &Library, cmds: &Receiver<Cmd>, wake: &Wake, start: Cmd, typist: &mut Option<Typist>, next: &mut Option<Cmd>) {
    let r = record(models, view, lib, cmds, wake, start, typist, next);
    let mut v = lock(view);
    (v.now, v.phase) = (None, Phase::Idle);
    match r {
        Ok(Some((item, own))) => {
            let here = typist.as_mut().is_some_and(Typist::aim);
            match (own, typist.as_mut()) {
                (Some(text), Some(t)) if here => t.finish(&text),
                _ => *typist = None,
            }
            if let Err(e) = lib.save(&item) {
                v.say(e);
            }
            v.fresh = Some(item.id.clone());
            v.put(item);
        }
        r => {
            if let Some(t) = typist {
                t.abandon();
            }
            if let Err(e) = r {
                v.say(e);
            }
        }
    }
    drop(v);
    wake();
}

fn loud(wave: &[f32]) -> f32 {
    wave.iter().map(|x| x * x).sum()
}

enum Audio {
    Pcm(Vec<f32>),
    Lost,
}

/// O que chega de um aparelho; `opened` separa o que ele mandou antes de cair do que manda depois de voltar.
struct Packet {
    side: usize,
    opened: u32,
    audio: Audio,
}

struct Source<'m> {
    stream: Option<Box<dyn Any>>,
    opened: u32,
    live: Live<'m>,
    hz: u32,
    wave: Vec<f32>, // as últimas amostras, para o anel
    fed: Instant,
    from: u64, // onde começou, em amostras de 16 kHz da gravação
    got: u64,
}

impl Source<'_> {
    fn at(&self) -> u64 {
        self.from + self.got
    }
    fn silence(&mut self, n: u64) {
        self.live.push_16k(&vec![0.0; n as usize]);
        self.got += n;
    }
}

const NAMES: [t::Label; 2] = [t::MIC_NAME, t::PC_NAME];
/// Quanto se espera pela correção depois de parar. Passou disso, vai a transcrição original.
const PATIENCE: Duration = Duration::from_secs(6);
const KEPT: t::Label = t::HISTORY_ONLY;
const QUIET: t::Label = t::SILENT;

/// Uma gravação, do início ao fim: o que foi salvo e, se só o microfone foi ouvido, o texto para digitar.
/// `None`: descartada, ou ninguém falou. `next`: o que a pessoa pediu enquanto a correção terminava.
#[allow(clippy::too_many_arguments)]
fn record(models: &Models, view: &Shared, lib: &Library, cmds: &Receiver<Cmd>, wake: &Wake, start: Cmd, typist: &mut Option<Typist>, next: &mut Option<Cmd>) -> Result<Option<(Item, Option<String>)>, String> {
    let held = !matches!(start, Cmd::Toggle);
    let translating = matches!(start, Cmd::Translate);
    let mut hands_free = if let Cmd::HandsFree(session) = start { Some(session) } else { None };
    let (set, kirinki) = { let v = lock(view); (v.settings.clone(), v.kirinki.clone()) };
    let pair = crate::translate::pair(&set.lang, &set.translate_to);
    let mut translation = if translating {
        let Some(k) = pair else { return Ok(None) };
        Some(k)
    } else { None };
    if let Some(k) = translation { crate::translate::prepare(k, set.translate_gpu); }
    std::fs::create_dir_all(&lib.dir).map_err(|e| t::fmt!("Não consegui criar a pasta {}: {e}", "Could not create folder {}: {e}", "No se pudo crear la carpeta {}: {e}", "无法创建文件夹 {}：{e}", lib.dir.display()))?;
    let when = win::now();
    let id = lib.new_id(when);
    let path = lib.dir.join(format!("{id}.wav"));

    let (tx, rx) = channel::<Packet>();
    let since = Instant::now();
    let samples = |t: Duration| (t.as_secs_f64() * RATE as f64) as u64;
    let mut opened = 0;
    let mut open = |side: usize| -> Result<Source, String> {
        opened += 1;
        let (stream, rate) = listen(side, set.mic.as_deref(), opened, tx.clone(), view)?;
        let from = samples(since.elapsed());
        let live = Live::recognizer(models, &set.lang, rate, from as f64 / RATE as f64, side == MIC, kirinki.clone())?;
        Ok(Source { stream: Some(stream), opened, live, hz: rate, wave: Vec::new(), fed: Instant::now(), from, got: 0 })
    };
    let wanted = || {
        let h = lock(view).settings.hear;
        if h == [false; 2] { [true, false] } else { h }
    };

    let mut src: [Option<Source>; 2] = [None, None];
    let mut heard = [false; 2];
    let mut why = String::new();
    for side in (0..2).filter(|&s| wanted()[s]) {
        match open(side) {
            Ok(s) => (src[side], heard[side]) = (Some(s), true),
            Err(e) => why = e,
        }
    }
    if src.iter().all(Option::is_none) {
        return Err(why);
    }
    let mut mix = Mix::create(&path).map_err(|e| t::fmt!("Não consegui gravar em {}: {e}", "Could not record in {}: {e}", "No se pudo grabar en {}: {e}", "无法录制到 {}：{e}", lib.dir.display()))?;

    let mut done: Vec<Sentence> = Vec::new();
    let mut take = matches!(lock(view).fixer, fix::State::On | fix::State::Opening).then(|| Take::new(&set.lang));
    let mut retry = [since; 2];
    let mut stop_at: Option<Instant> = None;
    let mut back = false;
    let mut loudest = 0f32;
    let mut shown = (usize::MAX, false);
    let mut last_turn = Instant::now();
    let mut seen = false;
    #[cfg(windows)]
    let mut others: Option<quiet::Hold> = None;
    loop {
        // com o Alt, a janela só fica sabendo quando é ditado mesmo, e não um Alt+Tab
        if !seen && (!held || hands_free.is_some() || since.elapsed() >= SURE) {
            seen = true;
            let mut v = lock(view);
            // sem isto a pessoa fala, nada é escrito e ela não sabe por quê
            let mute = !v.settings.type_out && win::can_type(win::front());
            (v.phase, v.note) = (Phase::Listening, mute.then(|| (KEPT.get().to_string(), Instant::now())));
            v.now = Some(Now { translation: translation.map(|_| format!("{} → {}", set.lang.to_uppercase(), set.translate_to.to_uppercase())), since, paras: Vec::new(), open: Vec::new(), level: [0.0; 2], wave: Vec::new(), hz: 48_000 });
            if !why.is_empty() {
                v.say(std::mem::take(&mut why));
            }
            drop(v);
            wake();
            chime::start(set.sounds, set.volume);
        }
        while let Ok(c) = cmds.try_recv() {
            match c {
                Cmd::Cancel => {
                    #[cfg(windows)]
                    drop(others);
                    drop((src, mix));
                    chime::stop(set.sounds, set.volume);
                    win::trash(&[path]);
                    lock(view).say(t::DISCARDED.get());
                    return Ok(None);
                }
                Cmd::Translate if held && stop_at.is_none() && !seen => {
                    if let Some(t) = typist { t.late = true; }
                    translation = pair;
                    if let Some(k) = pair {
                        crate::translate::prepare(k, set.translate_gpu);
                    } else {
                        *typist = None;
                    }
                }
                Cmd::Hold | Cmd::Translate | Cmd::HandsFree(_) if held && stop_at.is_some() &&
                    (translation.is_some() || matches!(c, Cmd::Translate)) => {
                    *next = Some(c);
                    stop_at = Some(Instant::now());
                    break;
                }
                // O segundo toque pode já ter aberto o microfone como um Alt segurado.
                Cmd::HandsFree(session) if held => {
                    hands_free = Some(session);
                    stop_at = None;
                }
                // soltou e apertou de novo antes de parar: é a mesma fala
                Cmd::Hold if held && stop_at.is_some() => (stop_at, back) = (None, true),
                Cmd::Slip if back => stop_at = stop_at.or(Some(Instant::now())), // era só um atalho depois da fala
                Cmd::Slip if held => {
                    drop((src, mix));
                    let _ = std::fs::remove_file(&path); // menos de 1 s, criado agora mesmo
                    return Ok(None);
                }
                // mais um instante de som, para não cortar a última palavra
                Cmd::Toggle | Cmd::Release if held || matches!(c, Cmd::Toggle) => {
                    hands_free = None;
                    stop_at = stop_at.or(Some(Instant::now() + Duration::from_millis(250)));
                }
                _ => {}
            }
        }
        // o PC dormiu: o que foi dito até ali já está guardado
        if last_turn.elapsed() > Duration::from_secs(20) {
            stop_at = stop_at.or(Some(Instant::now()));
            lock(view).say(t::SLEEP.get());
        }
        last_turn = Instant::now();
        let stopping = stop_at.is_some_and(|t| Instant::now() >= t);

        // ligar e desligar fontes no meio, e reabrir a que caiu
        let want = wanted();
        // ouvindo o som do PC, abaixar os outros programas abaixaria o que se quer transcrever
        #[cfg(windows)]
        if stopping || want[PC] {
            others = None;
        } else if seen && others.is_none() && set.during != During::Nothing {
            others = Some(quiet::hold(set.during, set.share));
        }
        for side in 0..2 {
            if src[side].is_some() && !want[side] {
                done.extend(src[side].take().map_or(Vec::new(), |s| s.live.finish()));
            } else if src[side].is_none() && want[side] && stop_at.is_none() && Instant::now() >= retry[side] {
                match open(side) {
                    Ok(s) => (src[side], heard[side]) = (Some(s), true),
                    Err(e) => {
                        retry[side] = Instant::now() + Duration::from_secs(2);
                        lock(view).say(e);
                    }
                }
            }
        }
        if stopping {
            for s in src.iter_mut().flatten() {
                s.stream = None;
            }
            chime::stop(set.sounds, set.volume); // com o microfone já fechado, o som não entra na gravação
            lock(view).phase = Phase::Finishing;
            wake();
        }

        let clock = samples(since.elapsed());
        let mut pcm: [Vec<f32>; 2] = Default::default();
        let first = rx.recv_timeout(if stopping { Duration::ZERO } else { Duration::from_millis(30) });
        for p in first.into_iter().chain(rx.try_iter()) {
            if src[p.side].as_ref().is_none_or(|s| s.opened != p.opened) {
                continue;
            }
            match p.audio {
                Audio::Pcm(x) => pcm[p.side].extend(x),
                Audio::Lost => {
                    done.extend(src[p.side].take().map_or(Vec::new(), |s| s.live.finish()));
                    retry[p.side] = Instant::now() + Duration::from_millis(500);
                    lock(view).say(t::fmt!("{} caiu, tentando de novo", "{} disconnected. Retrying…", "{} se desconectó. Reintentando…", "{}已断开。正在重试…", NAMES[p.side].get()));
                }
            }
        }
        let mut level = [0f32; 2];
        for (side, s) in src.iter_mut().enumerate() {
            let Some(s) = s else { continue };
            level[side] = pcm[side].iter().fold(0f32, |a, x| a.max(x.abs()));
            if !pcm[side].is_empty() {
                s.wave.extend(&pcm[side]);
                s.wave.drain(..s.wave.len().saturating_sub(WINDOW));
                s.fed = Instant::now();
            } else if s.fed.elapsed() > Duration::from_millis(100) {
                s.wave.clear();
            }
            let x = s.live.push(&pcm[side]);
            mix.add(s.at(), &x);
            if let Some(t) = take.as_mut().filter(|_| side == MIC && !x.is_empty()) {
                t.hear(s.at(), &x);
            }
            s.got += x.len() as u64;
            // o Windows não manda nada enquanto o PC está em silêncio, mas o tempo corre
            if s.at() + RATE * 4 / 10 < clock {
                s.silence(clock - s.at() - RATE * 2 / 10);
                mix.add(s.at(), &[]);
            }
        }
        mix.flush(src.iter().flatten().map(Source::at).min().unwrap_or(clock));
        loudest = loudest.max(level[MIC]);

        let count = done.len() + src.iter().flatten().map(|s| s.live.done.iter().map(|d| d.text.len()).sum::<usize>()).sum::<usize>();
        let both = heard == [true; 2];
        let paras = (shown != (count, both)).then(|| {
            shown = (count, both);
            paragraphs(done.iter().chain(src.iter().flatten().flat_map(|s| &s.live.done)).cloned().collect(), both)
        });
        // com o som do PC no meio, o texto não é só da pessoa: aí só guarda
        if heard != [true, false] {
            (*typist, take) = (None, None);
        } else if let Some(t) = typist.as_mut().filter(|t| !t.late) {
            let live = src[MIC].as_ref().map(|s| &s.live);
            let said: Vec<&str> = done.iter().chain(live.iter().flat_map(|l| &l.done)).map(|s| s.text.as_str()).collect();
            let fixed = said.join(" ");
            let open = live.iter().flat_map(|l| [l.open.open.as_str(), l.open.tail.as_str()]);
            let all = said.into_iter().chain(open).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
            t.hear(&fixed, &all, Instant::now());
            if let Err(e) = t.step() {
                *typist = None;
                lock(view).say(e);
            }
        }
        if let (Some(t), Some(l)) = (take.as_mut().filter(|_| paras.is_some()), src[MIC].as_ref()) {
            let said: Vec<Sentence> = done.iter().chain(&l.live.done).cloned().collect();
            t.cut(&said);
        }
        let mut v = lock(view);
        if let Some(n) = &mut v.now {
            n.level = level;
            if let Some(s) = src.iter().flatten().max_by(|a, b| loud(&a.wave).total_cmp(&loud(&b.wave))) {
                n.wave.clone_from(&s.wave);
                n.hz = s.hz;
            }
            n.open = src.iter().flatten().map(|s| Open { mic: both && s.live.open.mic, ..s.live.open.clone() }).filter(|o| !o.open.is_empty() || !o.tail.is_empty()).collect();
            if let Some(p) = paras {
                n.paras = p;
            }
        }
        let quiet = v.note.as_ref().is_some_and(|n| n.0 == QUIET.get());
        if want == [true, false] && loudest < 0.001 && since.elapsed() > Duration::from_secs(5) && v.note.as_ref().is_none_or(|n| n.0 == KEPT.get()) {
            v.say(QUIET.get());
        } else if quiet && loudest >= 0.001 {
            v.note = None;
        }
        if mix.failed && v.note.is_none() {
            v.say(t::DISK_AUDIO.get());
        }
        drop(v);
        wake();
        if stopping {
            break;
        }
    }

    drop(hands_free);
    let secs = src.iter().flatten().map(Source::at).max().unwrap_or(samples(since.elapsed())) as f64 / RATE as f64;
    for s in src.into_iter().flatten() {
        done.extend(s.live.finish());
    }
    let sound = mix.finish();
    if done.is_empty() {
        win::trash(&[path]);
        let mut v = lock(view);
        if v.note.is_none() {
            v.say(t::NO_SPEECH.get());
        }
        return Ok(None);
    }
    let mut busy = || {
        if next.is_some() { return true; }
        *next = cmds.try_iter().find(|c| matches!(c, Cmd::Toggle | Cmd::Hold | Cmd::Translate | Cmd::HandsFree(_)));
        next.is_some()
    };
    if let Some(t) = take {
        done = t.finish(done, PATIENCE, &mut busy);
    }
    let mut own = (heard == [true, false]).then(|| done.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" "));
    if let Some(k) = translation && let Some(text) = own.take() && let Some(t) = typist {
        // Pin the destination before inference. Changing focus must never redirect a translation.
        t.late = false;
        own = crate::translate::translate(k, set.translate_gpu, text, busy);
        if own.is_none() { lock(view).say(t::TRANSLATE_ERROR.get()); }
    }
    let paras = paragraphs(done, heard == [true; 2]);
    let title = title_of(&paras[0].text);
    let audio = sound.then_some(path);
    Ok(Some((Item { id, title, when, secs, audio, lang: set.lang, paras }, own)))
}

/// Abre o microfone, ou o que está tocando no PC.
fn listen(side: usize, mic: Option<&str>, opened: u32, tx: Sender<Packet>, view: &Shared) -> Result<(Box<dyn Any>, u32), String> {
    #[cfg(feature = "teste")]
    if let Ok(f) = std::env::var(["DITADO_MIC", "DITADO_PC"][side]) {
        return Ok(fake(&f, side, opened, tx));
    }
    let host = cpal::default_host();
    let (dev, cfg) = if side == MIC {
        let chosen = mic.and_then(|id| host.device_by_id(&id.parse().ok()?));
        if mic.is_some() && chosen.is_none() {
            lock(view).say(t::MIC_LOST.get());
        }
        let d = chosen.or_else(|| host.default_input_device()).ok_or(t::MIC_MISSING.get())?;
        let c = d.default_input_config();
        (d, c)
    } else {
        let d = host.default_output_device().ok_or(t::OUTPUT_MISSING.get())?;
        let c = d.default_output_config();
        (d, c)
    };
    let fail = |e: cpal::Error| t::fmt!("{} não abriu: {e}", "Could not open {}: {e}", "No se pudo abrir {}: {e}", "无法打开{}：{e}", NAMES[side].get());
    let cfg = cfg.map_err(fail)?;
    let rate = cfg.sample_rate();
    let stream = match cfg.sample_format() {
        SampleFormat::F32 => build::<f32>(&dev, cfg, side, opened, tx),
        SampleFormat::I16 => build::<i16>(&dev, cfg, side, opened, tx),
        SampleFormat::I32 => build::<i32>(&dev, cfg, side, opened, tx),
        f => return Err(t::fmt!("{} usa um formato que não conheço: {f}", "{} uses an unsupported format: {f}", "{} usa un formato no compatible: {f}", "{}使用了不支持的格式：{f}", NAMES[side].get())),
    }
    .map_err(fail)?;
    stream.play().map_err(fail)?;
    Ok((Box::new(stream), rate))
}

fn build<T: SizedSample>(dev: &cpal::Device, cfg: cpal::SupportedStreamConfig, side: usize, opened: u32, tx: Sender<Packet>) -> Result<cpal::Stream, cpal::Error>
where
    f32: FromSample<T>,
{
    let ch = cfg.channels() as usize;
    let lost = tx.clone();
    dev.build_input_stream(
        cfg.into(),
        move |data: &[T], _: &_| {
            let mono = data.chunks_exact(ch).map(|f| f.iter().map(|&s| f32::from_sample_(s)).sum::<f32>() / ch as f32).collect();
            let _ = tx.send(Packet { side, opened, audio: Audio::Pcm(mono) });
        },
        move |e: cpal::Error| {
            if !matches!(e.kind(), ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied) {
                let _ = lost.send(Packet { side, opened, audio: Audio::Lost });
            }
        },
        None,
    )
}

/// Toca um arquivo no ritmo real, como se fosse o aparelho.
#[cfg(feature = "teste")]
fn fake(path: &str, side: usize, opened: u32, tx: Sender<Packet>) -> (Box<dyn Any>, u32) {
    let mut sound = Sound::open(std::path::Path::new(path), 0.0, 48_000, 1, 1.0).unwrap();
    let open = Arc::new(());
    let alive = Arc::downgrade(&open);
    std::thread::spawn(move || {
        let t = Instant::now();
        for i in 1.. {
            let x = sound.read(480);
            std::thread::sleep(Duration::from_millis(10 * i).saturating_sub(t.elapsed()));
            if x.is_empty() || alive.upgrade().is_none() || tx.send(Packet { side, opened, audio: Audio::Pcm(x) }).is_err() {
                return;
            }
        }
    });
    (Box::new(open), 48_000)
}

fn transcriber(models: &Models, view: &Shared, lib: &Library, more: &Receiver<()>, wake: &Wake) {
    // só é preciso para arquivos, então só é aberto com o primeiro
    let mut lid: Option<lid::Model> = None;
    while more.recv().is_ok() {
        loop {
            let next = lock(view).jobs.iter().find(|j| j.state == JobState::Waiting).cloned();
            let Some(job) = next else { break };
            if lid.is_none() {
                lid = lid::Model::from_bytes(LID).ok().and_then(|mut m| {
                    m.set_vad(VAD).ok()?;
                    m.set_threads(threads());
                    Some(m)
                });
            }
            let run = std::panic::AssertUnwindSafe(|| transcribe(models, lid.as_ref(), view, lib, &job, wake));
            let r = std::panic::catch_unwind(run).unwrap_or_else(|_| Err(t::TRANSCRIPTION_ERROR.get().into()));
            let mut v = lock(view);
            match r {
                Ok(Some(item)) => {
                    v.jobs.retain(|j| j.key != job.key);
                    if v.now.is_none() {
                        v.fresh = Some(item.id.clone());
                    }
                    v.put(item);
                }
                Ok(None) => {} // tirado da fila
                Err(e) => {
                    if let Some(j) = v.jobs.iter_mut().find(|j| j.key == job.key) {
                        j.state = JobState::Failed(e);
                    }
                }
            }
            drop(v);
            wake();
        }
    }
}

/// Som ouvido antes de decidir a língua de um arquivo.
const TASTE: usize = 60 * RATE as usize;

fn transcribe(models: &Models, lid: Option<&lid::Model>, view: &Shared, lib: &Library, job: &Job, wake: &Wake) -> Result<Option<Item>, String> {
    // false: a pessoa tirou da fila. Uma gravação ao vivo vem primeiro.
    let go_on = |share: f32| {
        loop {
            let mut v = lock(view);
            let live = v.now.is_some();
            let Some(j) = v.jobs.iter_mut().find(|j| j.key == job.key) else { return false };
            j.state = JobState::Running(share);
            drop(v);
            wake();
            if !live {
                return true;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    };
    if !go_on(0.0) {
        return Ok(None);
    }
    let total = media::seconds(&job.path);
    let mut sound = Sound::open(&job.path, 0.0, RATE as u32, 1, 1.0)?;
    let mut x = sound.read(TASTE);
    if x.is_empty() {
        return Err(t::BAD_MEDIA.get().into());
    }
    let (chosen, kirinki) = { let v = lock(view); (v.settings.lang.clone(), v.kirinki.clone()) };
    let heard = || lid?.detect(&x, &models.langs()).filter(|l| l.1 >= 0.6).map(|l| l.0);
    let lang = job.lang.clone().or_else(heard).unwrap_or(chosen);
    let mut done = Vec::new();
    let mut read = 0;
    if let Some(client) = kirinki {
        let mut stream = crate::kirinki::Stream::new(client, models, &lang, 0.0, false, false)?;
        let mut open = Open::default();
        while !x.is_empty() {
            for chunk in x.chunks(RATE as usize) {
                let share = total.map_or(0.0, |s| (read as f64 / RATE as f64 / s).clamp(0.0, 1.0)) as f32;
                if !go_on(share) {
                    return Ok(None);
                }
                stream.push(chunk, &mut done, &mut open);
                read += chunk.len();
            }
            x = sound.read(10 * RATE as usize);
        }
        stream.finish(&mut done);
    } else {
        let mut t = Transcription::new(models, &lang, DEFAULT_BEAM)?;
        loop {
            read += x.len();
            let end = x.is_empty();
            if end {
                t.finish();
            } else {
                t.push(&x);
            }
            while let Some(w) = t.next() {
                add_words(&mut done, &w, 0.0, false);
                let share = total.map_or(0.0, |s| (t.position() as f64 / s).clamp(0.0, 1.0)) as f32;
                if !go_on(share) {
                    return Ok(None);
                }
            }
            if end {
                break;
            }
            x = sound.read(10 * RATE as usize);
        }
    }
    if done.is_empty() {
        return Err(t::NO_SPEECH_FILE.get().into());
    }
    let secs = read as f64 / RATE as f64;
    let paras = paragraphs(done, false);
    let item = match job.id.as_ref().and_then(|id| lib.read(id)) {
        Some(old) => Item { secs, lang, paras, ..old },
        None => {
            // a gravação que ficou sem texto guarda o nome e o dia dela
            let own = job.id.clone();
            let when = own.as_deref().and_then(When::parse).unwrap_or_else(win::now);
            let title = if own.is_some() { title_of(&paras[0].text) } else { job.name.clone() };
            Item { id: own.unwrap_or_else(|| lib.new_id(when)), title, when, secs, audio: Some(job.path.clone()), lang, paras }
        }
    };
    lib.save(&item)?;
    Ok(Some(item))
}
