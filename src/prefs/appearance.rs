//! A prévia é independente do microfone e do indicador real do Alt.
use ditado::i18n as t;
use super::*;
use crate::glass::{self, Pane};
use crate::{aura, light};
use ditado::behind::{BACKS, Back, Glass};
use ditado::glow::{Light, Look, MINE, PALETTES};
use ditado::ring::{Follower, STYLES, Style, frame};
use egui::{Color32, Pos2, Shape, StrokeKind, Vec2};

#[derive(Default)]
pub(super) struct Preview {
    testing: bool,
    expanded: bool,
    advanced: bool,
    top: bool,
    ring: Follower,
    light: Light,
    last: Option<Instant>,
}

impl Preview {
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }
    pub(super) fn take_scroll_reset(&mut self) -> bool {
        std::mem::take(&mut self.top)
    }
    pub(super) fn back(&mut self) -> bool {
        if self.expanded {
            self.expanded = false;
        } else if self.advanced {
            self.advanced = false;
        } else if self.testing {
            self.testing = false;
        } else {
            return false;
        }
        self.top = true;
        true
    }

    pub(super) fn show(&mut self, ui: &mut Ui, head: Rect, set: &mut Settings, height: f32, pal: Palette) {
        let (name, glyph) = if self.testing { (t::STOP_PREVIEW.get(), Icon::Stop) } else { (t::TEST_ANIMATION.get(), Icon::Play) };
        if button(ui, end_of(head, 164., 36.), name, Some(glyph), false, true).clicked() {
            self.testing = !self.testing;
        }
        let h = if self.expanded { (height - 90.).max(220.) } else { (height * 0.275).clamp(138., 224.) };
        let stage = slot(ui, h);
        if ui.is_rect_visible(stage) {
            self.draw(ui, stage, set, pal);
            let (glyph, name) = if self.expanded { (Icon::Restore, t::SHRINK_PREVIEW.get()) } else { (Icon::Expand, t::GROW_PREVIEW.get()) };
            let at = stage.max - vec2(24., 24.);
            ui.painter().rect_filled(Rect::from_center_size(at, Vec2::splat(30.)), 7., pal.side);
            if icon_button(ui, at, glyph, name, pal.ink, pal.side, true).clicked() {
                self.expanded = !self.expanded;
                self.top = true;
            }
        }
        if self.expanded {
            return;
        }
        ui.add_space(12.);
        let bar = slot(ui, 42.);
        if self.advanced {
            if button(ui, Rect::from_min_size(bar.min + vec2(0., 4.), vec2(174., 34.)), t::BACK_STYLES.get(), Some(Icon::Back), false, true).clicked() {
                self.back();
            }
            colors(ui, end_of(bar, 151., 34.), &mut set.glow, pal);
            advanced(ui, set, pal);
            return;
        }
        label(ui, bar, t::ANIMATION_STYLE.get(), 16., SEMI, pal.ink);
        let options = set.ring.falls() || set.glass.back == Back::Glass;
        let mut right = bar;
        if options {
            let at = end_of(bar, 34., 34.);
            panel(ui, at, pal.paper, pal.edge);
            if icon_button(ui, at.center(), Icon::Gear, t::ADJUST_STYLE.get(), pal.ink, pal.paper, true).clicked() {
                self.advanced = true;
                self.top = true;
            }
            right = right.with_max_x(at.left() - 8.);
        }
        colors(ui, end_of(right, 151., 34.), &mut set.glow, pal);
        ui.add_space(9.);
        styles(ui, &mut set.ring, (height * 0.126).clamp(72., 92.), pal);
        ui.add_space(11.);
        if set.glow.palette == MINE {
            let r = setting(ui, t::CUSTOM_COLORS.get(), t::COLOR_HINT.get(), 186., false, pal);
            for (i, color) in set.glow.mine.iter_mut().enumerate() {
                let at = Rect::from_center_size(r.right_center() - vec2(18. + 44. * (3 - i) as f32, 0.), vec2(36., 25.));
                let mut child = ui.new_child(UiBuilder::new().max_rect(at).id_salt(("minha cor", i)));
                child.spacing_mut().interact_size = at.size();
                child.color_edit_button_srgb(color);
            }
        }
        if switch(ui, t::SHOW_TEXT.get(), t::CAPTION_HINT.get(), set.preview, set.glow.palette == MINE, pal) {
            set.preview = !set.preview;
        }
        let r = setting(ui, t::CAPTION_BACK.get(), "", 220., true, pal);
        let mut now = BACKS.iter().position(|b| b.0 == set.glass.back).unwrap_or(0);
        one_of(ui, r, &BACKS.map(|b| b.2.get()), &mut now, pal);
        set.glass.back = BACKS[now].0;
    }

    fn draw(&mut self, ui: &Ui, r: Rect, set: &Settings, pal: Palette) {
        let now = Instant::now();
        let dt = self.last.replace(now).map_or(0.016, |l| (now - l).as_secs_f64()).min(0.05);
        let t = ui.input(|i| i.time);
        // Quatro sílabas por segundo com pequenas pausas.
        let voice = if self.testing {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
            (t * 13.).sin().max(0.) * (0.45 + 0.25 * (t * 5.3).sin()) * (t * 1.4).sin().max(0.).sqrt()
        } else {
            0.18
        };
        let falls = set.ring.falls();
        let g = set.glass;
        let sample = self.advanced && g.back == Back::Glass;
        let p = ui.painter();
        panel(ui, r, pal.side, pal.line);
        if sample {
            let flat = Glass { blur: 0., bend: 0., tint: 0., ..g };
            glass::paint(ui, r, Pane { rect: r, radius: 8., down: 0., glass: flat, day: 0., show: 1. }, glass::sample(), true);
            p.rect_filled(r, 8., pal.side.gamma_multiply(0.72));
        } else {
            let grid = 16.;
            let nx = ((r.width() / 2. - 10.) / grid) as i32;
            let ny = ((r.height() / 2. - 10.) / grid) as i32;
            for i in -nx..=nx {
                for j in -ny..=ny {
                    p.circle_filled(r.center() + vec2(i as f32, j as f32) * grid, 0.95, pal.edge);
                }
            }
        }
        let h = if set.preview { 46. } else { 0. };
        let size = (r.height() - h).min(208.);
        let center = r.center() - vec2(0., h * 0.45);
        let block = Rect::from_center_size(center, Vec2::splat(size));
        let caption = Rect::from_center_size(pos2(center.x, if falls && g.over { r.top() + 42. } else { center.y + size * 0.5 + 12. }), vec2(272., 34.));
        let pane = |rect: Rect, radius: f32| {
            if sample {
                glass::paint(ui, r, Pane { rect, radius, down: 0., glass: g, day: 0., show: 1. }, glass::sample(), true);
            } else {
                p.rect(rect, radius, Color32::from_black_alpha(158), Stroke::new(1., Color32::from_white_alpha(64)), StrokeKind::Inside);
            }
        };
        let around = g.back == Back::Glass && g.around;
        if around {
            if falls {
                pane(Rect::from_center_size(pos2(center.x, r.center().y), vec2(340., r.height() - 4.)), 18.);
            } else {
                pane(block.shrink(size * 0.055), size * 0.45);
            }
        }
        if falls {
            self.light.pretend(voice * 0.6);
            let falling = self.light.step(dt, &set.glow, set.ring);
            light::paint(ui, r, falling, light::Room::free(0.), if self.expanded { 1.25 } else { 0.94 }, 1.);
        } else {
            self.ring.pretend(voice);
            self.ring.step(dt, false);
            aura::paint(ui, block, frame(size as f64, self.ring.t, &self.ring.voice, set.ring), set.glow.wheel(), 1.);
        }
        if set.preview {
            match g.back {
                Back::Shadow => crate::strip::shade(ui, caption, 1.),
                Back::Glass => {
                    if !falls || !around {
                        pane(caption, 16.);
                    }
                }
                Back::Black => {
                    p.rect_filled(caption, 16., Color32::BLACK);
                }
            }
            line_at(
                p,
                caption.center(),
                Align2::CENTER_CENTER,
                text(t::SAMPLE.get(), 14., MEDIUM, Color32::WHITE),
                caption.width() - 14.,
            );
        }
    }
}

