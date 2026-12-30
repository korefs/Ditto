//! Janela principal, histórico, atalhos e preferências do Ditto.
use ditado::i18n as t;
use crate::design::*;
use crate::prefs::{self, Prefs};
use crate::{page, strip};
use crate::waveform::Waveform;
mod sidebar;
mod welcome;
#[cfg(target_os = "macos")]
mod permissions;
use ditado::engine::{self, Cmd, Engine, JobState, LANGS, MIC, PC, Phase, Settings, Shared, View, lock};
use ditado::library::{Found, Item, Library, search};
use ditado::hold::{self, LISTENS};
use ditado::fix;
use ditado::models::{self, Kind};
use ditado::profile::{CURRENT, Profile};
use ditado::player::Player;
use ditado::quiet::CHOICES;
#[cfg(windows)]
use ditado::quiet;
use ditado::behind::{BACKS, Back, Glass};
use ditado::glow::{Look, MINE, PALETTES};
use ditado::ring::STYLES;
use ditado::chime;
#[cfg(windows)]
use ditado::tray;
use ditado::win;
use eframe::egui::{self, Align2, Key, Popup, Rect, Sense, Ui, UiBuilder, Vec2, ViewportCommand, pos2, vec2};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
#[cfg(windows)]
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// O primeiro que estiver livre. Ctrl+Alt+Espaço fica de fora: outros programas já o usam.
#[cfg(target_os = "macos")]
const HOTKEYS: [(&str, Code); 3] = [("Ctrl+Option+D", Code::KeyD), ("Ctrl+Option+J", Code::KeyJ), ("Ctrl+Option+F8", Code::F8)];
#[cfg(not(target_os = "macos"))]
const HOTKEYS: [(&str, Code); 3] = [("Ctrl+Alt+D", Code::KeyD), ("Ctrl+Alt+J", Code::KeyJ), ("Ctrl+Alt+F8", Code::F8)];

#[derive(Clone, Hash, PartialEq, Debug)]
pub enum Sel {
    None,
    Import,
    Now,
    Item(String),
    Job(u64),
}

