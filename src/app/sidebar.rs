//! Navegação, biblioteca e controles rápidos da janela principal.
use ditado::i18n as t;
use super::*;
use ditado::library::clock;
use std::f32::consts::TAU;

pub(super) fn nav(ui: &Ui, r: Rect, glyph: Icon, name: &str, active: bool, pal: Palette) -> bool {
    let b = ui.interact(r, ui.scope_id().with(("nav", name)), Sense::click());
    b.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListBoxOption, true, active, name));
    if active || b.hovered() || b.has_focus() {
        ui.painter().rect_filled(r, CORNERS, if active { pal.selected } else { pal.fill });
    }
    let left = r.left_center();
    icon(ui.painter(), glyph, left + vec2(20., 0.), 16., pal.ink, pal.side);
    line_at(ui.painter(), left + vec2(40., 0.), Align2::LEFT_CENTER, text(name, 14., if active { SEMI } else { MEDIUM }, pal.ink), r.width() - 46.);
    b.clicked()
}

fn brand(ui: &Ui, r: Rect, pal: Palette) {
    let c = r.left_center() + vec2(23., 0.);
    for n in 0..3 {
        let path = (0..72)
            .map(|j| {
                let a = TAU * j as f32 / 72.;
                let radius = 14.1 - 2.4 * n as f32 + 1.1 * (a * 2. + 1. + n as f32).cos() + 0.65 * (3. * a + n as f32).sin();
                c + radius * Vec2::angled(a)
            })
            .collect();
        ui.painter().add(egui::Shape::closed_line(path, egui::Stroke::new(1.55, pal.ink)));
    }
    use ditado::profile::{CURRENT, Profile};
    let compact = CURRENT == Profile::Nightly && r.width() < 196.;
    let size = if compact { 19. } else { 23. };
    let end = line_at(ui.painter(), c + vec2(23., 0.), Align2::LEFT_CENTER, text("Ditto", size, 700., pal.ink), 94.);
    let (tag, width, color) = match CURRENT {
        Profile::Stable => return,
        Profile::Dev => ("DEV", 32., egui::Color32::from_rgb(255, 154, 57)),
        Profile::Nightly => ("NIGHTLY", 53., egui::Color32::from_rgb(183, 143, 255)),
    };
    let center = c + vec2(29. + end + width / 2., 1.);
    ui.painter().rect_filled(Rect::from_center_size(center, vec2(width, 17.)), 5., color);
    line_at(ui.painter(), center, Align2::CENTER_CENTER, text(tag, 10., 700., egui::Color32::BLACK), width);
}

fn search_input(ui: &mut Ui, r: Rect, query: &mut String) -> egui::Response {
    let input = r.shrink2(vec2(30., 0.));
    let edit = egui::TextEdit::singleline(query)
        .id_salt("busca")
        .hint_text(if r.width() < 200. { t::FIND.get() } else { t::SEARCH.get() })
        .min_size(input.size())
        .align(Align2::LEFT_CENTER)
        .frame(egui::Frame::NONE);
    ui.put(input, edit)
}

impl App {
    pub(super) fn toolbar(&mut self, ui: &mut Ui, sheet: Rect, t: f32, v: &mut View, pal: Palette, acts: &mut Vec<Act>) {
        let y = sheet.top() + TOP / 2.;
        let right = sheet.right() - 128.;
        self.switches(ui, right, y, v, pal, acts);
        ui.painter().vline(right + 10., y - 9.0..=y + 9., (1., pal.line));
        let mut x = sheet.left() + 18.;
        if t <= 0. {
            if icon_button(ui, pos2(x + 7., y), Icon::Sidebar, t::SHOW_SIDEBAR.get(), pal.quiet, pal.paper, true).clicked() {
                acts.push(Act::Sidebar);
            }
            let (icon, tip) = if self.prefs.open { (Icon::Back, t::BACK_SHORTCUT.get()) } else { (Icon::Gear, t::SETTINGS_SHORTCUT.get()) };
            if icon_button(ui, pos2(x + 44., y), icon, tip, pal.quiet, pal.paper, true).clicked() {
                acts.push(Act::Prefs(!self.prefs.open));
            }
            x += 70.;
            if self.prefs.open || !matches!(self.sel, Sel::Now) {
                self.record(ui, Rect::from_min_size(pos2(x, y - 15.), vec2(132., 30.)), v, pal, acts);
                x += 140.;
            }
        }
        if hold::available() && !self.offer_cohere && !LISTENS.load(Relaxed) {
            let r = Rect::from_min_size(pos2(x, y - 15.), vec2(142., 30.));
            if button(ui, r, &t::LISTEN_AGAIN.with_key(), Some(Icon::MicOff), false, true).clicked() {
                acts.push(Act::Listen(true));
            }
        }
    }

