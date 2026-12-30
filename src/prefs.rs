//! Preferências da janela. As categorias editam as mesmas configurações usadas pelo motor.
use ditado::i18n as t;
use crate::app::{Act, App, choice, language_picker};
use crate::design::*;
use ditado::engine::{MIC, PC, Settings, View};
use ditado::fix::{self, State};
use ditado::hold::{self, LISTENS};
use ditado::models::{self, KINDS, Stage};
use ditado::quiet::{CHOICES, During};
use ditado::chime;
#[cfg(windows)]
use ditado::{tray, win};
use eframe::egui::{self, Align2, Key, Popup, Rect, Role, Sense, Stroke, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
mod appearance;
mod updates;

const PAD: f32 = 12.;
const LOW: f32 = 54.;
const HIGH: f32 = 66.;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    General,
    Dictation,
    #[default]
    Appearance,
    Correction,
    Sounds,
    Keys,
}

pub const TABS: [(Tab, t::Label, Icon); 6] = [
    (Tab::General, t::GENERAL, Icon::Gear),
    (Tab::Dictation, t::DICTATION, Icon::Mic),
    (Tab::Appearance, t::APPEARANCE, Icon::Colors),
    (Tab::Correction, t::CORRECTION, Icon::Spell),
    (Tab::Sounds, t::SOUNDS, Icon::Audio),
    (Tab::Keys, t::SHORTCUTS, Icon::Keyboard),
];

#[derive(Default)]
pub struct Prefs {
    pub open: bool,
    pub language: Option<t::Language>,
    pub updates: updates::Updates,
    pub collapsed: bool,
    pub tab: Tab,
    #[cfg(windows)]
    login: bool,
    playing: Option<(usize, Instant)>,
    preview: appearance::Preview,
}

impl Prefs {
    pub fn turn(&mut self, open: bool) {
        #[cfg(windows)]
        if open {
            self.login = win::opens_at_login();
        }
        self.open = open;
        self.collapsed = false;
        if !open {
            self.choose(self.tab);
        }
    }

    pub fn choose(&mut self, tab: Tab) {
        self.tab = tab;
        self.preview.reset();
        if self.playing.take().is_some() {
            chime::hush();
        }
    }

    pub fn back(&mut self) -> bool {
        self.tab == Tab::Appearance && self.preview.back()
    }
}

pub fn show(app: &mut App, ui: &mut Ui, sheet: Rect, v: &mut View, pal: Palette, acts: &mut Vec<Act>) {
    let area = column(sheet);
    let p = &mut app.prefs;
    // A barra de rolagem fica na margem, fora da coluna de controles.
    let mut child = ui.new_child(UiBuilder::new().max_rect(area.with_max_x(sheet.right() - 8.)).id_salt("configurações"));
    child.set_clip_rect(sheet);
    child.spacing_mut().item_spacing = egui::Vec2::ZERO;
    let mut scroll = egui::ScrollArea::vertical().auto_shrink([false; 2]).scroll_bar_rect(sheet.shrink2(vec2(7., 8.))).id_salt(p.tab);
    if p.preview.take_scroll_reset() {
        scroll = scroll.vertical_scroll_offset(0.);
    }
    scroll.show(&mut child, |ui| {
        ui.set_width(area.width());
        let head = slot(ui, 48.);
        let name = TABS.iter().find(|(t, _, _)| *t == p.tab).unwrap().1.get();
        label(ui, head, name, TITLE, 650., pal.ink);
        ui.add_space(if area.height() < 530. { 7. } else { 16. });
        match p.tab {
            Tab::General => general(p, ui, v, pal, acts),
            Tab::Dictation => dictation(p, &mut app.mics, ui, v, pal, acts),
            Tab::Appearance => p.preview.show(ui, head, &mut v.settings, area.height(), pal),
            Tab::Correction => {
                let intro = slot(ui, 26.);
                label(ui, intro, t::CORRECTION_HINT.get(), 14., REGULAR, pal.quiet);
                ui.add_space(18.);
                fixers(&v.settings, &v.fixer, v.fetch.as_ref(), ui, pal, acts);
            }
            Tab::Sounds => sounds(p, ui, &mut v.settings, pal),
            Tab::Keys => keys(ui, app.hotkey, pal),
        }
        ui.add_space(24.);
    });
}