/// O que a pessoa pediu. Feito depois de desenhar, quando ninguém mais segura o `View`.
pub enum Act {
    Send(Cmd),
    OpenDialog,
    Open(Vec<PathBuf>),
    Select(Sel),
    StartRename(String),
    Rename(String, String),
    Delete(String),
    Again(String, &'static str),
    Copy(String, bool),
    Reveal(String),
    PlayPause,
    PlayFrom(f64),
    Seek(f64),
    Speed,
    DropJob(u64),
    Retry(u64),
    Theme,
    Sidebar,
    Find(bool),
    Prefs(bool),
    Listen(bool),
    #[cfg(windows)]
    Say(String),
    Kirinki(bool),
    Fixer(&'static str),
    FixerFile,
    Fetch(&'static str),
    StopFetch,
    Forget(&'static str),
}

pub struct App {
    pub view: Shared,
    engine: Engine,
    pub player: Player,
    pub hotkey: Option<&'static str>,
    hotkeys: Option<GlobalHotKeyManager>,
    shortcuts: Option<win::ShortcutLease>,
    #[cfg(windows)]
    hwnd: isize,
    pub(crate) mics: Vec<(String, String)>,
    pub sel: Sel,
    sidebar: bool,
    theme: Option<bool>, // claro? sem escolha, segue o Windows
    finding: bool,
    focus_find: bool,
    reveal_entry: bool,
    pub query: String,
    found: Vec<(String, Option<Found>)>,
    searched: (String, usize),
    renaming: Option<(String, String, bool)>,
    pub scroll_to: Option<usize>,
    pub copied: Option<Instant>,
    pub waveform: Waveform,
    pub prefs: Prefs,
    offer_model: bool,
    pub strip: strip::Strip,
    was_live: bool,
    was_focused: bool,
    opened: (Sender<Vec<PathBuf>>, Receiver<Vec<PathBuf>>),
}

struct Startup {
    prefs: Prefs,
    first: bool,
    theme: Option<bool>,
}

pub fn create(cc: &eframe::CreationContext) -> Box<dyn eframe::App> {
    let get = |k: &str| cc.storage.and_then(|s| s.get_string(k));
    let mut prefs = Prefs::default();
    prefs.language = get("ui-language").and_then(|l| t::LANGUAGES.into_iter().find(|lang| lang.code() == l));
    t::select(prefs.language);
    prefs.updates.load(get);
    setup(&cc.egui_ctx);
    // a língua é guardada desde a primeira versão: sem ela, é a primeira vez que o Ditto abre
    let first = get("lingua").is_none();
    // quem começa agora vê escuro; quem já usava e nunca escolheu continua com o do Windows
    let theme = get("claro").and_then(|t| t.parse().ok()).or(first.then_some(false));
    cc.egui_ctx.set_theme(theme.map_or(egui::ThemePreference::System, theme_of));
    #[cfg(unix)]
    win::set_main_window(cc);
    let startup = Startup { prefs, first, theme };
    #[cfg(target_os = "macos")]
    if let Some(access) = permissions::Access::pending() {
        return Box::new(permissions::Setup::new(startup, access));
    }
    if std::env::args().any(|a| a == win::MINIMIZED) {
        cc.egui_ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }
    Box::new(App::new(startup, &cc.egui_ctx, cc.storage, #[cfg(windows)] cc))
}

impl App {
    fn new(startup: Startup, context: &egui::Context, storage: Option<&dyn eframe::Storage>, #[cfg(windows)] cc: &eframe::CreationContext) -> Self {
        let Startup { prefs, first, theme } = startup;
        let get = |k: &str| storage.and_then(|s| s.get_string(k));
        let share = |k: &str| get(k).and_then(|v| v.parse::<f32>().ok()).filter(|v| (0.0..=1.0).contains(v));
        let normal = if first { Settings::default() } else { Settings::before() };
        // até a 0.7.0 o texto no alto vinha desligado, e um clique sem querer calava a digitação: uma vez só, os dois voltam ao normal
        let new = get("texto-no-alto-1").is_none();
        let settings = Settings {
            translate_to: get("traduzir-para").filter(|l| LANGS.iter().any(|x| x.0 == l)).unwrap_or_default(),
            translate_gpu: cfg!(feature = "translation-cuda") && get("traduzir-gpu").as_deref() == Some("true"),
            processor: ditado::kirinki::Processor::parse(get("processamento-kirinki").as_deref()),
            kirinki: get("reconhecedor").as_deref() == Some(models::KIRINKI.key),
            lang: get("lingua").filter(|l| LANGS.iter().any(|x| x.0 == l)).unwrap_or_else(|| t::current().initial_dictation().into()),
            mic: get("microfone").filter(|m| !m.is_empty()),
            // o som do PC começa sempre desligado: com ele o ditado não digita, e é fácil esquecer ligado
            hear: [true, false],
            type_out: (!cfg!(feature = "teste") || std::env::var_os("DITADO_DIGITAR").is_some()) && (new || get("digitar").is_none_or(|v| v == "true")),
            preview: new || get("texto-no-anel").is_none_or(|v| v == "true"),
            sounds: get("sons").and_then(|k| chime::SETS.iter().position(|s| s.key == k)).unwrap_or(normal.sounds),
            volume: share("volume-dos-sons").unwrap_or(normal.volume),
            during: get("durante").and_then(|k| CHOICES.iter().find(|c| c.1 == k)).map_or(normal.during, |c| c.0),
            share: share("abaixar-para").unwrap_or(normal.share),
            ring: get("anel").and_then(|k| STYLES.iter().find(|s| s.1 == k)).map_or(normal.ring, |s| s.0),
            glow: Look {
                dots: get("luz-aparencia").is_some_and(|v| v == "pontilhado"),
                palette: get("luz-cores").and_then(|k| if k == "minhas" { Some(MINE) } else { PALETTES.iter().position(|p| p.0 == k) }).unwrap_or(normal.glow.palette),
                gain: share("luz-sensibilidade").unwrap_or(normal.glow.gain),
                reach: share("luz-alcance").unwrap_or(normal.glow.reach),
                speed: share("luz-velocidade").unwrap_or(normal.glow.speed),
                mine: get("minhas-cores").and_then(|v| colors_of(&v)).unwrap_or(normal.glow.mine),
            },
            glass: Glass {
                // até a 0.7.1 só havia preto e vidro, em "vidro"; e o "vidro-atras" de lá vinha ligado sem ninguém escolher
                back: match get("fundo") {
                    Some(k) => BACKS.iter().find(|b| b.1 == k).map_or(normal.glass.back, |b| b.0),
                    None if get("vidro").is_some_and(|v| v == "true") => Back::Glass,
                    None => normal.glass.back,
                },
                around: get("vidro-na-animacao").is_some_and(|v| v == "true"),
                over: get("texto-por-cima").is_some_and(|v| v == "true"),
                blur: share("vidro-desfoque").unwrap_or(normal.glass.blur),
                bend: share("vidro-distorcao").unwrap_or(normal.glass.bend),
                tint: share("vidro-tom").unwrap_or(normal.glass.tint),
            },
            fixer: get("corretor").filter(|k| [models::NONE, models::FILE].contains(&k.as_str()) || Kind::find(k).is_some()).unwrap_or_else(|| if first && welcome::APPLE { models::NONE.into() } else { normal.fixer }),
            fixer_file: get("corretor-arquivo").filter(|p| !p.is_empty()).map(PathBuf::from),
            open_listening: get("abrir-ouvindo").is_none_or(|v| v == "true"),
            // O Dev antigo salvava a bandeja ligada mesmo sem uma escolha. Mude o padrão só uma vez.
            tray: if CURRENT == Profile::Dev && get("bandeja-dev-1").is_none() {
                normal.tray
            } else {
                get("bandeja").map_or(normal.tray, |v| v == "true")
            },
        };
        let offer_model = welcome::offer(first);
        let listen = !offer_model && settings.open_listening;
        #[cfg(windows)]
        quiet::watch(win::data_dir().join("volumes.txt"));
        let dir = CURRENT.history();
        let lib = Library { dir };
        let items = lib.load();
        let sel = items.first().map_or(Sel::None, |i| Sel::Item(i.id.clone()));
        let view: Shared = Arc::new(Mutex::new(View::new(settings, items)));
        let ctx = context.clone();
        let engine = Engine::start(view.clone(), lib, move || ctx.request_repaint());

        #[cfg(windows)]
        let hwnd = {
            let hwnd = match cc.window_handle().map(|h| h.as_raw()) {
                Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
                _ => 0,
            };
            win::round_corners(hwnd);
            win::fit(hwnd);
            if std::env::args().any(|a| a == win::MINIMIZED) {
                tray::cloak(hwnd, true); // `logic` tira, quando ela já estiver minimizada
            }
            let wake = context.clone();
            let on = lock(&view).settings.tray;
            tray::watch(hwnd, on, move || wake.request_repaint());
            hwnd
        };
        hold::DOUBLE_TAP.store(get("toque-duplo").is_none_or(|v| v == "true"), Relaxed);
        if hold::available() {
            hold::watch(engine.clone());
        }
        let (e, ctx) = (engine.clone(), context.clone());
        GlobalHotKeyEvent::set_event_handler(Some(move |ev: GlobalHotKeyEvent| {
            if ev.state() == HotKeyState::Pressed && LISTENS.load(Relaxed) {
                e.send(Cmd::Toggle);
                ctx.request_repaint();
            }
        }));
        let mut player = Player::default();
        player.speed = get("velocidade").and_then(|s| s.parse().ok()).filter(|&s: &usize| s < ditado::player::SPEEDS.len()).unwrap_or(0);
        let mut app = App {
            view,
            engine,
            player,
            hotkey: None,
            hotkeys: None,
            shortcuts: None,
            #[cfg(windows)]
            hwnd,
            mics: engine::mics(),
            sel,
            sidebar: get("lista").is_none_or(|v| v == "true"),
            theme,
            finding: false,
            focus_find: false,
            reveal_entry: false,
            query: String::new(),
            found: Vec::new(),
            searched: (String::new(), 0),
            renaming: None,
            scroll_to: None,
            copied: None,
            waveform: Waveform::default(),
            prefs,
            offer_model,
            strip: strip::Strip::default(),
            was_live: false,
            was_focused: true,
            opened: channel(),
        };
        app.listen(listen);
        app
    }

    fn listen(&mut self, on: bool) {
        if !hold::available() || self.offer_model || on == LISTENS.load(Relaxed) {
            return;
        }
        let key = |code| HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), code);
        if on {
            // Scripted tests have their own fake Alt and must not register desktop shortcuts.
            if !cfg!(feature = "teste") || std::env::var_os("DITADO_TEST_LEASE").is_some() {
                self.shortcuts = win::ShortcutLease::acquire();
                if self.shortcuts.is_none() {
                    lock(&self.view).say(t::SHORTCUT_OWNER.get());
                    return;
                }
            }
            if !cfg!(feature = "teste") {
                self.hotkeys = GlobalHotKeyManager::new().ok();
                self.hotkey = self.hotkeys.as_ref().and_then(|m| {
                    HOTKEYS.iter().find(|k| m.register(key(k.1)).is_ok()).map(|k| k.0)
                });
                if self.hotkey.is_none() {
                    lock(&self.view).say(t::KEY_BUSY.with_key());
                }
            }
            LISTENS.store(true, Relaxed);
        } else {
            LISTENS.store(false, Relaxed);
            if let Some(manager) = self.hotkeys.take()
                && let Some((_, code)) = HOTKEYS.iter().find(|k| Some(k.0) == self.hotkey)
            {
                let _ = manager.unregister(key(*code));
            }
            self.hotkey = None;
            self.shortcuts = None;
        }
        #[cfg(windows)]
        tray::sync();
    }

    fn act(&mut self, ctx: &egui::Context, a: Act) {
        let lib = self.engine.lib.clone();
        let say = |r: Result<(), String>| {
            if let Err(e) = r {
                lock(&self.view).say(e);
            }
        };
        match a {
            Act::Send(c) => {
                self.prefs.turn(false); // quem clica em gravar quer ver o texto
                self.engine.send(c);
            }
            Act::Prefs(on) => {
                self.finding = false;
                self.prefs.turn(on);
            }
            Act::Listen(on) => self.listen(on),
            #[cfg(windows)]
            Act::Say(s) => lock(&self.view).say(s),
            Act::Kirinki(on) => {
                let ctx = ctx.clone();
                ditado::kirinki::select(self.view.clone(), on, move || ctx.request_repaint());
            }
            Act::Fixer(key) => {
                let mut v = lock(&self.view);
                v.settings.fixer = key.into();
                fix::open(models::chosen(&v.settings));
            }
            Act::FixerFile => {
                let (view, ctx) = (self.view.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let d = rfd::FileDialog::new().set_title(t::CHOOSE_CORRECTION.get()).add_filter(t::VOICE_FILE.get(), &["gguf"]);
                    if let Some(p) = d.pick_file() {
                        let mut v = lock(&view);
                        (v.settings.fixer, v.settings.fixer_file) = (models::FILE.into(), Some(p));
                        fix::open(models::chosen(&v.settings));
                    }
                    ctx.request_repaint();
                });
            }
            Act::Fetch(key) => {
                if let Some(k) = Kind::find(key).or_else(|| ditado::translate::find(key)).or_else(|| [&models::KIRINKI, &models::COREML].into_iter().find(|k| k.key == key)) {
                    let ctx = ctx.clone();
                    models::fetch(k, self.view.clone(), move || ctx.request_repaint());
                }
            }
            Act::StopFetch => {
                if let Some(f) = lock(&self.view).fetch.take() {
                    f.stop.store(true, Relaxed);
                }
            }
            Act::Forget(key) if key.starts_with("opus-") => {
                if let Some(k) = ditado::translate::find(key) {
                    lock(&self.view).settings.translate_to.clear();
                    let ctx = ctx.clone();
                    std::thread::spawn(move || {
                        let paths = std::iter::once(k).chain(ditado::translate::extras(k)).filter_map(Kind::path).collect::<Vec<_>>();
                        win::trash(&paths);
                        ctx.request_repaint();
                    });
                }
            }
            Act::Forget(key) if key == models::COREML.key => {
                if let Some(p) = models::COREML.path() {
                    fix::erase(p);
                }
                lock(&self.view).settings.processor = ditado::kirinki::Processor::Cpu;
                let ctx = ctx.clone();
                ditado::kirinki::select(self.view.clone(), true, move || ctx.request_repaint());
            }
            Act::Forget(key) if key == models::KIRINKI.key => {
                ditado::kirinki::select(self.view.clone(), false, || {});
                for kind in [&models::KIRINKI, &models::COREML] {
                    if let Some(p) = kind.path() {
                        fix::erase(p);
                    }
                }
            }
            Act::Forget(key) => {
                let mut v = lock(&self.view);
                if v.settings.fixer == key {
                    v.settings.fixer = models::NONE.into();
                    fix::open(None);
                }
                if let Some(p) = Kind::find(key).and_then(Kind::path) {
                    fix::erase(p);
                }
            }
            Act::OpenDialog => {
                let (tx, ctx) = (self.opened.0.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let kinds = ["mp3", "wav", "m4a", "ogg", "opus", "flac", "aac", "wma", "mp4", "mkv", "mov", "webm", "avi"];
                    let d = rfd::FileDialog::new().set_title(t::OPEN_MEDIA.get()).add_filter(t::MEDIA.get(), &kinds).add_filter(t::ALL_FILES.get(), &["*"]);
                    let _ = tx.send(d.pick_files().unwrap_or_default());
                    ctx.request_repaint();
                });
            }
            Act::Open(files) => {
                self.prefs.turn(false);
                for f in files.into_iter().filter(|f| f.is_file()) {
                    self.sel = Sel::Job(self.engine.add(f, None, None));
                }
            }
            Act::Select(s) => {
                self.prefs.turn(false);
                if self.sel != s {
                    self.sel = s;
                    self.reveal_entry = true;
                    self.scroll_to = Some(0);
                }
                if let Sel::Item(id) = &self.sel
                    && let Some((_, Some(f))) = self.found.iter().find(|f| f.0 == *id)
                {
                    self.scroll_to = Some(f.para);
                }
            }
            Act::StartRename(id) => {
                let title = lock(&self.view).items.iter().find(|i| i.id == id).map(|i| i.title.clone());
                self.renaming = title.map(|t| (id, t, true));
                self.sidebar = true;
                self.reveal_entry = true;
            }
            Act::Rename(id, title) => {
                if !title.trim().is_empty() {
                    say(lib.rename(&id, &title));
                    self.refresh();
                }
            }
            Act::Delete(id) => {
                if self.player.id == id {
                    self.player.pause(); // o Windows não apaga um arquivo aberto
                }
                let item = lock(&self.view).items.iter().find(|i| i.id == id).cloned();
                if let Some(item) = item {
                    let r = lib.delete(&item);
                    let mut v = lock(&self.view);
                    match r {
                        Ok(()) => {
                            let at = v.items.iter().position(|i| i.id == id).unwrap_or(0);
                            v.items.retain(|i| i.id != id);
                            self.sel = v.items.get(at.min(v.items.len().saturating_sub(1))).map_or(Sel::None, |i| Sel::Item(i.id.clone()));
                            v.say(t::TRASHED.get());
                        }
                        Err(e) => v.say(e),
                    }
                }
            }
            Act::Again(id, lang) => {
                let audio = lock(&self.view).items.iter().find(|i| i.id == id).and_then(|i| i.audio.clone());
                match audio {
                    Some(a) => {
                        self.engine.add(a, Some(id), Some(lang.into()));
                    }
                    None => say(Err(t::NO_AUDIO.get().into())),
                }
            }
            Act::Copy(id, times) => {
                let t = lock(&self.view).items.iter().find(|i| i.id == id).map(|i| i.text(times));
                if let Some(t) = t {
                    ctx.copy_text(t);
                    self.copied = Some(Instant::now());
                }
            }
            Act::Reveal(id) => win::show_in_folder(&lib.path(&id)),
            Act::PlayPause if self.player.playing() => self.player.pause(),
            Act::PlayPause => {
                let r = self.player.play();
                say(r);
            }
            Act::PlayFrom(at) => {
                self.player.pause();
                let r = self.player.seek(at).and_then(|_| self.player.play());
                say(r);
            }
            Act::Seek(at) => {
                let r = self.player.seek(at);
                say(r);
            }
            Act::Speed => {
                let r = self.player.next_speed();
                say(r);
            }
            Act::DropJob(key) => {
                lock(&self.view).jobs.retain(|j| j.key != key);
                if self.sel == Sel::Job(key) {
                    self.sel = Sel::Import;
                }
            }
            Act::Retry(key) => {
                let job = {
                    let mut v = lock(&self.view);
                    let index = v.jobs.iter().position(|j| j.key == key && matches!(j.state, JobState::Failed(_)));
                    index.map(|i| v.jobs.remove(i))
                };
                if let Some(job) = job {
                    self.sel = Sel::Job(self.engine.add(job.path, job.id, job.lang));
                }
            }
            Act::Theme => {
                let light = ctx.theme() == egui::Theme::Dark;
                self.theme = Some(light);
                ctx.set_theme(theme_of(light));
            }
            Act::Sidebar => {
                if self.prefs.open {
                    self.prefs.collapsed = !self.prefs.collapsed;
                } else {
                    self.sidebar = !self.sidebar;
                }
            }
            Act::Find(on) => {
                if on {
                    self.prefs.turn(false);
                }
                self.finding = on;
                self.focus_find = on;
                self.sidebar |= on;
                if !on {
                    self.query.clear();
                }
            }
        }
    }

    /// Lê a pasta de novo: alguém pode ter editado, apagado ou posto um arquivo lá.
    fn refresh(&mut self) {
        let mut v = lock(&self.view); // preso durante a leitura, para uma gravação que termina agora não sumir da lista
        v.items = self.engine.lib.load();
        drop(v);
        self.searched.1 = usize::MAX;
    }

    /// Mantém escolhido algo que existe, e segue o que acabou de começar ou terminar.
    fn follow(&mut self, v: &mut View) {
        let live = v.now.is_some();
        if live && !self.was_live {
            self.sel = Sel::Now;
            self.reveal_entry = true;
            self.player.pause(); // senão o som do PC ouviria a própria gravação
        }
        self.was_live = live;
        if let Some(id) = v.fresh.take()
            && self.renaming.is_none()
            && (self.query.is_empty() || matches!(self.sel, Sel::Now | Sel::Job(_)))
        {
            self.sel = Sel::Item(id);
            self.reveal_entry = true;
            self.scroll_to = Some(0);
        }
        let there = match &self.sel {
            Sel::None | Sel::Import => true,
            Sel::Now => live,
            Sel::Item(id) => v.items.iter().any(|i| i.id == *id),
            Sel::Job(k) => v.jobs.iter().any(|j| j.key == *k),
        };
        if !there {
            self.sel = v.items.first().map_or(Sel::None, |i| Sel::Item(i.id.clone()));
        }
        match &self.sel {
            Sel::Item(id) if !live => {
                if let Some(i) = v.items.iter().find(|i| i.id == *id) {
                    self.player.take(&i.id, i.audio.as_deref(), i.secs);
                }
            }
            _ => self.player.take("", None, 0.0),
        }
        self.player.tick();
        let now = (self.query.trim().to_string(), v.items.iter().map(|i| i.paras.len() + 1).sum());
        if self.searched != now {
            self.found = if now.0.is_empty() { Vec::new() } else { v.items.iter().filter_map(|i| Some((i.id.clone(), search(i, &now.0)?))).collect() };
            // mostra o primeiro achado enquanto a pessoa digita
            if self.searched.0 != now.0 && let Some((id, f)) = self.found.first() {
                self.sel = Sel::Item(id.clone());
                self.reveal_entry = true;
                self.scroll_to = Some(f.as_ref().map_or(0, |f| f.para));
            }
            self.searched = now;
        }
    }

    fn keys(&mut self, ctx: &egui::Context, v: &View, acts: &mut Vec<Act>) {
        let (ctrl, plain) = (egui::Modifiers::CTRL, egui::Modifiers::NONE);
        let typing = ctx.egui_wants_keyboard_input();
        let menu = Popup::is_any_open(ctx);
        ctx.input_mut(|i| {
            if i.consume_key(ctrl, Key::F) {
                acts.push(Act::Find(true));
            }
            if i.consume_key(ctrl, Key::O) {
                acts.push(Act::OpenDialog);
            }
            if i.consume_key(ctrl, Key::B) {
                acts.push(Act::Sidebar);
            }
            if !menu && self.finding && self.renaming.is_none() && i.consume_key(plain, Key::Escape) {
                acts.push(Act::Find(false));
            }
            if i.consume_key(ctrl, Key::Comma) {
                acts.push(Act::Prefs(!self.prefs.open));
            }
            if !menu && self.prefs.open && self.renaming.is_none() && !self.finding && i.consume_key(plain, Key::Escape) && !self.prefs.back() {
                acts.push(Act::Prefs(false));
            }
            if typing || menu || self.prefs.open {
                return;
            }
            let list: Vec<&Item> = v.items.iter().filter(|i| self.searched.0.is_empty() || self.found.iter().any(|f| f.0 == i.id)).collect();
            if let Sel::Item(id) = &self.sel {
                let at = list.iter().position(|i| i.id == *id).unwrap_or(0);
                if i.consume_key(plain, Key::ArrowDown) && let Some(n) = list.get(at + 1) {
                    acts.push(Act::Select(Sel::Item(n.id.clone())));
                }
                if i.consume_key(plain, Key::ArrowUp) && at > 0 {
                    acts.push(Act::Select(Sel::Item(list[at - 1].id.clone())));
                }
                if i.consume_key(plain, Key::F2) {
                    acts.push(Act::StartRename(id.clone()));
                }
                if i.consume_key(plain, Key::Delete) {
                    acts.push(Act::Delete(id.clone()));
                }
                if self.player.has_sound() {
                    if i.consume_key(plain, Key::Space) {
                        acts.push(Act::PlayPause);
                    }
                    for (key, by) in [(Key::ArrowLeft, -5.0), (Key::ArrowRight, 5.0)] {
                        if i.consume_key(plain, key) {
                            acts.push(Act::Seek(self.player.at() + by));
                        }
                    }
                }
            }
        });
    }

    /// Sem a barra do Windows, a janela cuida sozinha de mover, esticar e fechar.
    fn chrome(ui: &mut Ui, all: Rect, pal: Palette) {
        let ctx = ui.ctx().clone();
        let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let bar = ui.interact(Rect::from_min_size(all.min, vec2(all.width(), TOP)), ui.scope_id().with("barra"), Sense::click_and_drag());
        if bar.drag_started_by(egui::PointerButton::Primary) {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if bar.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!max));
        }
        for (i, which, name, cmd) in [
            (0.0, Icon::Close, t::CLOSE.get(), ViewportCommand::Close),
            (1.0, if max { Icon::Restore } else { Icon::Maximize }, if max { t::RESTORE.get() } else { t::MAXIMIZE.get() }, ViewportCommand::Maximized(!max)),
            (2.0, Icon::Minimize, t::MINIMIZE.get(), ViewportCommand::Minimized(true)),
        ] {
            if icon_button(ui, pos2(all.right() - 26.0 - 34.0 * i, all.top() + TOP / 2.0), which, name, pal.quiet, pal.paper, true).clicked() {
                ctx.send_viewport_cmd(cmd);
            }
        }
        if max {
            return;
        }
        let Some(m) = ctx.input(|i| i.pointer.hover_pos()) else { return };
        use egui::{CursorIcon as C, viewport::ResizeDirection as D};
        let (l, r, t, b) = (m.x < all.left() + 5.0, m.x > all.right() - 5.0, m.y < all.top() + 5.0, m.y > all.bottom() - 5.0);
        let (dir, cursor) = match (l, r, t, b) {
            (true, _, true, _) => (D::NorthWest, C::ResizeNwSe),
            (_, true, _, true) => (D::SouthEast, C::ResizeNwSe),
            (_, true, true, _) => (D::NorthEast, C::ResizeNeSw),
            (true, _, _, true) => (D::SouthWest, C::ResizeNeSw),
            (true, ..) => (D::West, C::ResizeHorizontal),
            (_, true, ..) => (D::East, C::ResizeHorizontal),
            (_, _, true, _) => (D::North, C::ResizeVertical),
            (.., true) => (D::South, C::ResizeVertical),
            _ => return,
        };
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }

    /// Língua, digitar, claro/escuro, microfone e som do PC. `right` é onde a fila termina.
    fn switches(&mut self, ui: &mut Ui, right: f32, y: f32, v: &mut View, pal: Palette, acts: &mut Vec<Act>) {
        let hear = v.settings.hear;
        let live = v.now.is_some();
        let speaker = right - ICON / 2.0 + if cfg!(windows) { 0. } else { ICON };
        let arrow = speaker - ICON / 2.0 - 8.0;
        let mic = arrow - 6.0 - ICON / 2.0;
        for (side, x, on, off, name) in [(MIC, mic, Icon::Mic, Icon::MicOff, t::MICROPHONE.get()), (PC, speaker, Icon::Speaker, Icon::SpeakerOff, t::PC_AUDIO.get())] {
            if side == PC && !cfg!(windows) { continue; }
            // um dos dois fica sempre ligado: alguma coisa tem de ser ouvida
            let alone = hear[side] && !hear[1 - side];
            let tip = match (hear[side], alone) {
                (true, true) => t::fmt!("{name} ligado. Para desligar, ligue o outro antes", "{name} is on. Enable the other source before turning this one off.", "{name} en uso. Activa la otra fuente antes de apagar esta.", "{name}已开启。请先开启另一个音源。"),
                (true, false) => t::fmt!("{name} ligado", "{name} is on", "{name} en uso", "{name}已开启"),
                (false, _) if side == PC => t::PC_OFF.get().into(),
                (false, _) => t::fmt!("{name} desligado", "{name} is off", "{name} sin usar", "{name}已关闭"),
            };
            let color = if hear[side] { pal.ink } else { pal.quiet };
            if icon_button(ui, pos2(x, y), if hear[side] { on } else { off }, &tip, color, pal.paper, true).clicked() && !alone {
                v.settings.hear[side] = !hear[side];
            }
        }
        let r = Rect::from_center_size(pos2(arrow, y), vec2(14.0, ICON));
        let open = hot(ui, r, if live { "" } else { t::PICK_MIC.get() }, !live);
        icon(ui.painter(), Icon::Chevron, r.center(), 8.0, if open.hovered() && !live { pal.ink } else { pal.quiet }, pal.paper);
        microphone_menu(&open, &mut self.mics, v);
        let dark = ui.ctx().theme() == egui::Theme::Dark;
        let mut x = mic - ICON - 2.0;
        if icon_button(ui, pos2(x, y), if dark { Icon::Sun } else { Icon::Moon }, if dark { t::LIGHT_MODE.get() } else { t::DARK_MODE.get() }, pal.quiet, pal.paper, true).clicked() {
            acts.push(Act::Theme);
        }
        x -= ICON + 2.0;
        let on = hold::available() && v.settings.type_out;
        let tip = if !hold::available() { t::WAYLAND.get() } else if on { t::TYPING_ON.get() } else { t::TYPING_OFF.get() };
        if icon_button(ui, pos2(x, y), if on { Icon::Keyboard } else { Icon::KeyboardOff }, tip, if on { pal.ink } else { pal.quiet }, pal.paper, true).clicked() && hold::available() {
            v.settings.type_out = !on;
        }
        x -= ICON + 2.0;
        let r = Rect::from_center_size(pos2(x, y), Vec2::splat(ICON));
        let lang = hot(ui, r, if live { "" } else { t::DICTATION_LANGUAGE.get() }, !live);
        if lang.hovered() && !live {
            ui.painter().rect_filled(r, CORNERS, pal.fill);
        }
        line_at(ui.painter(), r.center(), Align2::CENTER_CENTER, text(&v.settings.lang.to_uppercase(), 12.0, SEMI, if live { pal.quiet } else { pal.ink }), ICON);
        language_menu(&lang, v);
    }