    pub(crate) fn record(&self, ui: &Ui, r: Rect, v: &View, pal: Palette, acts: &mut Vec<Act>) {
        let active = v.phase == Phase::Listening;
        let ready = active || v.phase == Phase::Idle;
        let name = if active {
            t::STOP_SAVE.get()
        } else if v.phase == Phase::Finishing {
            t::FINISHING.get()
        } else {
            t::RECORD.get()
        };
        let b = hot(ui, r, if ready { name } else { t::WAIT_MODEL.get() }, ready);
        let bg = if !ready {
            pal.selected
        } else if b.hovered() || b.has_focus() {
            pal.ink.lerp_to_gamma(pal.paper, 0.15)
        } else {
            pal.ink
        };
        ui.painter().rect_filled(r, CORNERS, bg);
        let key = self.hotkey.filter(|_| !active && ready && r.width() >= 190. && LISTENS.load(Relaxed));
        let x = if key.is_some() { r.left() + 19. } else { r.center().x - if active { 54. } else { 31. } };
        let point = pos2(x, r.center().y);
        if active {
            icon(ui.painter(), Icon::Stop, point, 15., pal.red, bg);
        } else {
            ui.painter().circle_filled(point, 5., if ready { egui::Color32::from_rgb(242, 88, 91) } else { pal.quiet });
        }
        let ink = if ready { pal.paper } else { pal.quiet };
        line_at(ui.painter(), point + vec2(14., 0.), Align2::LEFT_CENTER, text(name, 14., SEMI, ink), r.width() - 26.);
        if let Some(combo) = key {
            line_at(
                ui.painter(),
                r.right_center() - vec2(14., 0.),
                Align2::RIGHT_CENTER,
                text(&combo.replace('+', " + "), 12., MEDIUM, ink.gamma_multiply(0.82)),
                r.width() - 92.,
            );
        }
        if ready && b.clicked() {
            acts.push(Act::Send(Cmd::Toggle));
        }
    }

    pub(super) fn side_panel(&mut self, ui: &mut Ui, side: Rect, v: &View, pal: Palette, acts: &mut Vec<Act>) {
        let p = ui.painter();
        p.rect_filled(side, 0., pal.side);
        p.vline(side.right() - 0.5, side.y_range(), (1., pal.line));
        let compact = side.height() < 590.;
        let inner = side.shrink2(vec2(if side.width() < 220. { 10. } else { 14. }, 0.));
        let top = slice(inner, side.top(), if compact { 54. } else { 74. });
        brand(ui, top, pal);
        let settings = self.prefs.open;
        if icon_button(ui, top.right_center() - vec2(17., 0.), Icon::Sidebar, t::HIDE_SIDEBAR.get(), pal.quiet, pal.side, true).clicked() {
            acts.push(Act::Sidebar);
        }
        let height = if compact { 35. } else { 41. };
        let record = slice(inner, side.bottom() - height - if compact { 12. } else { 18. }, height);
        let mut bottom = record.top() - 10.;
        if settings || !matches!(self.sel, Sel::Now) {
            self.record(ui, record, v, pal, acts);
        } else {
            bottom = record.bottom();
        }
        if settings {
            let back = if matches!(self.sel, Sel::Item(_)) { t::BACK_HISTORY.get() } else { t::BACK_DITTO.get() };
            let r = slice(inner, top.bottom(), height);
            if nav(ui, r, Icon::Back, back, false, pal) {
                acts.push(Act::Prefs(false));
            }
            let y = r.bottom() + if compact { 2. } else { 20. };
            label(ui, slice(inner.shrink2(vec2(12., 0.)), y, 32.), t::SETTINGS.get(), SMALL, SEMI, pal.quiet);
            for (i, (tab, name, glyph)) in prefs::TABS.into_iter().enumerate() {
                let y = y + 34. + (height + 2.) * i as f32;
                if nav(ui, slice(inner, y, height), glyph, name.get(), self.prefs.tab == tab, pal) {
                    self.prefs.choose(tab);
                }
            }
            return;
        }
        let gear = slice(inner, bottom - height, height);
        if nav(ui, gear, Icon::Gear, t::SETTINGS.get(), false, pal) {
            acts.push(Act::Prefs(true));
        }
        let line = gear.top() - 8.;
        ui.painter().hline(inner.x_range(), line, (1., pal.line));
        if nav(ui, slice(inner, top.bottom(), height), Icon::Home, t::HOME.get(), self.sel == Sel::None, pal) {
            acts.push(Act::Select(Sel::None));
        }
        let import = slice(inner, top.bottom() + height + 2., height);
        if nav(ui, import, Icon::Upload, t::IMPORT.get(), matches!(self.sel, Sel::Import | Sel::Job(_)), pal) {
            acts.push(Act::Select(Sel::Import));
        }
        let y = import.bottom() + if compact { 2. } else { 12. };
        label(ui, slice(inner.shrink2(vec2(11., 0.)), y, 32.), t::HISTORY.get(), 14., SEMI, pal.ink);
        let search = slice(inner, y + 35., 34.);
        self.search_box(ui, search, pal, acts);
        let list = inner.with_min_y(search.bottom() + 6.).with_max_y(line - 4.);
        self.entries(ui, list, v, pal, acts);
    }