fn advanced(ui: &mut Ui, set: &mut Settings, pal: Palette) {
    let look = &mut set.glow;
    let falls = set.ring.falls();
    if falls {
        section(ui, t::ANIMATION.get(), pal);
        if set.ring == Style::Light {
            let r = setting(ui, t::EFFECT.get(), "", 212., false, pal);
            pair(ui, r, [t::GLOW.get(), t::DOTS.get()], &mut look.dots, pal);
        }
        let (gain, reach, speed) = (look.gained(), look.reached(), look.paced());
        for (name, value, from, shown) in
            [(t::SENSITIVITY.get(), &mut look.gain, 0.1, gain), (t::REACH.get(), &mut look.reach, 0., reach), (t::SPEED.get(), &mut look.speed, 0.1, speed)]
        {
            let r = setting(ui, name, "", 248., true, pal);
            slider(ui, r, name, value, from, &format!("{:.0}%", shown * 100.), pal);
        }
    }
    let g = &mut set.glass;
    if g.back == Back::Glass {
        section(ui, t::GLASS.get(), pal);
        for (name, value) in [(t::BLUR.get(), &mut g.blur), (t::BEND.get(), &mut g.bend), (t::CONTRAST.get(), &mut g.tint)] {
            let r = setting(ui, name, "", 248., true, pal);
            let shown = format!("{:.0}%", *value * 100.);
            slider(ui, r, name, value, 0., &shown, pal);
        }
        if switch(ui, t::GLASS_BEHIND.get(), t::GLASS_HIDDEN.get(), g.around, true, pal) {
            g.around = !g.around;
        }
    }
    if falls && switch(ui, t::OVERLAY_TEXT.get(), t::OVERLAY_HINT.get(), g.over, true, pal) {
        g.over = !g.over;
    }
}