    fn rename(&mut self, ui: &mut Ui, r: Rect, acts: &mut Vec<Act>) {
        let Some((id, title, new)) = &mut self.renaming else { return };
        let out = ui.scope_builder(UiBuilder::new().max_rect(r), |ui| egui::TextEdit::singleline(title).id_salt("nome").frame(egui::Frame::NONE).desired_width(r.width()).show(ui)).inner;
        if *new {
            *new = false;
            out.response.request_focus();
            let mut state = out.state;
            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(title.chars().count()))));
            state.store(ui.ctx(), out.response.id);
        } else if out.response.lost_focus() {
            if !ui.input(|i| i.key_pressed(Key::Escape)) {
                acts.push(Act::Rename(id.clone(), title.clone()));
            }
            self.renaming = None;
        }
    }
}

/// A mesma seleção no início, nas preferências e ao importar.
pub fn language_picker(ui: &Ui, r: Rect, v: &mut View) {
    let name = LANGS.iter().find(|l| l.0 == v.settings.lang).map_or(t::PORTUGUESE.get(), |l| l.1.get());
    let b = dropdown(ui, r, t::DICTATION_LANGUAGE.get(), name, v.now.is_none());
    language_menu(&b, v);
}

fn language_menu(b: &egui::Response, v: &mut View) {
    if v.now.is_none() {
        Popup::menu(b).show(|ui| {
            for (code, name) in LANGS {
                let name = name.get();
                if choice(ui, v.settings.lang == code, name) {
                    v.settings.lang = code.into();
                }
            }
        });
    }
}