    fn search_box(&mut self, ui: &mut Ui, r: Rect, pal: Palette, acts: &mut Vec<Act>) {
        panel(ui, r, pal.paper, if self.finding { pal.edge } else { pal.line });
        icon(ui.painter(), Icon::Search, r.left_center() + vec2(16., 0.), 13., pal.quiet, pal.paper);
        let field = search_input(ui, r, &mut self.query);
        if self.focus_find {
            field.request_focus();
        }
        self.finding = field.has_focus() || !self.query.is_empty();
        if !self.query.is_empty() && icon_button(ui, r.right_center() - vec2(16., 0.), Icon::Close, t::CLEAR_SEARCH.get(), pal.quiet, pal.paper, true).clicked()
        {
            acts.push(Act::Find(false));
        }
    }

    fn entries(&mut self, ui: &mut Ui, area: Rect, v: &View, pal: Palette, acts: &mut Vec<Act>) {
        let today = win::now();
        let mut child = ui.new_child(UiBuilder::new().max_rect(area).id_salt("lista"));
        child.set_clip_rect(area.intersect(ui.clip_rect()));
        let searching = !self.searched.0.is_empty();
        let mut scroll = egui::ScrollArea::vertical().auto_shrink([false; 2]);
        if std::mem::take(&mut self.focus_find) {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        scroll.show(&mut child, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            if v.now.is_some() {
                let (r, _) = self.entry(ui, Sel::Now, t::RECORDING.get(), 39., pal, acts);
                ui.painter().circle_filled(r.left_center() + vec2(17., 0.), 5., pal.red);
                label(ui, r.with_min_x(r.left() + 34.), t::RECORDING.get(), 14., SEMI, pal.ink);
            }
            for j in &v.jobs {
                let (r, b) = self.entry(ui, Sel::Job(j.key), &j.name, 41., pal, acts);
                let fail = matches!(j.state, JobState::Failed(_));
                icon(
                    ui.painter(),
                    if fail { Icon::Alert } else { Icon::File },
                    r.left_center() + vec2(17., 0.),
                    14.,
                    if fail { pal.red } else { pal.quiet },
                    pal.side,
                );
                label(ui, r.with_min_x(r.left() + 33.).with_max_x(r.right() - 9.), &j.name, SMALL, MEDIUM, pal.ink);
                if let JobState::Running(f) = j.state {
                    let x = r.left() + 33.;
                    ui.painter().hline(x..=x + (r.width() - 42.) * f.clamp(0., 1.), r.bottom() - 5., (2., pal.ink));
                }
                b.context_menu(|ui| {
                    if ui.button(t::DEQUEUE.get()).clicked() {
                        acts.push(Act::DropJob(j.key));
                    }
                });
            }
            let mut previous = None;
            for i in &v.items {
                let found = searching.then(|| self.found.iter().find(|f| f.0 == i.id)).flatten();
                if searching && found.is_none() {
                    continue;
                }
                let glimpse = found.and_then(|f| f.1.as_ref());
                let date = [i.when.0[0], i.when.0[1], i.when.0[2]];
                if previous != Some(date) {
                    let r = slot(ui, 31.);
                    label(ui, r.shrink2(vec2(10., 0.)), &i.when.short(today), 12., MEDIUM, pal.quiet);
                    previous = Some(date);
                }
                let (r, b) = self.entry(ui, Sel::Item(i.id.clone()), &i.title, if glimpse.is_some() { 56. } else { 38. }, pal, acts);
                if self.renaming.as_ref().is_some_and(|f| f.0 == i.id) {
                    self.rename(ui, r.shrink2(vec2(8., 6.)), acts);
                    continue;
                }
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let y = r.top() + 18.;
                let selected = matches!(&self.sel,Sel::Item(id) if *id==i.id);
                let at = r.left() + 31.;
                icon(ui.painter(), if page::imported(i) { Icon::File } else { Icon::Wave }, pos2(r.left() + 15., y), 13., pal.quiet, pal.side);
                let duration = if r.width() > 191. && i.secs > 0. {
                    line_at(ui.painter(), pos2(r.right() - 8., y), Align2::RIGHT_CENTER, text(&clock(i.secs), 11.5, REGULAR, pal.quiet), 58.) + 9.
                } else {
                    0.
                };
                line_at(
                    ui.painter(),
                    pos2(at, y),
                    Align2::LEFT_CENTER,
                    text(&i.title, 13.5, if selected { SEMI } else { MEDIUM }, pal.ink),
                    r.right() - at - duration - 8.,
                );
                if let Some(f) = glimpse {
                    let mut job = text(&format!("{}  {}", clock(i.paras[f.para].at), &f.around[..f.hit.start]), 12., REGULAR, pal.quiet);
                    job.append(&f.around[f.hit.clone()], 0., format(12., SEMI, pal.ink));
                    job.append(&f.around[f.hit.end..], 0., format(12., REGULAR, pal.quiet));
                    line_at(ui.painter(), pos2(at, y + 19.), Align2::LEFT_CENTER, job, r.right() - at - 8.);
                }
                b.on_hover_text(&i.title).context_menu(|ui| item_menu(ui, i, acts));
            }
            if searching && self.found.is_empty() || v.items.is_empty() && v.jobs.is_empty() && v.now.is_none() {
                let r = slot(ui, 44.);
                label(ui, r.shrink2(vec2(10., 0.)), if searching { t::NO_RESULTS.get() } else { t::NO_HISTORY.get() }, SMALL, REGULAR, pal.quiet);
            }
        });
        self.reveal_entry = false;
    }