fn colors(ui: &mut Ui, r: Rect, look: &mut Look, pal: Palette) {
    let name = |i: usize| PALETTES.get(i).map_or(t::CUSTOM_COLORS.get(), |p| p.1.get());
    let draw = |ui: &Ui, r: Rect, i: usize| {
        let colors = Look { palette: i, ..*look }.colors();
        for (j, c) in colors[..3].iter().enumerate() {
            let at = r.left_center() + vec2(16. + 9. * j as f32, 0.);
            ui.painter().circle(at, 6.7, Color32::from_rgb(c[0], c[1], c[2]), (1., pal.paper));
        }
        label(ui, r.with_min_x(r.left() + 47.), name(i), SMALL, MEDIUM, pal.ink);
    };
    let b = ui.interact(r, ui.scope_id().with("cores"), Sense::click());
    b.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, t::fmt!("Cores · {}", "Colors · {}", "Colores · {}", "颜色 · {}", name(look.palette))));
    panel(ui, r, pal.paper, if b.hovered() || b.has_focus() { pal.quiet } else { pal.edge });
    draw(ui, r, look.palette);
    icon(ui.painter(), Icon::Chevron, r.right_center() - vec2(15., 0.), 9., pal.quiet, pal.paper);
    let mut selected = look.palette;
    Popup::menu(&b).show(|ui| {
        ui.set_width(170.);
        for i in 0..=MINE {
            let row = slot(ui, 32.);
            if pick(ui, row, name(i), look.palette == i, pal).clicked() {
                selected = i;
            }
            draw(ui, row, i);
            if i == look.palette {
                icon(ui.painter(), Icon::Check, row.right_center() - vec2(15., 0.), 12., pal.ink, pal.side);
            }
        }
    });
    look.palette = selected;
}