fn general(p: &mut Prefs, ui: &mut Ui, v: &mut View, pal: Palette, acts: &mut Vec<Act>) {
    section(ui, t::INTERFACE.get(), pal);
    let r = setting(ui, t::THEME.get(), "", 202., false, pal);
    let mut dark = ui.ctx().theme() == egui::Theme::Dark;
    let old = dark;
    pair(ui, r, [t::LIGHT_THEME.get(), t::DARK_THEME.get()], &mut dark, pal);
    if old != dark {
        acts.push(Act::Theme);
    }
    let r = setting(ui, t::UI_LANGUAGE.get(), "", 200., true, pal);
    let selected = p.language.map_or(t::AUTO_LANGUAGE.get(), t::Language::name);
    let b = dropdown(ui, end_of(r, 192., 34.), t::UI_LANGUAGE.get(), selected, true);
    Popup::menu(&b).show(|ui| {
        for lang in std::iter::once(None).chain(t::LANGUAGES.map(Some)) {
            let name = lang.map_or(t::AUTO_LANGUAGE.get(), t::Language::name);
            if choice(ui, p.language == lang, name) {
                p.language = lang;
                t::select(lang);
                #[cfg(windows)]
                tray::sync();
                ui.ctx().request_repaint();
            }
        }
    });
    p.updates.show(ui, pal);
    if !hold::available() {
        ui.label(egui::RichText::new(t::WAYLAND.get()).size(14.).color(pal.quiet));
        return;
    }
    section(ui, t::STARTUP.get(), pal);
    #[cfg(windows)]
    {
        let on = p.login;
        if switch(ui, t::LOGIN.get(), t::LOGIN_HINT.get(), on, false, pal) {
            match win::open_at_login(!on) {
                Ok(()) => p.login = !on,
                Err(e) => acts.push(Act::Say(e)),
            }
        }
    }
    let set = &mut v.settings;
    if switch(ui, t::ENABLE_START.get(), &t::ENABLE_HINT.with_key(), set.open_listening, true, pal) {
        set.open_listening = !set.open_listening;
    }
    section(ui, t::BACKGROUND.get(), pal);
    #[cfg(windows)]
    if switch(ui, t::TRAY.get(), t::TRAY_HINT.get(), set.tray, false, pal) {
        set.tray = !set.tray;
        tray::set(set.tray);
    }
    let on = LISTENS.load(Relaxed);
    if switch(ui, &t::LISTEN_ALT.with_key(), t::LISTEN_HINT.get(), on, true, pal) {
        acts.push(Act::Listen(!on));
    }
}

fn dictation(p: &mut Prefs, mics: &mut Vec<(String, String)>, ui: &mut Ui, v: &mut View, pal: Palette, acts: &mut Vec<Act>) {
    section(ui, t::INPUT.get(), pal);
    for (index, name, tip) in [(MIC, t::MICROPHONE.get(), ""), (PC, t::PC_AUDIO.get(), t::INCLUDE_PC.get())] {
        if index == PC && !cfg!(windows) { continue; }
        let on = v.settings.hear[index];
        let alone = on && !v.settings.hear[1 - index];
        let hint = if alone { t::REQUIRE_SOURCE.get() } else { tip };
        if switch(ui, name, hint, on, index == PC, pal) && !alone {
            v.settings.hear[index] = !on;
        }
        if index == MIC && v.settings.hear[MIC] {
            let r = setting(ui, t::INPUT_DEVICE.get(), "", 242., true, pal);
            let name = v
                .settings
                .mic
                .as_ref()
                .map_or(t::SYSTEM_DEFAULT.get(), |id| mics.iter().find(|m| &m.0 == id).map_or(t::UNAVAILABLE_DEVICE.get(), |m| m.1.as_str()));
            let open = dropdown(ui, end_of(r, 232., 34.), t::MICROPHONE.get(), name, v.now.is_none());
            crate::app::microphone_menu(&open, mics, v);
        }
    }
    if fix::able() {
        section(ui, t::RECOGNIZER.get(), pal);
        recognizers(v, ui, pal, acts);
        if v.settings.kirinki {
            processing(v, ui, pal, acts);
        }
    }
    section(ui, t::TRANSCRIPT.get(), pal);
    let r = setting(ui, t::DICTATION_LANGUAGE.get(), "", 160., false, pal);
    language_picker(ui, end_of(r, 150., 34.), v);
    if hold::available() && switch(ui, t::TYPE_AT_CURSOR.get(), t::TYPE_HINT.get(), v.settings.type_out, true, pal) {
        v.settings.type_out = !v.settings.type_out;
    }
    let name = match v.settings.fixer.as_str() {
        _ if models::chosen(&v.settings).is_none() => t::NO_CORRECTION.get(),
        models::FILE => t::LOCAL_MODEL.get(),
        key => models::Kind::find(key).map_or(t::NO_CORRECTION.get(), |k| k.name),
    };
    let r = setting(ui, t::CORRECT_END.get(), name, 176., true, pal);
    if button(ui, end_of(r, 166., 36.), t::PICK_MODEL.get(), Some(Icon::Spell), false, true).clicked() {
        p.choose(Tab::Correction);
    }
    if hold::available() { translation(v, ui, pal, acts); }
}