/// Um só seletor de dispositivo para a barra e a página de ditado.
pub(crate) fn microphone_menu(open: &egui::Response, mics: &mut Vec<(String, String)>, v: &mut View) {
    if v.now.is_some() {
        return;
    }
    if open.clicked() {
        *mics = engine::mics();
    }
    Popup::menu(open).show(|ui| {
        let now = &mut v.settings.mic;
        if choice(ui, now.is_none(), t::SYSTEM_DEFAULT.get()) {
            *now = None;
        }
        for (id, name) in mics.iter() {
            if choice(ui, now.as_deref() == Some(id), name) {
                *now = Some(id.clone());
            }
        }
    });
}

/// "ff3c78 ffaa28 ..." de volta em cores. Nada se não forem quatro.
fn colors_of(s: &str) -> Option<[[u8; 3]; 4]> {
    let one = |h: &str| u32::from_str_radix(h, 16).ok().filter(|_| h.len() == 6).map(|v| [(v >> 16) as u8, (v >> 8) as u8, v as u8]);
    s.split(' ').map(one).collect::<Option<Vec<_>>>()?.try_into().ok()
}

fn theme_of(light: bool) -> egui::ThemePreference {
    if light { egui::ThemePreference::Light } else { egui::ThemePreference::Dark }
}