fn styles(ui: &mut Ui, selected: &mut Style, h: f32, pal: Palette) {
    const GAP: f32 = 9.;
    let area = slot(ui, h * 2. + GAP);
    let w = (area.width() - GAP * 3.) / 4.;
    for (i, (style, _, name, about)) in STYLES.into_iter().enumerate() {
        let (name, about) = (name.get(), about.get());
        let r = Rect::from_min_size(area.min + vec2((i % 4) as f32 * (w + GAP), (i / 4) as f32 * (h + GAP)), vec2(w, h));
        let on = *selected == style;
        let b = pick(ui, r, name, on, pal).on_hover_text(about);
        if b.clicked() {
            *selected = style;
        }
        let p = ui.painter();
        let ink = if on { pal.ink } else { pal.quiet };
        let edge = if on {
            pal.ink
        } else if b.hovered() || b.has_focus() {
            pal.quiet
        } else {
            pal.edge
        };
        p.rect_stroke(r, CORNERS, (if on { 1.8 } else { 1. }, edge), StrokeKind::Inside);
        sketch(p, r.center() - vec2(0., 10.), style, ink);
        line_at(p, r.center() + vec2(0., h / 2. - 16.), Align2::CENTER_CENTER, text(name, SMALL, MEDIUM, pal.ink), w - 10.);
        if on {
            let at = r.right_top() + vec2(-15., 15.);
            p.circle_filled(at, 7.5, pal.ink);
            icon(p, Icon::Check, at, 8., pal.paper, pal.ink);
        }
    }
}

/// Miniaturas estáticas. Só a prévia acima precisa do renderizador da animação.
fn sketch(p: &egui::Painter, c: Pos2, style: Style, ink: Color32) {
    use std::f32::consts::{PI, TAU};
    let stroke = Stroke::new(1.35, ink);
    match style {
        Style::Pulse | Style::Sway => {
            for k in 0..3 {
                let pts = (0..48)
                    .map(|j| {
                        let a = j as f32 * TAU / 48.;
                        let bend = if style == Style::Sway { 2. * (3. * a + k as f32).sin() } else { 0. };
                        c + Vec2::angled(a) * (9. + k as f32 * 3.3 + bend)
                    })
                    .collect();
                p.add(Shape::closed_line(pts, stroke));
            }
        }
        Style::Light => {
            for j in -6..=6 {
                let a = j as f32 * PI / 14.;
                let v = vec2(a.sin(), -a.cos());
                let o = c + vec2(0., 11.);
                p.line_segment([o + v * 9., o + v * if j % 2 == 0 { 23. } else { 18. }], stroke);
            }
        }
        Style::Ribbons | Style::Aurora => {
            for k in -2..=2 {
                let k = k as f32;
                let pts = (0..=48)
                    .map(|j| {
                        let x = j as f32 - 24.;
                        let y = if style == Style::Ribbons {
                            (x * 0.12 + k * 0.54).sin() * 6. + k * 2.5
                        } else {
                            (x * 0.17).cos() * (4. + k * 1.3) + k * 3. + x * 0.12
                        };
                        c + vec2(x, y)
                    })
                    .collect();
                p.add(Shape::line(pts, stroke));
            }
        }
        Style::Bars => {
            for (i, h) in [3., 8., 5., 12., 9., 15., 8., 4., 9., 6., 2.].into_iter().enumerate() {
                let o = c + vec2((i as f32 - 5.) * 4.6, 0.);
                p.line_segment([o - vec2(0., h), o + vec2(0., h)], (2.2, ink));
            }
        }
        Style::Drops => {
            for (x, y, r) in [(-15., -4., 4.), (-2., 4., 6.), (12., -3., 4.5)] {
                p.circle_stroke(c + vec2(x, y), r, stroke);
                p.line_segment([c + vec2(x, -12.), c + vec2(x, y - r)], stroke);
            }
            p.circle_filled(c + vec2(12., 10.), 2.3, ink);
        }
        Style::Sparks => {
            for i in 0..24 {
                let a = i as f32 * 2.4;
                let v = Vec2::angled(a) * (i as f32).sqrt();
                p.circle_filled(c + vec2(v.x * 5., v.y * 3.2), if i % 4 == 0 { 2. } else { 1.2 }, ink);
            }
        }
    }
}