const TRANSLATE_KEYS: &str = if cfg!(windows) { "Alt + Win" } else if cfg!(target_os = "macos") { "Option + Command" } else { "Alt + Super" };

fn translation(v: &mut View, ui: &mut Ui, pal: Palette, acts: &mut Vec<Act>) {
    use ditado::{engine::LANGS, translate};
    section(ui, t::TRANSLATION.get(), pal);
    let from = &v.settings.lang;
    let to = &mut v.settings.translate_to;
    let hint = format!("{} · {TRANSLATE_KEYS}", t::TRANSLATE_HOLD.get());
    let name = LANGS.iter().find(|(code, _)| *code == to && translate::pair(from, code).is_some())
        .map_or(t::OFF.get(), |(_, name)| name.get());
    let r = setting(ui, t::TRANSLATE_TO.get(), &hint, 160., false, pal);
    let menu = dropdown(ui, end_of(r, 150., 34.), t::TRANSLATE_TO.get(), name, v.now.is_none());
    Popup::menu(&menu).show(|ui| {
        if choice(ui, translate::pair(from, to).is_none(), t::OFF.get()) { to.clear(); }
        for (code, lang) in LANGS {
            if translate::pair(from, code).is_some() && choice(ui, to == code, lang.get()) {
                *to = code.into();
            }
        }
    });
    let Some(k) = translate::pair(from, to) else { return };
    let stage = v.fetch.as_ref().filter(|f| f.key == k.key).map(|f| &f.stage);
    let installed = translate::installed(k);
    let busy = v.fetch.as_ref().is_some_and(|f| !matches!(f.stage, Stage::Failed(_)));
    let size = (k.bytes + translate::extras(k).iter().map(|x| x.bytes).sum::<u64>()).div_ceil(1_000_000);
    let pair = format!("{} → {} · {size} MB", from.to_uppercase(), to.to_uppercase());
    let (hint, caption, act) = match stage {
        Some(Stage::Getting(p)) => (format!("{pair} · {:.0}%", p * 100.), t::CANCEL.get(), Act::StopFetch),
        Some(Stage::Checking) => (t::VERIFYING.get().into(), t::CANCEL.get(), Act::StopFetch),
        Some(Stage::Failed(e)) => (e.clone(), t::DOWNLOAD.get(), Act::Fetch(k.key)),
        None if installed => (pair, t::DELETE.get(), Act::Forget(k.key)),
        None => (pair, t::DOWNLOAD.get(), Act::Fetch(k.key)),
    };
    let title = if translate::extras(k).is_empty() { k.name } else { "OPUS-MT Big" };
    let r = setting(ui, title, &hint, 154., true, pal);
    let shared = installed && ditado::profile::CURRENT == ditado::profile::Profile::Dev;
    let can = !shared && (!busy || matches!(stage, Some(Stage::Getting(_))));
    if small_button(ui, r, if shared { t::SHARED_MODEL.get() } else { caption }, title, can, pal) {
        acts.push(act);
    }
    #[cfg(feature = "translation-cuda")]
    if switch(ui, t::TRANSLATE_GPU.get(), "NVIDIA CUDA", v.settings.translate_gpu, true, pal) {
        v.settings.translate_gpu = !v.settings.translate_gpu;
    }
}