pub fn choice(ui: &mut Ui, on: bool, name: &str) -> bool {
    let r = ui.add(egui::Button::new(name).min_size(vec2(170.0, 26.0)).right_text(" "));
    if on {
        icon(ui.painter(), Icon::Check, r.rect.right_center() - vec2(14.0, 0.0), 11.0, ui.visuals().text_color(), egui::Color32::TRANSPARENT);
    }
    if r.clicked() {
        ui.close();
    }
    r.clicked()
}

pub fn item_menu(ui: &mut Ui, i: &Item, acts: &mut Vec<Act>) {
    ui.set_min_width(200.0);
    ui.spacing_mut().interact_size.y = 28.0;
    let id = || i.id.clone();
    if ui.button(t::COPY.get()).clicked() {
        acts.push(Act::Copy(id(), false));
    }
    if ui.button(t::COPY_TIMES.get()).clicked() {
        acts.push(Act::Copy(id(), true));
    }
    if ui.button(t::RENAME.get()).clicked() {
        acts.push(Act::StartRename(id()));
    }
    if ui.button(t::REVEAL.get()).clicked() {
        acts.push(Act::Reveal(id()));
    }
    if i.audio.is_some() {
        ui.menu_button(t::TRANSCRIBE_AGAIN.get(), |ui| {
            for (code, name) in LANGS {
                let name = name.get();
                if ui.button(name).clicked() {
                    acts.push(Act::Again(id(), code));
                }
            }
        });
    }
    ui.separator();
    if ui.button(t::MOVE_TRASH.get()).clicked() {
        acts.push(Act::Delete(id()));
    }
}

