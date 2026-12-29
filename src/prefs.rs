//! Preferências da janela. As categorias editam as mesmas configurações usadas pelo motor.
use crate::app::{Act, App, choice, language_picker};
use crate::design::*;
use ditado::engine::{MIC, PC, Settings, View};
use ditado::fix::{self, State};
use ditado::hold::LISTENS;
use ditado::models::{self, KINDS, Stage};
use ditado::quiet::{CHOICES, During};
use ditado::{chime, tray, win};
use eframe::egui::{self, Align2, Key, Popup, Rect, Role, Sense, Stroke, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
mod appearance;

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

pub const TABS: [(Tab, &str, Icon); 6] = [
    (Tab::General, "Geral", Icon::Gear),
    (Tab::Dictation, "Ditado", Icon::Mic),
    (Tab::Appearance, "Aparência", Icon::Colors),
    (Tab::Correction, "Correção", Icon::Spell),
    (Tab::Sounds, "Sons", Icon::Audio),
    (Tab::Keys, "Atalhos", Icon::Keyboard),
];

#[derive(Default)]
pub struct Prefs {
    pub open: bool,
    pub collapsed: bool,
    pub tab: Tab,
    login: bool,
    playing: Option<(usize, Instant)>,
    preview: appearance::Preview,
}

impl Prefs {
    pub fn turn(&mut self, open: bool) {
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
        let name = TABS.iter().find(|(t, _, _)| *t == p.tab).unwrap().1;
        label(ui, head, name, TITLE, 650., pal.ink);
        ui.add_space(if area.height() < 530. { 7. } else { 16. });
        match p.tab {
            Tab::General => general(p, ui, v, pal, acts),
            Tab::Dictation => dictation(p, &mut app.mics, ui, v, pal),
            Tab::Appearance => p.preview.show(ui, head, &mut v.settings, area.height(), pal),
            Tab::Correction => {
                let intro = slot(ui, 26.);
                label(ui, intro, "Escolha o modelo que revisa o texto ao terminar o ditado.", 14., REGULAR, pal.quiet);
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
    section(ui, "Interface", pal);
    let r = setting(ui, "Tema do Ditto", "", 202., false, pal);
    let mut dark = ui.ctx().theme() == egui::Theme::Dark;
    let old = dark;
    pair(ui, r, ["Claro", "Escuro"], &mut dark, pal);
    if old != dark {
        acts.push(Act::Theme);
    }
    section(ui, "Ao iniciar", pal);
    let on = p.login;
    if switch(ui, "Abrir com o Windows", "O Ditto começa minimizado.", on, false, pal) {
        match win::open_at_login(!on) {
            Ok(()) => p.login = !on,
            Err(e) => acts.push(Act::Say(e)),
        }
    }
    let set = &mut v.settings;
    if switch(ui, "Ativar o ditado ao abrir", "O atalho Alt fica disponível ao abrir o Ditto.", set.open_listening, true, pal) {
        set.open_listening = !set.open_listening;
    }
    section(ui, "Em segundo plano", pal);
    if switch(ui, "Minimizar e fechar para a bandeja", "Para sair, clique com o botão direito no ícone perto do relógio.", set.tray, false, pal) {
        set.tray = !set.tray;
        tray::set(set.tray);
    }
    let on = LISTENS.load(Relaxed);
    if switch(ui, "Ouvir a tecla Alt agora", "Mesmo em pausa, o botão Gravar continua disponível.", on, true, pal) {
        acts.push(Act::Listen(!on));
    }
}

fn dictation(p: &mut Prefs, mics: &mut Vec<(String, String)>, ui: &mut Ui, v: &mut View, pal: Palette) {
    section(ui, "Entrada de áudio", pal);
    for (index, name, tip) in [(MIC, "Microfone", ""), (PC, "Som do PC", "Inclui o áudio de chamadas e vídeos.")] {
        let on = v.settings.hear[index];
        let alone = on && !v.settings.hear[1 - index];
        let hint = if alone { "Ligue a outra fonte antes de desligar esta." } else { tip };
        if switch(ui, name, hint, on, index == PC, pal) && !alone {
            v.settings.hear[index] = !on;
        }
        if index == MIC && v.settings.hear[MIC] {
            let r = setting(ui, "Dispositivo de entrada", "", 242., true, pal);
            let name = v
                .settings
                .mic
                .as_ref()
                .map_or("Padrão do Windows", |id| mics.iter().find(|m| &m.0 == id).map_or("Dispositivo indisponível", |m| m.1.as_str()));
            let open = dropdown(ui, end_of(r, 232., 34.), "Microfone", name, v.now.is_none());
            crate::app::microphone_menu(&open, mics, v);
        }
    }
    section(ui, "Transcrição", pal);
    let r = setting(ui, "Idioma do ditado", "", 160., false, pal);
    language_picker(ui, end_of(r, 150., 34.), v);
    if switch(ui, "Escrever onde está o cursor", "Desative para guardar o texto só no histórico.", v.settings.type_out, true, pal) {
        v.settings.type_out = !v.settings.type_out;
    }
    let name = match v.settings.fixer.as_str() {
        models::FILE => "Modelo local",
        key => models::Kind::find(key).map_or("Sem correção", |k| k.name),
    };
    let r = setting(ui, "Correção ao terminar", name, 176., true, pal);
    if button(ui, end_of(r, 166., 36.), "Escolher modelo", Some(Icon::Spell), false, true).clicked() {
        p.choose(Tab::Correction);
    }
}

fn keys(ui: &mut Ui, hotkey: Option<&str>, pal: Palette) {
    for (i, (what, key)) in [
        ("Ditar enquanto segura a tecla", "Alt"),
        ("Iniciar ou parar a gravação", hotkey.unwrap_or("Indisponível")),
        ("Importar arquivo", "Ctrl+O"),
        ("Buscar no histórico", "Ctrl+F"),
        ("Mostrar ou ocultar a lateral", "Ctrl+B"),
        ("Abrir ou fechar as configurações", "Ctrl+,"),
        ("Reproduzir ou pausar", "Espaço"),
        ("Voltar ou avançar 5 segundos", "←+→"),
        ("Percorrer as gravações", "↑+↓"),
        ("Renomear gravação", "F2"),
        ("Mover para a Lixeira", "Delete"),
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
    }
}

fn sounds(p: &mut Prefs, ui: &mut Ui, set: &mut Settings, pal: Palette) {
    if p.playing.is_some_and(|(_, end)| Instant::now() >= end) {
        p.playing = None;
    }
    section(ui, "Início e fim do ditado", pal);
    let r = setting(ui, "Volume dos avisos", "", 218., false, pal);
    let shown = if set.volume > 0. { format!("{:.0}%", set.volume * 100.) } else { "Desligado".into() };
    if slider(ui, r, "Volume dos avisos", &mut set.volume, 0., &shown, pal) {
        p.playing = None;
        chime::start(set.sounds, set.volume);
    }
    let r = setting(ui, "Som dos avisos", "", 240., true, pal);
    let b = dropdown(ui, end_of(r.with_max_x(r.right() - 45.), 190., 34.), "Som dos avisos", chime::SETS[set.sounds].name, true);
    let mut sample = None;
    Popup::menu(&b).show(|ui| {
        for (i, s) in chime::SETS.iter().enumerate() {
            ui.horizontal(|ui| {
                if choice(ui, i == set.sounds, s.name) {
                    set.sounds = i;
                    sample = Some(i);
                }
                if ui.add_enabled(set.volume > 0., egui::Button::new("Ouvir")).on_hover_text(s.about).clicked() {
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
        if stop { "Parar" } else { "Ouvir os dois avisos" },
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
    section(ui, "Outros programas", pal);
    let about = if set.hear[PC] { "Com o som do PC ligado, o áudio fica como está." } else { "O que acontece com a música e os vídeos." };
    let r = setting(ui, "Durante o ditado", about, 182., false, pal);
    let name = CHOICES.iter().find(|c| c.0 == set.during).map_or("", |c| c.2);
    let b = dropdown(ui, end_of(r, 170., 34.), "Durante o ditado", name, true);
    Popup::menu(&b).show(|ui| {
        for (how, _, name) in CHOICES {
            if choice(ui, set.during == how, name) {
                set.during = how;
            }
        }
    });
    if set.during == During::Lower {
        let r = setting(ui, "Abaixar o volume para", "", 216., true, pal);
        let shown = format!("{:.0}%", set.share * 100.);
        slider(ui, r, "Abaixar para", &mut set.share, 0.05, &shown, pal);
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

/// Quem ouve de novo e corrige o texto do TinyASR antes de ele ser digitado.
fn fixers(set: &Settings, state: &State, fetch: Option<&models::Fetch>, ui: &mut Ui, pal: Palette, acts: &mut Vec<Act>) {
    const EACH: f32 = 72.0;
    if !fix::able() {
        setting(ui, "Sem correção", "O processador deste PC não é compatível com os modelos de correção.", 0., false, pal);
        return;
    }
    let c = slot(ui, EACH * (KINDS.len() + 2) as f32 + 12.0);
    panel(ui, c, pal.side, pal.line);
    let wide = c.width();
    let active = models::chosen(set).map(|_| set.fixer.as_str());
    let line = |ui: &Ui, i: usize, name: &str, about: &str, on: bool, keep: f32| {
        let r = Rect::from_min_size(c.min + vec2(6.0, 6.0 + EACH * i as f32), vec2(wide - 12.0, EACH));
        let resp = pick(ui, r, name, on, pal).on_hover_text(about);
        let at = pos2(r.left() + 19., r.center().y);
        ui.painter().circle_stroke(at, 7., (1.5, if on { pal.ink } else { pal.quiet }));
        if on {
            ui.painter().circle_filled(at, 3.5, pal.ink);
        }
        names(ui, Rect::from_min_max(pos2(r.left() + 36.0 - PAD, r.top()), r.max), name, about, keep, pal);
        (r, resp.clicked())
    };
    let doing = |about: String| match state {
        State::Opening => "Abrindo o modelo...".into(),
        State::Failed(e) => e.clone(),
        _ => about,
    };
    if line(ui, 0, "Sem correção", "Mantém a transcrição original do TinyASR.", active.is_none(), PAD).1 {
        acts.push(Act::Fixer(models::NONE));
    }
    for (i, k) in KINDS.iter().enumerate() {
        let (here, on) = (k.path().is_some(), active == Some(k.key));
        let size = format!("{} MB", k.bytes.div_ceil(1_000_000));
        let going = fetch.filter(|f| f.key == k.key).map(|f| &f.stage);
        let (about, button) = match going {
            Some(Stage::Getting(p)) => (format!("Baixando: {:.0}% de {size}", p * 100.0), "Cancelar".to_string()),
            Some(Stage::Checking) => ("Conferindo o arquivo...".into(), "Cancelar".into()),
            _ if here => (if on { doing(k.about.into()) } else { k.about.into() }, "Apagar".into()),
            Some(Stage::Failed(e)) => (e.clone(), "Baixar".into()),
            None => (k.about.into(), format!("Baixar {size}")),
        };
        let (r, clicked) = line(ui, i + 1, k.name, &about, on, 130.0);
        if let Some(Stage::Getting(p)) = going {
            let bar = Rect::from_min_size(pos2(r.left() + 36.0, r.bottom() - 5.0), vec2(r.width() - 166.0, 2.0));
            ui.painter().rect_filled(bar, 1.0, pal.line);
            ui.painter().rect_filled(bar.with_max_x(bar.left() + bar.width() * p), 1.0, pal.ink);
        }
        let busy = fetch.is_some_and(|f| !matches!(f.stage, Stage::Failed(_)));
        let works = going == Some(&Stage::Checking) || (!here && busy && going.is_none());
        if small_button(ui, r, &button, k.name, !works, pal) {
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
    let about = file.clone().unwrap_or("Um arquivo .gguf que você já tem".into());
    let (r, clicked) = line(ui, KINDS.len() + 1, "Outro modelo", &if on { doing(about) } else { about }, on, 130.0);
    if small_button(ui, r, "Escolher", "Outro modelo", true, pal) {
        acts.push(Act::FixerFile);
    } else if clicked {
        acts.push(if file.is_some() { Act::Fixer(models::FILE) } else { Act::FixerFile });
    }
    ui.add_space(16.);
    let about = "Os modelos vêm do Hugging Face. Depois do download, funcionam sem internet e sua voz fica no PC.";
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