fn keys(ui: &mut Ui, hotkey: Option<&str>, pal: Palette) {
    for (i, (what, key)) in [
        (t::HOLD_KEY.get(), if hold::available() { t::DICTATION_KEY } else { t::UNAVAILABLE.get() }),
        (t::TRANSLATE_HOLD.get(), if hold::available() { TRANSLATE_KEYS } else { t::UNAVAILABLE.get() }),
        (t::TOGGLE_RECORDING.get(), hotkey.unwrap_or(t::UNAVAILABLE.get())),
        (t::IMPORT.get(), "Ctrl+O"),
        (t::SEARCH.get(), "Ctrl+F"),
        (t::TOGGLE_SIDEBAR.get(), "Ctrl+B"),
        (t::TOGGLE_SETTINGS.get(), "Ctrl+,"),
        (t::PLAY_PAUSE.get(), t::SPACE.get()),
        (t::SEEK.get(), "←+→"),
        (t::BROWSE.get(), "↑+↓"),
        (t::RENAME_RECORDING.get(), "F2"),
        (t::MOVE_TRASH.get(), "Delete"),
    ]
    .into_iter()
    .enumerate()
    {
        let r = slot(ui, 48.);
        if i > 0 {
            ui.painter().hline(r.x_range(), r.top(), (1., pal.line));
        }
        label(ui, r, what, 14., MEDIUM, pal.ink);
        shortcut(ui, r, key, pal);
        if i == 0 && hold::available() {
            let on = hold::DOUBLE_TAP.load(Relaxed);
            if switch(ui, t::HANDS_FREE.get(), &t::DOUBLE_TAP_HINT.with_key(), on, true, pal) {
                hold::DOUBLE_TAP.store(!on, Relaxed);
            }
        }
    }
}

fn sounds(p: &mut Prefs, ui: &mut Ui, set: &mut Settings, pal: Palette) {
    if p.playing.is_some_and(|(_, end)| Instant::now() >= end) {
        p.playing = None;
    }
    section(ui, t::CUES.get(), pal);
    let r = setting(ui, t::CUE_VOLUME.get(), "", 218., false, pal);
    let shown = if set.volume > 0. { format!("{:.0}%", set.volume * 100.) } else { t::OFF.get().into() };
    if slider(ui, r, t::CUE_VOLUME.get(), &mut set.volume, 0., &shown, pal) {
        p.playing = None;
        chime::start(set.sounds, set.volume);
    }
    let r = setting(ui, t::CUE_SOUND.get(), "", 240., true, pal);
    let b = dropdown(ui, end_of(r.with_max_x(r.right() - 45.), 190., 34.), t::CUE_SOUND.get(), chime::SETS[set.sounds].name.get(), true);
    let mut sample = None;
    Popup::menu(&b).show(|ui| {
        for (i, s) in chime::SETS.iter().enumerate() {
            ui.horizontal(|ui| {
                if choice(ui, i == set.sounds, s.name.get()) {
                    set.sounds = i;
                    sample = Some(i);
                }
                if ui.add_enabled(set.volume > 0., egui::Button::new(t::LISTEN.get())).on_hover_text(s.about.get()).clicked() {
                    sample = Some(i);
                }
            });
        }
    });
    let stop = p.playing.is_some();
    if icon_button(
        ui,
        r.right_center() - vec2(16., 0.),
        if stop { Icon::Pause } else { Icon::Play },
        if stop { t::STOP.get() } else { t::PLAY_CUES.get() },
        pal.ink,
        pal.paper,
        set.volume > 0.,
    )
    .clicked()
    {
        if stop {
            p.playing = None;
            chime::hush();
        } else {
            sample = Some(set.sounds);
        }
    }
    if let Some(i) = sample {
        let long = chime::sample(i, set.volume);
        p.playing = (set.volume > 0.).then(|| (i, Instant::now() + long));
        ui.ctx().request_repaint_after(long + Duration::from_millis(20));
    }
    if !cfg!(windows) { return; }
    section(ui, t::OTHER_APPS.get(), pal);
    let about = if set.hear[PC] { t::KEEP_AUDIO.get() } else { t::MEDIA_HINT.get() };
    let r = setting(ui, t::DURING.get(), about, 182., false, pal);
    let name = CHOICES.iter().find(|c| c.0 == set.during).map_or("", |c| c.2.get());
    let b = dropdown(ui, end_of(r, 170., 34.), t::DURING.get(), name, true);
    Popup::menu(&b).show(|ui| {
        for (how, _, name) in CHOICES {
            if choice(ui, set.during == how, name.get()) {
                set.during = how;
            }
        }
    });
    if set.during == During::Lower {
        let r = setting(ui, t::LOWER_VOLUME.get(), "", 216., true, pal);
        let shown = format!("{:.0}%", set.share * 100.);
        slider(ui, r, t::LOWER_TO.get(), &mut set.share, 0.05, &shown, pal);
    }
}