impl eframe::App for App {
    #[cfg(feature = "teste")]
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if raw.viewport_id != egui::ViewportId::ROOT {
            return;
        }
        match crate::script::play(raw).as_deref() {
            Some("gravar") => self.engine.send(Cmd::Toggle),
            Some("listen=0") => self.listen(false),
            Some("listen=1") => self.listen(true),
            Some(a) if a.starts_with("alt=") => ditado::hold::FAKE.store(a[4..].parse().unwrap(), std::sync::atomic::Ordering::Relaxed),
            Some("abrir") => self.act(ctx, Act::Open(vec![std::env::var_os("DITADO_ARQUIVO").unwrap().into()])),
            _ => {}
        }
    }

    fn save(&mut self, s: &mut dyn eframe::Storage) {
        let v = lock(&self.view).settings.clone();
        self.prefs.updates.save(s);
        s.set_string("ui-language", self.prefs.language.map_or("", t::Language::code).into());
        s.set_string("lingua", v.lang);
        s.set_string("traduzir-para", v.translate_to);
        s.set_string("traduzir-gpu", v.translate_gpu.to_string());
        s.set_string("microfone", v.mic.unwrap_or_default());
        s.set_string("digitar", v.type_out.to_string());
        s.set_string("texto-no-alto-1", "true".into());
        s.set_string("texto-no-anel", v.preview.to_string());
        s.set_string("lista", self.sidebar.to_string());
        if let Some(t) = self.theme {
            s.set_string("claro", t.to_string());
        }
        s.set_string("velocidade", self.player.speed.to_string());
        s.set_string("sons", chime::SETS[v.sounds].key.into());
        s.set_string("volume-dos-sons", v.volume.to_string());
        s.set_string("durante", CHOICES.iter().find(|c| c.0 == v.during).unwrap().1.into());
        s.set_string("abaixar-para", v.share.to_string());
        s.set_string("anel", STYLES.iter().find(|s| s.0 == v.ring).unwrap().1.into());
        s.set_string("luz-aparencia", if v.glow.dots { "pontilhado" } else { "brilho" }.into());
        s.set_string("luz-cores", PALETTES.get(v.glow.palette).map_or("minhas", |p| p.0).into());
        s.set_string("luz-sensibilidade", v.glow.gain.to_string());
        s.set_string("luz-alcance", v.glow.reach.to_string());
        s.set_string("luz-velocidade", v.glow.speed.to_string());
        s.set_string("minhas-cores", v.glow.mine.map(|c| format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2])).join(" "));
        s.set_string("fundo", BACKS.iter().find(|b| b.0 == v.glass.back).unwrap().1.into());
        s.set_string("vidro-na-animacao", v.glass.around.to_string());
        s.set_string("texto-por-cima", v.glass.over.to_string());
        s.set_string("vidro-desfoque", v.glass.blur.to_string());
        s.set_string("vidro-distorcao", v.glass.bend.to_string());
        s.set_string("vidro-tom", v.glass.tint.to_string());
        s.set_string("processamento-kirinki", v.processor.key().into());
        s.set_string("reconhecedor", if v.kirinki { models::KIRINKI.key } else { "tinyasr" }.into());
        s.set_string("corretor", v.fixer);
        s.set_string("corretor-arquivo", v.fixer_file.map_or(String::new(), |p| p.to_string_lossy().into_owned()));
        s.set_string("bandeja", v.tray.to_string());
        if CURRENT == Profile::Dev {
            s.set_string("bandeja-dev-1", "true".into());
        }
        s.set_string("abrir-ouvindo", v.open_listening.to_string());
        s.set_string("toque-duplo", hold::DOUBLE_TAP.load(Relaxed).to_string());
    }

    /// Fechando no meio de um ditado, o volume dos outros programas não pode ficar baixo.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        #[cfg(windows)]
        quiet::finish();
        #[cfg(windows)]
        tray::remove();
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(windows)]
        if tray::take_toggle() {
            let resume = !LISTENS.load(Relaxed);
            self.listen(resume);
            if resume && !LISTENS.load(Relaxed) {
                tray::front(self.hwnd);
            }
        }
        self.prefs.updates.poll(ctx);
        #[cfg(feature = "teste")]
        ctx.request_repaint_after(Duration::from_millis(16));
        #[cfg(windows)]
        let in_tray = {
            // o X e o Alt + F4 também mandam para a bandeja; sair é pelo menu do ícone
            if ctx.input(|i| i.viewport().close_requested()) && tray::keeps(self.hwnd) {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                tray::hide(self.hwnd);
            }
            // vale para o botão, o clique na barra de tarefas e o Windows + M
            if tray::iconic(self.hwnd) {
                // fechando minimizada, o tamanho guardado seria o do botão da barra de tarefas
                if tray::placed() || ctx.input(|i| i.viewport().close_requested()) {
                    tray::hide(self.hwnd);
                } else {
                    tray::cloak(self.hwnd, false);
                }
            }
            // minimizada, a janela ainda precisa cuidar do anel; o pedido redesenha na hora, então a espera é aqui
            tray::hidden(self.hwnd)
        };
        #[cfg(unix)]
        let in_tray = false;
        let hidden = ctx.input(|i| i.viewport().visible()) == Some(false) || in_tray;
        if hidden && (lock(&self.view).now.is_some() || self.strip.open) {
            std::thread::sleep(Duration::from_millis(14));
            ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let pal = palette(&ctx);
        #[cfg(windows)]
        let focused = win::is_foreground(self.hwnd);
        #[cfg(unix)]
        let focused = ctx.input(|i| i.focused);
        if focused && !self.was_focused {
            self.refresh();
        }
        self.was_focused = focused;
        let mut acts = Vec::new();
        if let Ok(files) = self.opened.1.try_recv() {
            acts.push(Act::Open(files));
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !dropped.is_empty() {
            acts.push(Act::Open(dropped));
        }

        let view = self.view.clone();
        let mut v = lock(&view);
        self.follow(&mut v);
        if v.phase != Phase::Broken && v.note.as_ref().is_some_and(|n| n.1.elapsed() > Duration::from_secs(7)) {
            v.note = None;
        }
        if v.note.is_some() || self.copied.is_some() {
            ctx.request_repaint_after(Duration::from_millis(300));
        }
        self.copied = self.copied.filter(|c| c.elapsed() < Duration::from_millis(1500));
        if !self.offer_model { self.keys(&ctx, &v, &mut acts); }

        let all = ui.max_rect();
        ui.painter().rect_filled(all, 0.0, pal.paper);
        Self::chrome(ui, all, pal);
        let show_sidebar = if self.prefs.open { !self.prefs.collapsed } else { self.sidebar };
        let t = ctx.animate_bool_with_time_and_easing(ui.scope_id().with("lateral"), show_sidebar, MOVE, egui::emath::easing::cubic_out);
        let width = (all.width() * 0.23).clamp(196., 264.);
        let side = Rect::from_min_size(all.min - vec2(width * (1. - t), 0.), vec2(width, all.height()));
        let sheet = Rect::from_min_max(pos2(side.right(), all.top()), all.max);
        let body = sheet.with_min_y(sheet.top() + TOP);
        if self.prefs.open {
            prefs::show(self, ui, body, &mut v, pal, &mut acts);
        } else {
            page::show(self, ui, body, &mut v, pal, &mut acts);
        }
        if t > 0. {
            self.side_panel(ui, side, &v, pal, &mut acts);
        }
        self.toolbar(ui, sheet, t, &mut v, pal, &mut acts);
        let note = match (&v.note, v.phase) {
            (Some(n), _) => Some(n.0.as_str()),
            (_, Phase::Loading) => Some(t::LOADING.get()),
            (_, Phase::Finishing) => Some(t::FINISHING.get()),
            _ => None,
        };
        if let Some(msg) = note {
            let mut job = text(msg, SMALL, MEDIUM, pal.ink);
            job.wrap.max_width = sheet.width().min(580.) - 64.;
            let g = ui.painter().layout_job(job);
            let h = if v.now.is_some() { 88. } else { 22. };
            let at = sheet.center_bottom() - vec2(0., h + g.size().y / 2.);
            let r = Rect::from_center_size(at, g.size() + vec2(28.,18.));
            panel(ui, r, pal.side, pal.edge);
            ui.painter().galley(at - g.size()/2., g, pal.ink);
        }
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            ui.painter().rect_filled(all, 0.0, pal.paper.gamma_multiply(0.85));
            line_at(ui.painter(), all.center(), Align2::CENTER_CENTER, text(t::DROP_TRANSCRIBE.get(), TITLE, SEMI, pal.ink), all.width());
        }
        let window = ctx.input(|i| i.viewport().maximized != Some(true));
        if window {
            ui.painter().rect_stroke(all, 8.0, (1.0, pal.line), egui::StrokeKind::Inside);
        }
        // com esta janela na frente o anel seria repetição
        let heard = if focused { None } else { strip::Heard::from(&v) };
        drop(v);
        strip::show(&mut self.strip, &ctx, heard);
        if self.offer_model && let Some(download) = welcome::show(&ctx, pal) {
            self.offer_model = false;
            acts.push(Act::Listen(lock(&view).settings.open_listening));
            if welcome::APPLE {
                if download {
                    if models::KIRINKI.path().is_some() {
                        acts.push(Act::Kirinki(true));
                    } else {
                        self.prefs.choose(prefs::Tab::Dictation);
                        acts.push(Act::Prefs(true));
                        acts.push(Act::Fetch(models::KIRINKI.key));
                    }
                }
            } else if download {
                self.prefs.choose(prefs::Tab::Correction);
                acts.push(Act::Prefs(true));
                acts.push(Act::Fetch(models::KINDS[0].key));
            } else {
                acts.push(Act::Fixer(models::NONE));
            }
        }
        for a in acts {
            self.act(&ctx, a);
            ctx.request_repaint();
        }
    }
}
