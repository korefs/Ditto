//! Início, fila de arquivos, transcrição ao vivo e leitura com reprodução.
use ditado::i18n as t;
use crate::app::{Act, App, Sel, choice, item_menu, language_picker};
use crate::design::*;
use ditado::engine::{Cmd, JobState, LANGS, Now, PC, Phase, View};
use ditado::hold::{self, LISTENS};
use ditado::library::{Item, clock, hits};
use ditado::live::Para;
use ditado::player::SPEEDS;
use eframe::egui::text::LayoutJob;
use eframe::egui::{self, Align2, Label, Popup, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use std::f32::consts::PI;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

pub fn show(app: &mut App, ui: &mut Ui, sheet: Rect, v: &mut View, pal: Palette, acts: &mut Vec<Act>) {
    let area = column(sheet);
    let mut body = ui.new_child(UiBuilder::new().max_rect(area).id_salt("folha"));
    body.set_clip_rect(sheet);
    body.spacing_mut().item_spacing = egui::Vec2::ZERO;
    let ui = &mut body;
    match &app.sel {
        Sel::Now => recording(app, ui, v, pal, acts),
        Sel::Item(id) => {
            if let Some(i) = v.items.iter().find(|i| &i.id == id) {
                item(app, ui, i, v.now.is_none(), pal, acts);
            }
        }
        Sel::Job(_) | Sel::Import => imports(app, ui, v, pal, acts),
        Sel::None => home(app, ui, v, pal, acts),
    }
}

fn sources(ui: &Ui, r: Rect, v: &mut View) {
    let name = match v.settings.hear {
        [true, true] => t::BOTH_SOURCES.get(),
        [false, true] => t::PC_AUDIO.get(),
        _ => t::MICROPHONE.get(),
    };
    let b = dropdown(ui, r, t::SOURCES.get(), name, true);
    Popup::menu(&b).show(|ui| {
        for (hear, name) in [([true, false], t::MICROPHONE.get()), ([false, true], t::PC_AUDIO.get()), ([true, true], t::BOTH_SOURCES.get())] {
            if hear[PC] && !cfg!(windows) { continue; }
            if choice(ui, v.settings.hear == hear, name) {
                v.settings.hear = hear;
            }
        }
    });
}

fn home(app: &App, ui: &mut Ui, v: &mut View, pal: Palette, acts: &mut Vec<Act>) {
    let area = ui.max_rect();
    let tight = area.height() < 510.;
    let height = if tight { 400. } else { 506. };
    let c = area.center().x;
    let y = area.top() + ((area.height() - height) * 0.40).max(0.);
    let logo = pos2(c, y + if tight { 39. } else { 66. });
    let w = area.width().min(446.) * 0.48;
    for j in 0..13 {
        let line = (0..=128)
            .map(|i| {
                let t = i as f32 / 128.;
                let dy = (8. + 30. * (PI * t).sin().powi(2)) * (4.35 * PI * t + j as f32 * 0.216).cos() * (PI * t).sin();
                logo + vec2((2. * t - 1.) * w, dy * if tight { 0.85 } else { 1. })
            })
            .collect();
        ui.painter().add(egui::Shape::line(line, egui::Stroke::new(1., pal.ink.gamma_multiply(0.45 + j as f32 * 0.032))));
    }
    let radius = if tight { 30. } else { 37. };
    ui.painter().circle_filled(logo, radius + 7., pal.paper);
    ui.painter().circle_filled(logo, radius, pal.ink);
    icon(ui.painter(), Icon::Mic, logo, 26., pal.paper, pal.ink);
    let on = LISTENS.load(Relaxed);
    let title = logo + vec2(0., if tight { 67. } else { 92. });
    if on {
        let s = if tight { 24. } else { TITLE };
        let w = if cfg!(target_os = "macos") { 104. } else { 58. };
        let chip = Rect::from_center_size(title - vec2(8., 0.), vec2(w, 39.));
        panel(ui, chip, pal.side, pal.edge);
        line_at(ui.painter(), chip.left_center() - vec2(10., 0.), Align2::RIGHT_CENTER, text(t::HOLD.get(), s, 650., pal.ink), 135.);
        line_at(ui.painter(), chip.center(), Align2::CENTER_CENTER, text(t::DICTATION_KEY, s - 4., MEDIUM, pal.ink), w - 2.);
        line_at(ui.painter(), chip.right_center() + vec2(11., 0.), Align2::LEFT_CENTER, text(t::TO_DICTATE.get(), s, 650., pal.ink), 166.);
    } else {
        line_at(ui.painter(), title, Align2::CENTER_CENTER, text(t::PAUSED.get(), TITLE, SEMI, pal.ink), area.width());
    }
    let hint = if !hold::available() {
        t::WAYLAND.get()
    } else if !on {
        t::STILL_RECORD.get()
    } else if v.settings.hear[PC] || !v.settings.type_out {
        t::RELEASE_HISTORY.get()
    } else if v.settings.preview {
        t::RELEASE_TYPE.get()
    } else {
        t::LIVE_TYPE.get()
    };
    line_at(ui.painter(), title + vec2(0., 38.), Align2::CENTER_CENTER, text(hint, 14., REGULAR, pal.quiet), area.width());
    let y = title.y + if tight { 84. } else { 96. };
    if on || !hold::available() {
        app.record(ui, Rect::from_center_size(pos2(c - 83., y), vec2(146., 41.)), v, pal, acts);
    } else if button(ui, Rect::from_center_size(pos2(c - 83., y), vec2(146., 41.)), t::ENABLE.get(), Some(Icon::Mic), true, true).clicked() {
        acts.push(Act::Listen(true));
    }
    if button(ui, Rect::from_center_size(pos2(c + 78., y), vec2(156., 41.)), t::IMPORT.get(), Some(Icon::Upload), false, true).clicked() {
        acts.push(Act::OpenDialog);
    }
    let h = if tight { 49. } else { 61. };
    for (i, (glyph, name)) in [(Icon::Mic, t::SOURCES.get()), (Icon::Globe, t::LANGUAGE.get()), (Icon::Keyboard, t::TYPE_AT_CURSOR.get())].into_iter().enumerate()
    {
        if i == 2 && !hold::available() { continue; }
        let r = Rect::from_center_size(pos2(c, y + if tight { 39. } else { 62. } + (i as f32 + 0.5) * h), vec2(area.width().min(510.), h));
        ui.painter().hline(r.x_range(), r.top(), (1., pal.line));
        icon(ui.painter(), glyph, r.left_center() + vec2(10., 0.), 16., pal.quiet, pal.paper);
        label(ui, r.with_min_x(r.left() + 31.), name, 14., MEDIUM, pal.ink);
        match i {
            0 => sources(ui, end_of(r, 198., 34.), v),
            1 => language_picker(ui, end_of(r, 136., 34.), v),
            _ => {
                if crate::prefs::toggle(ui, r, name, v.settings.type_out, pal) {
                    v.settings.type_out = !v.settings.type_out;
                }
            }
        }
    }
}

pub fn imported(i: &Item) -> bool {
    i.audio.as_ref().is_some_and(|p| p.file_stem().and_then(|s| s.to_str()) != Some(&i.id))
}

fn imports(app: &App, ui: &mut Ui, v: &mut View, pal: Palette, acts: &mut Vec<Act>) {
    let short = ui.max_rect().height() < 540.;
    let width = ui.available_width();
    ui.set_width(ui.clip_rect().right() - ui.max_rect().left() - 8.);
    egui::ScrollArea::vertical().scroll_bar_rect(ui.clip_rect().shrink2(vec2(7., 8.))).id_salt("arquivos").auto_shrink([false; 2]).show(ui, |ui| {
        ui.set_width(width);
        let head = slot(ui, 48.);
        label(ui, head, t::IMPORT.get(), TITLE, 650., pal.ink);
        language_picker(ui, end_of(head, 145., 34.), v);
        ui.add_space(18.);
        let area = slot(ui, if short { 158. } else { 205. });
        let c = area.center();
        ui.painter().rect_filled(area, 10., pal.side);
        for edge in [
            [area.left_top(), area.right_top()],
            [area.left_bottom(), area.right_bottom()],
            [area.left_top(), area.left_bottom()],
            [area.right_top(), area.right_bottom()],
        ] {
            ui.painter().extend(egui::Shape::dashed_line(&edge, (1., pal.quiet), 5., 5.));
        }
        icon(ui.painter(), Icon::Upload, c - vec2(0., 52.), 23., pal.ink, pal.side);
        line_at(ui.painter(), c - vec2(0., 16.), Align2::CENTER_CENTER, text(t::DROP_FILE.get(), 18., SEMI, pal.ink), area.width());
        line_at(ui.painter(), c + vec2(0., 8.), Align2::CENTER_CENTER, text(t::FORMATS.get(), SMALL, REGULAR, pal.quiet), area.width());
        if button(ui, Rect::from_center_size(c + vec2(0., 49.), vec2(168., 37.)), t::CHOOSE_FILES.get(), Some(Icon::File), true, true).clicked() {
            acts.push(Act::OpenDialog);
        }
        section(ui, t::QUEUE.get(), pal);
        if v.jobs.is_empty() {
            let r = slot(ui, 40.);
            label(ui, r, t::EMPTY_QUEUE.get(), 14., REGULAR, pal.quiet);
        }
        for j in &v.jobs {
            let running = matches!(j.state, JobState::Running(_));
            let failed = matches!(j.state, JobState::Failed(_));
            let r = slot(ui, if running { 82. } else { 68. });
            if app.sel == Sel::Job(j.key) {
                ui.painter().rect_filled(r, 8., pal.side);
            }
            let x = r.left() + 42.;
            let end = r.right() - if failed { 174. } else { 55. };
            let y = r.center().y;
            let note = match &j.state {
                JobState::Waiting => t::QUEUED.get().to_owned(),
                JobState::Failed(e) => e.clone(),
                JobState::Running(p) => {
                    let bar = Rect::from_min_max(pos2(x, r.bottom() - 13.), pos2(end, r.bottom() - 9.));
                    ui.painter().rect_filled(bar, 2., pal.line);
                    ui.painter().rect_filled(bar.with_max_x(x + bar.width() * p.clamp(0., 1.)), 2., pal.ink);
                    t::fmt!("Transcrevendo · {:.0}%", "Transcribing · {:.0}%", "Transcribiendo · {:.0}%", "正在转写 · {:.0}%", p * 100.)
                }
            };
            icon(ui.painter(), Icon::File, pos2(r.left() + 18., y), 18., pal.quiet, pal.paper);
            line_at(ui.painter(), pos2(x, y - 12.), Align2::LEFT_CENTER, text(&j.name, 14., SEMI, pal.ink), end - x);
            line_at(ui.painter(), pos2(x, y + 9.), Align2::LEFT_CENTER, text(&note, SMALL, REGULAR, if failed { pal.red } else { pal.quiet }), end - x);
            ui.interact(r.with_max_x(end), ui.scope_id().with(("estado", j.key)), Sense::hover()).on_hover_text(format!("{}\n{note}", j.name));
            if failed && button_by_id(ui, j.key, end_of(r.with_max_x(r.right() - 42.), 122., 32.), t::RETRY.get()).clicked() {
                acts.push(Act::Retry(j.key));
            }
            if icon_button(ui, r.right_center() - vec2(19., 0.), Icon::Close, t::DEQUEUE.get(), pal.quiet, pal.paper, true).clicked() {
                acts.push(Act::DropJob(j.key));
            }
            ui.painter().hline(r.x_range(), r.bottom(), (1., pal.line));
        }
        let mut history = v.items.iter().filter(|i| imported(i)).peekable();
        if history.peek().is_some() {
            section(ui, t::RECENT_IMPORTS.get(), pal);
        }
        for i in history.take(8) {
            let r = slot(ui, 52.);
            icon(ui.painter(), Icon::File, r.left_center() + vec2(17., 0.), 16., pal.quiet, pal.paper);
            label(ui, r.with_min_x(r.left() + 42.).with_max_x(r.right() - 98.), &i.title, 14., MEDIUM, pal.ink);
            if button_by_id(ui, &i.id, end_of(r.with_max_x(r.right() - 6.), 78., 31.), t::OPEN.get()).clicked() {
                acts.push(Act::Select(Sel::Item(i.id.clone())));
            }
        }
        ui.add_space(24.);
    });
}

fn button_by_id(ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug, r: Rect, name: &str) -> egui::Response {
    let pal = palette(ui.ctx());
    let resp = ui.interact(r, ui.scope_id().with(("abrir", id)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    panel(ui, r, if resp.hovered() || resp.has_focus() { pal.side } else { pal.paper }, pal.edge);
    line_at(ui.painter(), r.center(), Align2::CENTER_CENTER, text(name, SMALL, MEDIUM, pal.ink), r.width());
    resp
}

fn player(app: &mut App, ui: &Ui, r: Rect, item: &Item, pal: Palette, acts: &mut Vec<Act>) {
    let at = app.player.at();
    let secs = app.player.secs.max(0.1);
    let playing = app.player.playing();
    panel(ui, r, pal.side, pal.line);
    let y = r.center().y;
    let c = pos2(r.left() + 39., y);
    let b = hot(ui, Rect::from_center_size(c, egui::Vec2::splat(42.)), if playing { t::PAUSE_KEY.get() } else { t::PLAY_KEY.get() }, true);
    ui.painter().circle_filled(c, 21., if b.hovered() || b.has_focus() { pal.ink.gamma_multiply(0.83) } else { pal.ink });
    icon(ui.painter(), if playing { Icon::Pause } else { Icon::Play }, c, 16., pal.paper, pal.ink);
    if b.clicked() {
        acts.push(Act::PlayPause);
    }
    let right = r.right() - 18.;
    let speed = Rect::from_center_size(pos2(right - 24., y), vec2(48., 31.));
    if button(ui, speed, &match t::current() { t::Language::En | t::Language::ZhCn => SPEEDS[app.player.speed].1.replace(',', "."), _ => SPEEDS[app.player.speed].1.to_owned() }, None, false, true).on_hover_text(t::SPEED.get()).clicked() {
        acts.push(Act::Speed);
    }
    let label_width = if secs >= 3600. { 60. } else { 43. };
    line_at(ui.painter(), pos2(r.left() + 74., y), Align2::LEFT_CENTER, text(&clock(at), SMALL, MEDIUM, pal.ink), label_width);
    line_at(ui.painter(), pos2(speed.left() - 14., y), Align2::RIGHT_CENTER, text(&clock(secs), SMALL, MEDIUM, pal.quiet), label_width);
    let track = Rect::from_min_max(pos2(r.left() + 78. + label_width, y - 24.), pos2(speed.left() - 19. - label_width, y + 24.));
    let progress = track.left() + track.width() * (at / secs).clamp(0., 1.) as f32;
    let peaks = item.audio.as_deref().filter(|_| !imported(item)).and_then(|p| app.waveform.for_audio(ui.ctx(), p));
    if let Some(values) = peaks {
        let n = ((track.width() / 4.) as usize).clamp(1, values.len());
        for j in 0..n {
            let level = values[j * values.len() / n..(j + 1) * values.len() / n].iter().copied().fold(0.0, f32::max);
            let x = track.left() + track.width() * (j as f32 + 0.5) / n as f32;
            let h = 1.5 + level * 21.;
            ui.painter().line_segment([pos2(x, y - h), pos2(x, y + h)], (2.3, if x <= progress { pal.ink } else { pal.quiet.gamma_multiply(0.6) }));
        }
    } else {
        ui.painter().hline(track.x_range(), y, (3., pal.edge));
        ui.painter().hline(track.left()..=progress, y, (3., pal.ink));
        for p in &item.paras {
            let x = track.left() + track.width() * (p.at / secs).clamp(0., 1.) as f32;
            ui.painter().vline(x, y - 5.0..=y + 5., (1., pal.quiet));
        }
    }
    let h = if peaks.is_some() { 23. } else { 8. };
    ui.painter().vline(progress, y - h..=y + h, (1.5, pal.ink));
    ui.painter().circle_filled(pos2(progress, y - h), 3.5, pal.ink);
    let resp = ui.interact(track, ui.scope_id().with("lugar"), Sense::click_and_drag());
    resp.widget_info(|| egui::WidgetInfo::slider(true, at, t::POSITION.get()));
    if let Some(m) = resp.interact_pointer_pos().or_else(|| resp.hover_pos()) {
        let x = m.x.clamp(track.left(), track.right());
        let to = ((x - track.left()) / track.width()) as f64 * secs;
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().vline(x, track.y_range(), (1., pal.quiet));
        line_at(ui.painter(), pos2(x, r.bottom() - 9.), Align2::CENTER_CENTER, text(&clock(to), 11., SEMI, pal.ink), 65.);
        if resp.clicked() || resp.drag_stopped() {
            acts.push(Act::Seek(to));
        }
    }
    if playing {
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }
}

fn recording(app: &App, ui: &mut Ui, v: &mut View, pal: Palette, acts: &mut Vec<Act>) {
    let body = ui.max_rect();
    let short = body.height() < 530.;
    let head = slot(ui, 46.);
    ui.painter().circle_filled(head.left_center() + vec2(8., 0.), 6., pal.red);
    label(ui, head.with_min_x(head.left() + 26.), if v.phase == Phase::Finishing { t::FINISH.get() } else { t::RECORDING.get() }, TITLE, 650., pal.ink);
    ui.add_space(if short { 7. } else { 19. });
    let meter = slot(ui, if short { 96. } else { 126. });
    panel(ui, meter, pal.side, pal.line);
    let input = slice(meter.shrink2(vec2(14., 0.)), meter.bottom() - 48., 48.);
    sources(ui, Rect::from_min_size(input.left_center() - vec2(0., 16.), vec2(194., 32.)), v);
    let lang = LANGS.iter().find(|l| l.0 == v.settings.lang).map_or("", |l| l.1.get());
    line_at(ui.painter(), input.right_center(), Align2::RIGHT_CENTER, text(lang, SMALL, MEDIUM, pal.quiet), 100.);
    let Some(n) = &v.now else {
        return;
    };
    line_at(ui.painter(), head.right_center(), Align2::RIGHT_CENTER, text(&clock(n.since.elapsed().as_secs_f64()), 25., MEDIUM, pal.ink), 160.);
    let track = meter.with_max_y(input.top()).shrink2(vec2(21., 8.));
    let count = (track.width() / 4.) as usize;
    for i in 0..count {
        let from = i * n.wave.len() / count;
        let end = (i + 1) * n.wave.len() / count;
        let level = n.wave[from..end].iter().map(|s| s.abs()).fold(0., f32::max).sqrt().min(1.);
        let h = 1.1 + track.height() * level * 0.46;
        let x = track.left() + (i as f32 + 0.5) * track.width() / count as f32;
        ui.painter().line_segment([pos2(x, track.center().y - h), pos2(x, track.center().y + h)], (2., pal.ink));
    }
    ui.painter().hline(input.x_range(), input.top(), (1., pal.line));
    section(ui, t::LIVE_TEXT.get(), pal);
    let hint = slot(ui, 21.);
    label(ui, hint, if n.paras.is_empty() && n.open.is_empty() { t::SPEAK.get() } else { t::PROVISIONAL.get() }, SMALL, REGULAR, pal.quiet);
    let foot = slice(body, body.bottom() - 68., 68.);
    ui.painter().hline(foot.x_range(), foot.top(), (1., pal.line));
    if v.phase == Phase::Listening {
        if button(ui, Rect::from_center_size(foot.left_center() + vec2(57., 0.), vec2(114., 39.)), t::DISCARD.get(), Some(Icon::Trash), false, true).clicked() {
            acts.push(Act::Send(Cmd::Cancel));
        }
        app.record(ui, end_of(foot, 162., 41.), v, pal, acts);
    }
    let viewport = body.with_min_y(hint.bottom() + 6.).with_max_y(foot.top() - 6.);
    let mut child = ui.new_child(UiBuilder::new().max_rect(viewport).id_salt("ditando"));
    child.set_clip_rect(viewport);
    live(&mut child, n, pal);
}

const TIMES: f32 = 76.;
const PARAGRAPH_GAP: f32 = 24.;

fn text_area(ui: &Ui) -> (f32, f32) {
    let r = ui.max_rect();
    (r.left() + TIMES, r.width() - TIMES - 12.)
}

fn block(ui: &mut Ui, x: f32, wide: f32, job: LayoutJob) -> Rect {
    let at = Rect::from_min_size(pos2(x, ui.cursor().top()), vec2(wide, f32::INFINITY));
    ui.scope_builder(UiBuilder::new().max_rect(at), |ui| ui.add(Label::new(job).wrap().selectable(true))).inner.rect
}

/// O tempo ao lado de um parágrafo, e um sinal no que veio do microfone. Clicar toca dali.
fn time(ui: &Ui, para: &Para, x: f32, top: f32, live: bool, click: bool, pal: Palette) -> bool {
    let y = top + TEXT_LINE / 2.0;
    let r = Rect::from_min_max(pos2(x - TIMES, y - 12.0), pos2(x - 16.0, y + 12.0));
    let resp = hot(ui, r, if click { t::PLAY_FROM.get() } else { "" }, click);
    let color = if live || (click && resp.hovered()) { pal.ink } else { pal.quiet };
    if click && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    line_at(ui.painter(), pos2(x - TIMES + 8., y), Align2::LEFT_CENTER, text(&clock(para.at), SMALL, if live { SEMI } else { REGULAR }, color), TIMES);
    if para.mic {
        icon(ui.painter(), Icon::Mic, pos2(x - 11.0, y), 11.0, pal.quiet, pal.paper);
    }
    resp.clicked()
}

fn item(app: &mut App, ui: &mut Ui, i: &Item, idle: bool, pal: Palette, acts: &mut Vec<Act>) {
    let sounds = idle && app.player.has_sound();
    let short = ui.max_rect().height() < 530.;
    let head = slot(ui, 46.);
    let name = head.with_max_x(head.right() - 158.);
    label(ui, name, &i.title, if name.width() < 420. { 24. } else { TITLE }, 650., pal.ink);
    ui.interact(name, ui.scope_id().with("titulo"), Sense::hover()).on_hover_text(&i.title);
    let copied = app.copied.is_some();
    if button(
        ui,
        end_of(head.with_max_x(head.right() - 46.), 103., 36.),
        if copied { t::COPIED.get() } else { t::COPY.get() },
        Some(if copied { Icon::Check } else { Icon::Copy }),
        false,
        true,
    )
    .clicked()
    {
        acts.push(Act::Copy(i.id.clone(), false));
    }
    let more = end_of(head, 36., 36.);
    panel(ui, more, pal.paper, pal.edge);
    let menu = icon_button(ui, more.center(), Icon::More, t::OPTIONS.get(), pal.ink, pal.paper, true);
    Popup::menu(&menu).show(|ui| item_menu(ui, i, acts));
    let lang = LANGS.iter().find(|l| l.0 == i.lang).map_or(i.lang.as_str(), |l| l.1.get());
    let mut about = format!("{}   ·   {}", i.when.long(), clock(i.secs));
    if !lang.is_empty() {
        about.push_str(&format!("   ·   {lang}"));
    }
    let meta = slot(ui, 24.);
    label(ui, meta, &about, 14., REGULAR, pal.quiet);
    if sounds {
        ui.add_space(if short { 10. } else { 23. });
        let r = slot(ui, if short { 72. } else { 90. });
        player(app, ui, r, i, pal, acts);
    }
    ui.add_space(if short { 8. } else { 19. });
    let row = slot(ui, 39.);
    label(ui, row, t::TRANSCRIPT.get(), 17., SEMI, pal.ink);
    if icon_button(ui, row.right_center() - vec2(16., 0.), Icon::Search, t::FIND_SHORTCUT.get(), pal.ink, pal.paper, true).clicked() {
        acts.push(Act::Find(true));
    }
    let body = ui.max_rect().with_min_y(row.bottom() + 5.).with_max_y(ui.max_rect().bottom() - 10.);
    let mut child = ui.new_child(UiBuilder::new().max_rect(body).id_salt("leitura"));
    child.set_clip_rect(body.expand2(vec2(3., 0.)));
    let ui = &mut child;
    let to = app.scroll_to.take();
    let mut area = egui::ScrollArea::vertical().id_salt(&i.id).auto_shrink([false; 2]);
    if to == Some(0) {
        area = area.vertical_scroll_offset(0.0);
    }
    let started = sounds && (app.player.playing() || app.player.at() > 0.0);
    let now = started.then(|| i.paras.iter().rposition(|p| p.at <= app.player.at() + 0.3).unwrap_or(0));
    area.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(EDGE + 2.0);
        let (x, wide) = text_area(ui);
        for (k, p) in i.paras.iter().enumerate() {
            let mut job = LayoutJob::default();
            let mut from = 0;
            let plain = body_format(pal.ink);
            for h in hits(&p.text, &app.query) {
                job.append(&p.text[from..h.start], 0.0, plain.clone());
                job.append(&p.text[h.clone()], 0.0, egui::TextFormat { background: pal.red.gamma_multiply(0.3), ..plain.clone() });
                from = h.end;
            }
            job.append(&p.text[from..], 0.0, plain);
            let bg = (now == Some(k)).then(|| ui.painter().add(egui::Shape::Noop));
            let r = block(ui, x, wide, job);
            if let Some(bg) = bg {
                let highlight = slice(body, r.top() - 9., r.height() + 18.);
                ui.painter().set(bg, egui::Shape::rect_filled(highlight, 8., pal.side));
            }
            if ui.is_rect_visible(r) && time(ui, p, x, r.top(), now == Some(k), sounds, pal) {
                acts.push(Act::PlayFrom(p.at));
            }
            if to == Some(k) && k > 0 {
                ui.scroll_to_rect(r.expand2(vec2(0.0, 60.0)), Some(egui::Align::Center));
            }
            ui.add_space(PARAGRAPH_GAP);
        }
        ui.add_space(14.);
    });
}

pub fn body_format(color: egui::Color32) -> egui::TextFormat {
    egui::TextFormat { line_height: Some(TEXT_LINE), valign: egui::Align::Center, ..format(TEXT, REGULAR, color) }
}

fn live(ui: &mut Ui, n: &Now, pal: Palette) {
    egui::ScrollArea::vertical().id_salt("agora").auto_shrink([false; 2]).stick_to_bottom(true).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(EDGE + 2.0);
        let (x, wide) = text_area(ui);
        // com uma voz só, o que ainda pode mudar continua o último parágrafo
        let joined = n.open.len() == 1 && n.paras.iter().all(|p| !p.mic) && !n.open[0].mic && n.paras.last().is_some_and(|p| p.text.len() < 280);
        for (k, p) in n.paras.iter().enumerate() {
            let mut job = LayoutJob::default();
            job.append(&p.text, 0.0, body_format(pal.ink));
            if joined && k + 1 == n.paras.len() {
                unsure(&mut job, &n.open[0], true, pal);
            }
            let r = block(ui, x, wide, job);
            time(ui, p, x, r.top(), false, false, pal);
            ui.add_space(PARAGRAPH_GAP);
        }
        for o in n.open.iter().filter(|_| !joined) {
            let mut job = LayoutJob::default();
            unsure(&mut job, o, false, pal);
            let r = block(ui, x, wide, job);
            if o.mic {
                icon(ui.painter(), Icon::Mic, pos2(x - 11.0, r.top() + TEXT_LINE / 2.0), 11.0, pal.quiet, pal.paper);
            }
            ui.add_space(PARAGRAPH_GAP);
        }
        ui.add_space(14.);
    });
}

/// As palavras que ainda podem mudar, mais apagadas quanto mais novas.
pub fn unsure(job: &mut LayoutJob, o: &ditado::live::Open, space: bool, pal: Palette) {
    let mut space = space;
    for (s, c) in [(&o.open, pal.quiet), (&o.tail, pal.quiet.gamma_multiply(0.7))] {
        if !s.is_empty() {
            job.append(&if space { format!(" {s}") } else { s.clone() }, 0.0, body_format(c));
            space = true;
        }
    }
}