fn setting(ui: &mut Ui, name: &str, about: &str, keep: f32, line: bool, pal: Palette) -> Rect {
    let r = slot(ui, if about.is_empty() { LOW } else { HIGH });
    if line {
        ui.painter().hline(r.x_range(), r.top(), (1., pal.line));
    }
    names(ui, r.expand2(vec2(PAD, 0.)), name, about, keep + PAD, pal);
    r
}

fn switch(ui: &mut Ui, name: &str, about: &str, on: bool, line: bool, pal: Palette) -> bool {
    let r = setting(ui, name, about, 58., line, pal);
    toggle(ui, r, name, on, pal)
}

fn one_of(ui: &Ui, r: Rect, names: &[&str], now: &mut usize, pal: Palette) {
    let w = (r.width() * 0.52 / names.len() as f32).min(92.);
    let group = end_of(r, w * names.len() as f32 + 6., 36.);
    ui.painter().rect_filled(group, 8., pal.selected);
    for (i, name) in names.iter().enumerate() {
        let at = Rect::from_min_size(group.min + vec2(3. + w * i as f32, 3.), vec2(w, 30.));
        let selected = i == *now;
        let b = ui.interact(at, ui.scope_id().with(("modo", name)), Sense::click());
        b.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, *name));
        if selected || b.hovered() || b.has_focus() {
            ui.painter().rect_filled(at, 6., if selected { pal.paper } else { pal.fill });
        }
        line_at(
            ui.painter(),
            at.center(),
            Align2::CENTER_CENTER,
            text(name, SMALL, if selected { SEMI } else { MEDIUM }, if selected { pal.ink } else { pal.quiet }),
            w - 8.,
        );
        if b.clicked() {
            *now = i;
        }
    }
}

fn pair(ui: &Ui, r: Rect, names: [&str; 2], second: &mut bool, pal: Palette) {
    let mut index = *second as usize;
    one_of(ui, r, &names, &mut index, pal);
    *second = index == 1;
}

/// Altura da linha de um modelo de transcrição ou correção.
const EACH: f32 = 72.0;

fn model_rows(c: Rect, pal: Palette) -> impl Fn(&Ui, usize, &str, &str, bool, f32) -> (Rect, bool) {
    let wide = c.width();
    move |ui: &Ui, i: usize, name: &str, about: &str, on: bool, keep: f32| {
        let r = Rect::from_min_size(c.min + vec2(6.0, 6.0 + EACH * i as f32), vec2(wide - 12.0, EACH));
        let resp = pick(ui, r, name, on, pal).on_hover_text(about);
        let at = pos2(r.left() + 19., r.center().y);
        ui.painter().circle_stroke(at, 7., (1.5, if on { pal.ink } else { pal.quiet }));
        if on {
            ui.painter().circle_filled(at, 3.5, pal.ink);
        }
        names(ui, Rect::from_min_max(pos2(r.left() + 36.0 - PAD, r.top()), r.max), name, about, keep, pal);
        (r, resp.clicked())
    }
}