    fn entry(&self, ui: &mut Ui, sel: Sel, name: &str, h: f32, pal: Palette, acts: &mut Vec<Act>) -> (Rect, egui::Response) {
        let r = slot(ui, h).shrink2(vec2(0., 1.));
        let b = ui.interact(r, ui.scope_id().with(&sel), Sense::click());
        let selected = self.sel == sel;
        if (selected && self.reveal_entry) || self.renaming.as_ref().is_some_and(|(id, _, new)| *new && matches!(&sel,Sel::Item(item) if id==item)) {
            ui.scroll_to_rect(r, None);
        }
        b.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListBoxOption, true, selected, name));
        if selected || b.hovered() || b.has_focus() {
            ui.painter().rect_filled(r, CORNERS, if selected { pal.selected } else { pal.fill });
        }
        if let (true, Sel::Item(id)) = (b.double_clicked(), &sel) {
            acts.push(Act::StartRename(id.clone()));
        } else if b.clicked() {
            acts.push(Act::Select(sel));
        }
        (r, b)
    }
}

#[test]
fn search_hint_and_query_are_vertically_centered() {
    let ctx = egui::Context::default();
    setup(&ctx);
    for width in [176., 220.] {
        let r = Rect::from_min_size(pos2(10., 20.), vec2(width, 34.));
        for value in ["", "Reunião"] {
            let mut query = value.to_owned();
            let mut out = ctx.run_ui(Default::default(), |ui| {
                search_input(ui, r, &mut query);
            });
            out.textures_delta.clear();
            let center = out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if !t.galley.text().is_empty() => Some(t.pos.y + t.galley.rect.center().y),
                _ => None,
            }).expect("visible search text");
            assert!((center - r.center().y).abs() <= 0.5, "width={width}, query={value:?}, center={center}");
        }
    }
}