fn processing(v: &mut View, ui: &mut Ui, pal: Palette, acts: &mut Vec<Act>) {
    use ditado::kirinki::{Processor, Status, apple_available};
    let apple = apple_available();
    let installed = apple && models::COREML.path().is_some();
    let active = match v.processing {
        Status::Testing => t::PROCESS_TEST.get(),
        Status::Unavailable => t::PROCESS_BACKUP.get(),
        Status::Cpu | Status::NoGpu => "CPU",
        Status::Cuda => "GPU · NVIDIA CUDA",
        Status::DirectCompute => "GPU · DirectCompute",
        Status::AppleGpu => "GPU · Core ML",
        Status::Neural => "Neural Engine · Core ML",
    };
    let r = setting(ui, t::PROCESSING.get(), active, 242., false, pal);
    let enabled = v.now.is_none() && !v.kirinki_loading;
    let open = dropdown(ui, end_of(r, 232., 34.), t::PROCESSING.get(), v.settings.processor.title(), enabled);
    if enabled {
        Popup::menu(&open).show(|ui| {
            ui.set_min_width(open.rect.width() - 16.);
            for p in [Processor::Auto, Processor::Cpu, Processor::Gpu, Processor::Neural] {
                if p == Processor::Neural && !installed { continue; }
                if p == Processor::Gpu && (v.processing == Status::NoGpu || (cfg!(target_os = "macos") && !installed)) { continue; }
                let selected = p == v.settings.processor;
                if choice(ui, selected, p.title()) && !selected {
                    v.settings.processor = p;
                    acts.push(Act::Kirinki(true));
                }
            }
        });
    }
    if apple {
        let k = &models::COREML;
        let stage = v.fetch.as_ref().filter(|f| f.key == k.key).map(|f| &f.stage);
        let busy = v.fetch.as_ref().is_some_and(|f| !matches!(f.stage, Stage::Failed(_)));
        let (hint, caption, act) = match stage {
            Some(Stage::Getting(p)) => (format!("{:.0}% · 135 MB", p * 100.), t::CANCEL.get().to_owned(), Act::StopFetch),
            Some(Stage::Checking) => (t::VERIFYING.get().into(), t::CANCEL.get().into(), Act::StopFetch),
            _ if installed => (k.about.get().into(), t::DELETE.get().into(), Act::Forget(k.key)),
            Some(Stage::Failed(e)) => (e.clone(), t::DOWNLOAD.get().into(), Act::Fetch(k.key)),
            None => {
                let size = format!("{} MB", k.bytes / 1_000_000);
                (k.about.get().into(), t::fmt!("Baixar {size}", "Download {size}", "Descargar {size}", "下载 {size}"), Act::Fetch(k.key))
            }
        };
        let r = setting(ui, k.name, &hint, 154., true, pal);
        let shared = installed && ditado::profile::CURRENT == ditado::profile::Profile::Dev;
        let can = enabled && !shared && (!busy || matches!(stage, Some(Stage::Getting(_))));
        let text = if shared { t::SHARED_MODEL.get() } else { &caption };
        if small_button(ui, r, text, k.name, can, pal) {
            acts.push(act);
        }
    }
}

fn recognizers(v: &View, ui: &mut Ui, pal: Palette, acts: &mut Vec<Act>) {
    let c = slot(ui, EACH * 2. + 12.);
    panel(ui, c, pal.side, pal.line);
    let line = model_rows(c, pal);
    let on = v.settings.kirinki;
    let k = &models::KIRINKI;
    let here = k.path().is_some();
    let stage = v.fetch.as_ref().filter(|f| f.key == k.key).map(|f| &f.stage);
    if line(ui, 0, "TinyASR", t::TINY_DESC.get(), !on, PAD).1 && on {
        acts.push(Act::Kirinki(false));
    }
    let hint = if cfg!(all(target_os = "macos", target_arch = "aarch64")) { t::KIRINKI_APPLE } else { k.about };
    let size = format!("{} MB", k.bytes / 1_000_000);
    let (about, button) = match stage {
        Some(Stage::Getting(p)) => (format!("{:.0}% · {size}", p * 100.), t::CANCEL.get().to_owned()),
        Some(Stage::Checking) => (t::VERIFYING.get().into(), t::CANCEL.get().into()),
        _ if here => (if v.kirinki_loading { t::OPENING_MODEL } else { hint }.get().into(), t::DELETE.get().into()),
        Some(Stage::Failed(e)) => (e.clone(), t::DOWNLOAD.get().into()),
        None => (hint.get().into(), t::fmt!("Baixar {size}", "Download {size}", "Descargar {size}", "下载 {size}")),
    };
    let (r, clicked) = line(ui, 1, k.name, &about, on, 140.);
    let shared = here && ditado::profile::CURRENT == ditado::profile::Profile::Dev;
    let busy = v.fetch.as_ref().is_some_and(|f| !matches!(f.stage, Stage::Failed(_)));
    let can = !shared && !v.kirinki_loading && (!busy || matches!(stage, Some(Stage::Getting(_))));
    let caption = if shared { t::SHARED_MODEL.get() } else { &button };
    if small_button(ui, r, caption, k.name, can, pal) {
        acts.push(match stage {
            Some(Stage::Getting(_)) => Act::StopFetch,
            _ if here => Act::Forget(k.key),
            _ => Act::Fetch(k.key),
        });
    } else if clicked && here && !on {
        acts.push(Act::Kirinki(true));
    }
}

fn fixers(set: &Settings, state: &State, fetch: Option<&models::Fetch>, ui: &mut Ui, pal: Palette, acts: &mut Vec<Act>) {
    if !fix::able() {
        setting(ui, t::NO_CORRECTION.get(), t::CPU_UNSUPPORTED.get(), 0., false, pal);
        return;
    }
    let c = slot(ui, EACH * (KINDS.len() + 2) as f32 + 12.0);
    panel(ui, c, pal.side, pal.line);
    let active = models::chosen(set).map(|_| set.fixer.as_str());
    let line = model_rows(c, pal);
    let doing = |about: String| match state {
        State::Opening => t::OPENING_MODEL.get().into(),
        State::Failed(e) => e.clone(),
        _ => about,
    };
    if line(ui, 0, t::NO_CORRECTION.get(), t::KEEP_TINY.get(), active.is_none(), PAD).1 {
        acts.push(Act::Fixer(models::NONE));
    }
    for (i, k) in KINDS.iter().enumerate() {
        let (here, on) = (k.path().is_some(), active == Some(k.key));
        let size = format!("{} MB", k.bytes.div_ceil(1_000_000));
        let going = fetch.filter(|f| f.key == k.key).map(|f| &f.stage);
        let (about, button) = match going {
            Some(Stage::Getting(p)) => (t::fmt!("Baixando: {:.0}% de {size}", "Downloading {:.0}% of {size}", "Descargando el {:.0}% de {size}", "正在下载 {:.0}%（共 {size}）", p * 100.0), t::CANCEL.get().to_string()),
            Some(Stage::Checking) => (t::VERIFYING.get().into(), t::CANCEL.get().into()),
            _ if here => (if on { doing(k.about.get().into()) } else { k.about.get().into() }, t::DELETE.get().into()),
            Some(Stage::Failed(e)) => (e.clone(), t::DOWNLOAD.get().into()),
            None => (k.about.get().into(), t::fmt!("Baixar {size}", "Download {size}", "Descargar {size}", "下载 {size}")),
        };
        let (r, clicked) = line(ui, i + 1, k.name, &about, on, 130.0);
        if let Some(Stage::Getting(p)) = going {
            let bar = Rect::from_min_size(pos2(r.left() + 36.0, r.bottom() - 5.0), vec2(r.width() - 166.0, 2.0));
            ui.painter().rect_filled(bar, 1.0, pal.line);
            ui.painter().rect_filled(bar.with_max_x(bar.left() + bar.width() * p), 1.0, pal.ink);
        }
        let busy = fetch.is_some_and(|f| !matches!(f.stage, Stage::Failed(_)));
        let works = going == Some(&Stage::Checking) || (!here && busy && going.is_none());
        let shared = here && ditado::profile::CURRENT == ditado::profile::Profile::Dev;
        let caption = if shared { t::SHARED_MODEL.get() } else { &button };
        if small_button(ui, r, caption, k.name, !works && !shared, pal) {
            acts.push(match going {
                Some(Stage::Getting(_)) => Act::StopFetch,
                _ if here => Act::Forget(k.key),
                _ => Act::Fetch(k.key),
            });
        } else if clicked && here {
            acts.push(Act::Fixer(k.key));
        }
    }
    let on = active == Some(models::FILE);
    let file = set.fixer_file.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
    let about = file.clone().unwrap_or(t::YOUR_FILE.get().into());
    let (r, clicked) = line(ui, KINDS.len() + 1, t::OTHER_MODEL.get(), &if on { doing(about) } else { about }, on, 130.0);
    if small_button(ui, r, t::CHOOSE.get(), t::OTHER_MODEL.get(), true, pal) {
        acts.push(Act::FixerFile);
    } else if clicked {
        acts.push(if file.is_some() { Act::Fixer(models::FILE) } else { Act::FixerFile });
    }
    ui.add_space(16.);
    let about = t::MODEL_PRIVACY.get();
    ui.add(egui::Label::new(text(about, SMALL, REGULAR, pal.quiet)).wrap());
}

/// Um botão com palavras, à direita da linha.
fn small_button(ui: &Ui, r: Rect, name: &str, of: &str, works: bool, pal: Palette) -> bool {
    let ink = if works { pal.ink } else { pal.quiet };
    let words = ui.painter().layout_job(text(name, SMALL, MEDIUM, ink));
    let b = Rect::from_min_max(pos2(r.right() - 10.0 - words.size().x - 20.0, r.center().y - 14.0), pos2(r.right() - 10.0, r.center().y + 14.0));
    let resp = ui.interact(b, ui.scope_id().with(("botao", of)), if works { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, works, format!("{name}: {of}")));
    let lit = works && (resp.hovered() || resp.has_focus());
    ui.painter().rect(b, 8.0, pal.fill.gamma_multiply(if lit { 2.0 } else { 1.0 }), Stroke::new(1.0, pal.line), egui::StrokeKind::Inside);
    ui.painter().galley(b.center() - words.size() / 2.0, words, ink);
    resp.clicked()
}

fn names(ui: &Ui, r: Rect, name: &str, about: &str, keep: f32, pal: Palette) {
    let (x, wide) = (r.left() + PAD, r.width() - PAD - keep);
    let y = if about.is_empty() { r.center().y } else { r.center().y - 9.5 };
    line_at(ui.painter(), pos2(x, y), Align2::LEFT_CENTER, text(name, 14., MEDIUM, pal.ink), wide);
    if !about.is_empty() {
        line_at(ui.painter(), pos2(x, y + 19.0), Align2::LEFT_CENTER, text(about, SMALL, REGULAR, pal.quiet), wide);
    }
}

/// Uma opção de uma lista em que só uma vale.
fn pick(ui: &Ui, r: Rect, name: &str, on: bool, pal: Palette) -> egui::Response {
    let resp = ui.interact(r, ui.scope_id().with(("opcao", name)), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, name));
    if on || resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(r, CORNERS, pal.fill.gamma_multiply(if on { 1.6 } else { 0.6 }));
    }
    resp
}

/// A linha inteira liga e desliga.
pub fn toggle(ui: &Ui, r: Rect, name: &str, on: bool, pal: Palette) -> bool {
    let resp = ui.interact(r, ui.scope_id().with(("chave", name)), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::Switch, true, on, name));
    let t = ui.ctx().animate_bool_with_time(resp.id, on, 0.14);
    let k = Rect::from_center_size(pos2(r.right() - 17.0, r.center().y), vec2(34.0, 20.0));
    ui.painter().rect_filled(k, 10.0, pal.line.lerp_to_gamma(pal.ink, t));
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_stroke(k.expand(2.0), 12.0, (1.0, pal.quiet), egui::StrokeKind::Outside);
    }
    ui.painter().circle_filled(pos2(egui::lerp(k.left() + 10.0..=k.right() - 10.0, t), k.center().y), 7.0, pal.quiet.lerp_to_gamma(pal.paper, t));
    resp.clicked()
}

/// De `from` a 100%, de 5 em 5. Verdadeiro quando a pessoa termina de mexer.
fn slider(ui: &Ui, r: Rect, name: &str, value: &mut f32, from: f32, shown: &str, pal: Palette) -> bool {
    let length = (r.width() * 0.30).clamp(115., 180.);
    let bar = Rect::from_min_max(pos2(r.right() - 62.0 - length, r.center().y - 2.0), pos2(r.right() - 62.0, r.center().y + 2.0));
    let resp = ui.interact(bar.expand2(vec2(8.0, 12.0)), ui.scope_id().with(("medida", name)), Sense::click_and_drag());
    let old = *value;
    let step = |v: f32| ((v * 20.0).round() / 20.0).clamp(from, 1.0);
    if let Some(m) = resp.interact_pointer_pos() {
        *value = step((m.x - bar.left()) / bar.width());
    }
    let mut keys = false;
    if resp.has_focus() {
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
        for (key, by) in [(Key::ArrowLeft, -0.05), (Key::ArrowRight, 0.05)] {
            if ui.input(|i| i.key_pressed(key)) {
                *value = step(*value + by);
                keys = *value != old;
            }
        }
    }
    resp.widget_info(|| WidgetInfo::slider(true, *value as f64 * 100.0, name));
    let at = pos2(bar.left() + bar.width() * *value, bar.center().y);
    ui.painter().rect_filled(bar, 2.0, pal.line);
    ui.painter().rect_filled(Rect::from_min_max(bar.min, pos2(at.x, bar.bottom())), 2.0, pal.ink);
    ui.painter().circle_filled(at, if resp.hovered() || resp.dragged() || resp.has_focus() { 8.0 } else { 7.0 }, pal.ink);
    line_at(ui.painter(), r.right_center(), Align2::RIGHT_CENTER, text(shown, SMALL, REGULAR, pal.quiet), 66.0);
    resp.clicked() || resp.drag_stopped() || keys
}
