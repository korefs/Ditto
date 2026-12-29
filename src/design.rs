//! Tipografia, paletas e controles compartilhados pela janela do Ditto.
use eframe::egui::epaint::text::VariationCoords;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{self, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use std::f32::consts::{PI, TAU};

pub const TOP: f32 = 46.0;
pub const EDGE: f32 = 12.0;
pub const ICON: f32 = 30.0;
pub const SYMBOL: f32 = 15.0;
pub const THICK: f32 = 1.5;
pub const CORNERS: f32 = 8.0;
pub const TITLE: f32 = 29.0;
pub const TEXT: f32 = 16.0;
pub const TEXT_LINE: f32 = 26.0;
pub const SMALL: f32 = 13.0;
pub const MOVE: f32 = 0.2;
pub const MAX_WIDTH: f32 = 780.0;

pub const REGULAR: f32 = 400.0;
pub const MEDIUM: f32 = 500.0;
pub const SEMI: f32 = 600.0;

#[derive(Clone, Copy)]
pub struct Palette {
    pub paper: Color32,
    pub side: Color32,
    pub ink: Color32,
    pub quiet: Color32,
    pub line: Color32,
    pub fill: Color32,
    pub edge: Color32,
    pub selected: Color32,
    /// Reservado para gravar e avisos.
    pub red: Color32,
}

const fn gray(v: u8) -> Color32 {
    Color32::from_gray(v)
}
const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
const DARK: Palette = Palette {
    paper: rgb(27, 27, 30),
    side: rgb(34, 35, 38),
    ink: rgb(244, 244, 245),
    quiet: rgb(174, 177, 184),
    line: rgb(57, 58, 62),
    edge: rgb(76, 77, 82),
    selected: rgb(57, 58, 64),
    fill: Color32::from_rgba_premultiplied(19, 19, 19, 19),
    red: rgb(255, 100, 100),
};
const LIGHT: Palette = Palette {
    paper: gray(255),
    side: gray(246),
    ink: rgb(27, 28, 32),
    quiet: rgb(99, 102, 109),
    line: rgb(222, 223, 225),
    edge: rgb(205, 206, 209),
    selected: rgb(226, 227, 229),
    fill: Color32::from_rgba_premultiplied(0, 0, 0, 15),
    red: rgb(209, 54, 59),
};

pub fn palette(ctx: &egui::Context) -> Palette {
    if ctx.theme() == egui::Theme::Dark { DARK } else { LIGHT }
}

pub fn setup(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    f.font_data.insert("Pretendard".into(), egui::FontData::from_static(include_bytes!("../assets/PretendardVariable.ttf")).into());
    f.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "Pretendard".into());
    // Subset of Noto Sans SC covering the Chinese UI on systems with no CJK fonts.
    f.font_data.insert("NotoSansSC".into(), egui::FontData::from_static(include_bytes!("../assets/NotoSansSC-UI.ttf")).into());
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        f.families.entry(family).or_default().push("NotoSansSC".into());
    }
    ctx.set_fonts(f);
    for (theme, p) in [(egui::Theme::Dark, DARK), (egui::Theme::Light, LIGHT)] {
        ctx.style_mut_of(theme, |s| {
            let v = &mut s.visuals;
            v.panel_fill = p.paper;
            v.window_fill = p.side;
            v.window_stroke = Stroke::new(1.0, p.line);
            v.window_corner_radius = CornerRadius::same(10);
            v.menu_corner_radius = CornerRadius::same(10);
            v.override_text_color = Some(p.ink);
            v.extreme_bg_color = p.fill;
            v.selection.bg_fill = p.red.gamma_multiply(0.35);
            v.selection.stroke = Stroke::new(1.0, p.ink);
            v.text_cursor.stroke = Stroke::new(THICK, p.red);
            for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
                w.corner_radius = CornerRadius::same(6);
                w.bg_stroke = Stroke::NONE;
                w.fg_stroke = Stroke::new(1.0, p.ink);
                w.expansion = 0.0;
            }
            v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            v.widgets.hovered.weak_bg_fill = p.fill;
            v.widgets.active.weak_bg_fill = p.fill;
            v.widgets.open.weak_bg_fill = p.fill;
            s.spacing.button_padding = vec2(10.0, 5.0);
            s.spacing.menu_margin = egui::Margin::same(6);
            s.spacing.scroll = egui::style::ScrollStyle::floating();
            s.text_styles.insert(egui::TextStyle::Button, FontId::proportional(SMALL));
            s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(SMALL));
            s.interaction.tooltip_delay = 0.35;
        });
    }
}

pub fn format(size: f32, weight: f32, color: Color32) -> TextFormat {
    TextFormat { font_id: FontId::proportional(size), color, coords: VariationCoords::new([(b"wght", weight)]), ..Default::default() }
}

pub fn text(s: &str, size: f32, weight: f32, color: Color32) -> LayoutJob {
    LayoutJob::single_section(s.to_owned(), format(size, weight, color))
}

/// Uma linha de texto, cortada em `width`. Devolve a largura usada.
pub fn line_at(p: &Painter, at: Pos2, align: egui::Align2, mut job: LayoutJob, width: f32) -> f32 {
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
    let g = p.layout_job(job);
    let r = align.anchor_size(at, g.size());
    p.galley(r.min, g, Color32::PLACEHOLDER);
    r.width()
}

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Search,
    Home,
    Upload,
    Back,
    File,
    Wave,
    More,
    Expand,
    Colors,
    Spell,
    Trash,
    Stop,
    Audio,
    Globe,
    Sidebar,
    Sun,
    Moon,
    Mic,
    MicOff,
    Speaker,
    SpeakerOff,
    Chevron,
    Copy,
    Check,
    Play,
    Pause,
    Keyboard,
    KeyboardOff,
    Close,
    Minimize,
    Maximize,
    Restore,
    Alert,
    Gear,
}

fn arc(c: Pos2, r: f32, from: f32, to: f32) -> Vec<Pos2> {
    (0..=24).map(|i| c + r * Vec2::angled(from + (to - from) * i as f32 / 24.0)).collect()
}

/// Desenha um símbolo com `size` de altura em volta de `c`. `behind` é a cor de fundo, para o corte dos riscados.
pub fn icon(p: &Painter, which: Icon, c: Pos2, size: f32, color: Color32, behind: Color32) {
    let s = size / 15.0;
    let st = Stroke::new(1.3 * s.max(0.9), color);
    let at = |x: f32, y: f32| c + vec2(x, y) * s;
    let path = |v: Vec<Pos2>| p.add(Shape::line(v, st));
    let boxed = |x0, y0, x1, y1, r: f32| p.rect_stroke(Rect::from_min_max(at(x0, y0), at(x1, y1)), r * s, st, StrokeKind::Middle);
    let slash = || {
        p.line_segment([at(-6.0, -7.0), at(7.4, 6.4)], Stroke::new(st.width * 3.0, behind));
        p.line_segment([at(-6.7, -6.4), at(6.7, 7.0)], st);
    };
    match which {
        Icon::Search => {
            p.circle_stroke(at(-1.2, -1.2), 5.0 * s, st);
            path(vec![at(2.5, 2.5), at(6.6, 6.6)]);
        }
        Icon::Home => {
            path(vec![at(-7., -1.), at(0., -7.), at(7., -1.), at(7., 6.5), at(2., 6.5), at(2., 1.), at(-2., 1.), at(-2., 6.5), at(-7., 6.5), at(-7., -1.)]);
        }
        Icon::Upload => {
            path(vec![at(-6.5, 2.), at(-6.5, 6.), at(6.5, 6.), at(6.5, 2.)]);
            path(vec![at(0., 2.), at(0., -7.)]);
            path(vec![at(-4., -3.), at(0., -7.), at(4., -3.)]);
        }
        Icon::Back => {
            path(vec![at(7., 0.), at(-7., 0.)]);
            path(vec![at(-2., -5.), at(-7., 0.), at(-2., 5.)]);
        }
        Icon::File => {
            path(vec![at(-5., -7.), at(1., -7.), at(5., -3.), at(5., 7.), at(-5., 7.), at(-5., -7.)]);
            path(vec![at(1., -7.), at(1., -3.), at(5., -3.)]);
            for y in [0.5, 3.5] {
                path(vec![at(-2.5, y), at(2., y)]);
            }
        }
        Icon::Wave => {
            for (x, h) in [(-6., 1.6), (-3., 4.), (0., 6.5), (3., 3.), (6., 1.)] {
                path(vec![at(x, -h), at(x, h)]);
            }
        }
        Icon::More => {
            for x in [-5.5, 0., 5.5] {
                p.circle_filled(at(x, 0.), 1.35 * s, color);
            }
        }
        Icon::Expand => {
            for x in [-6., 6.] {
                for y in [-6., 6.] {
                    path(vec![at(x / 3., y), at(x, y), at(x, y / 3.)]);
                }
            }
        }
        Icon::Colors => {
            path(arc(c, 7. * s, 0.0, 1.45 * PI));
            path(arc(c, 7. * s, -0.58 * PI, 0.0));
            path(vec![at(-1., 7.), at(1., 6.7), at(1., 3.8), at(2., 2.), at(6., 2.), at(7., 0.)]);
            for (x, y) in [(-4., 0.), (-2., -3.5), (1., -4.), (4., -1.)] {
                p.circle_filled(at(x, y), s, color);
            }
        }
        Icon::Spell => {
            path(vec![at(-7., 4.), at(-3., -6.), at(1., 4.)]);
            path(vec![at(-5.5, 0.), at(-0.5, 0.)]);
            path(vec![at(1., 5.), at(3., 7.), at(7.5, 1.)]);
        }
        Icon::Trash => {
            path(vec![at(-6., -4.), at(6., -4.)]);
            path(vec![at(-4.7, -4.), at(-4., 6.7), at(4., 6.7), at(4.7, -4.)]);
            boxed(-2., -6.5, 2., -4., 0.5);
            for x in [-1.5, 1.5] {
                path(vec![at(x, -1.), at(x, 3.5)]);
            }
        }
        Icon::Stop => {
            p.rect_filled(Rect::from_center_size(c, Vec2::splat(9. * s)), 2., color);
        }
        Icon::Audio => {
            path(vec![at(-6., -2.), at(-3., -2.), at(1., -5.5), at(1., 5.5), at(-3., 2.), at(-6., 2.), at(-6., -2.)]);
            for r in [4., 7.] {
                path(arc(c, r * s, -0.7, 0.7));
            }
        }
        Icon::Globe => {
            p.circle_stroke(c, 7. * s, st);
            path(vec![at(-7., 0.), at(7., 0.)]);
            path(
                (0..=36)
                    .map(|j| {
                        let a = TAU * j as f32 / 36.;
                        at(3. * a.cos(), 7. * a.sin())
                    })
                    .collect(),
            );
        }
        Icon::Sidebar => {
            boxed(-8.0, -6.0, 8.0, 6.0, 2.5);
            path(vec![at(-2.5, -6.0), at(-2.5, 6.0)]);
        }
        Icon::Sun => {
            p.circle_stroke(c, 3.2 * s, st);
            for i in 0..8 {
                let d = Vec2::angled(i as f32 * TAU / 8.0) * s;
                path(vec![c + d * 5.6, c + d * 7.4]);
            }
        }
        Icon::Moon => {
            // um círculo do qual outro tira um pedaço
            let (a, b) = (at(-0.3, 0.3), at(3.1, -3.1));
            let mut v = arc(a, 6.4 * s, -PI * 0.545, -PI * 0.545 - PI * 1.41);
            v.extend(arc(b, 5.4 * s, PI * 0.075 + 0.30, PI * 1.125 - 0.0).into_iter().filter(|q| (*q - a).length() < 6.4 * s));
            v.push(v[0]);
            path(v);
        }
        Icon::Mic | Icon::MicOff => {
            boxed(-2.6, -7.2, 2.6, 2.0, 2.6);
            path(arc(at(0.0, -0.2), 5.0 * s, PI, 0.0));
            path(vec![at(0.0, 4.8), at(0.0, 7.4)]);
            path(vec![at(-2.6, 7.4), at(2.6, 7.4)]);
            if which == Icon::MicOff {
                slash();
            }
        }
        Icon::Speaker | Icon::SpeakerOff => {
            path(vec![at(-7.4, -2.3), at(-4.6, -2.3), at(-0.8, -5.6), at(-0.8, 5.6), at(-4.6, 2.3), at(-7.4, 2.3), at(-7.4, -2.3), at(-4.6, -2.3)]);
            for r in [3.0, 5.6, 8.2] {
                path(arc(at(-0.4, 0.0), r * s, -0.75, 0.75));
            }
            if which == Icon::SpeakerOff {
                slash();
            }
        }
        Icon::Chevron => {
            path(vec![at(-6.0, -3.0), at(0.0, 3.0), at(6.0, -3.0)]);
        }
        Icon::Copy => {
            boxed(-6.0, -3.6, 3.0, 7.4, 2.0);
            path(vec![at(-3.0, -5.4), at(-3.0, -5.9), at(-1.6, -7.4), at(4.6, -7.4), at(6.0, -5.9), at(6.0, 2.8), at(4.8, 4.2)]);
        }
        Icon::Check => {
            path(vec![at(-5.5, 0.5), at(-1.5, 4.5), at(6.0, -4.5)]);
        }
        Icon::Play => {
            p.add(Shape::convex_polygon(vec![at(-4.6, -6.6), at(6.4, 0.0), at(-4.6, 6.6)], color, Stroke::new(1.0, color)));
        }
        Icon::Pause => {
            for x in [-5.0, 1.4] {
                p.rect_filled(Rect::from_min_max(at(x, -6.4), at(x + 3.6, 6.4)), 1.0, color);
            }
        }
        Icon::Keyboard | Icon::KeyboardOff => {
            boxed(-8.2, -5.0, 8.2, 5.0, 2.2);
            for (y, xs) in [(-2.2, [-5.2, -1.8, 1.8, 5.2]), (0.2, [-5.2, -1.8, 1.8, 5.2])] {
                for x in xs {
                    p.circle_filled(at(x, y), 0.85 * s, color);
                }
            }
            path(vec![at(-3.2, 2.7), at(3.2, 2.7)]);
            if which == Icon::KeyboardOff {
                slash();
            }
        }
        Icon::Close => {
            path(vec![at(-5.0, -5.0), at(5.0, 5.0)]);
            path(vec![at(5.0, -5.0), at(-5.0, 5.0)]);
        }
        Icon::Minimize => {
            path(vec![at(-5.0, 0.0), at(5.0, 0.0)]);
        }
        Icon::Maximize => {
            boxed(-4.8, -4.8, 4.8, 4.8, 1.5);
        }
        Icon::Restore => {
            boxed(-5.0, -2.6, 2.6, 5.0, 1.5);
            path(vec![at(-2.6, -5.0), at(3.6, -5.0), at(5.0, -3.6), at(5.0, 2.6)]);
        }
        Icon::Gear => {
            // três réguas com o botão em alturas diferentes
            for (y, x) in [(-5.0, 2.6), (0.0, -2.8), (5.0, 1.0)] {
                path(vec![at(-7.0, y), at(x - 1.9, y)]);
                path(vec![at(x + 1.9, y), at(7.0, y)]);
                p.circle_stroke(at(x, y), 1.9 * s, st);
            }
        }
        Icon::Alert => {
            path(vec![at(0.0, -6.0), at(0.0, 2.0)]);
            p.circle_filled(at(0.0, 5.4), 1.0 * s, color);
        }
    }
}

/// Uma área que se clica, com nome para leitores de tela e para quem para o mouse em cima.
pub fn hot(ui: &Ui, r: Rect, name: &str, enabled: bool) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(r, ui.scope_id().with(("hot", r.min.x as i32, r.min.y as i32)), sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    if name.is_empty() { resp } else { resp.on_hover_text(name) }
}

/// Um botão que é só um símbolo e escurece o fundo sob o mouse.
pub fn icon_button(ui: &Ui, center: Pos2, which: Icon, name: &str, color: Color32, behind: Color32, enabled: bool) -> Response {
    let r = Rect::from_center_size(center, Vec2::splat(ICON));
    let resp = hot(ui, r, name, enabled);
    let pal = palette(ui.ctx());
    let on = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() && enabled, 0.12);
    if on > 0.0 {
        ui.painter().rect_filled(r, CORNERS, pal.fill.gamma_multiply(on * if resp.is_pointer_button_down_on() { 1.8 } else { 1.0 }));
    }
    icon(ui.painter(), which, center, SYMBOL, if enabled { color } else { color.gamma_multiply(0.45) }, behind);
    resp
}

/// Coluna de leitura que encolhe com a janela, sem esticar em monitores largos.
pub fn column(sheet: Rect) -> Rect {
    let width = (sheet.width() - (sheet.width() * 0.105).clamp(36., 104.)).min(MAX_WIDTH);
    Rect::from_center_size(sheet.center(), vec2(width, sheet.height()))
}

pub fn slice(r: Rect, y: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(r.left(), y), vec2(r.width(), h))
}

pub fn slot(ui: &mut Ui, height: f32) -> Rect {
    ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover()).0
}

pub fn label(ui: &Ui, r: Rect, title: &str, size: f32, weight: f32, ink: Color32) {
    line_at(ui.painter(), r.left_center(), egui::Align2::LEFT_CENTER, text(title, size, weight, ink), r.width());
}

pub fn panel(ui: &Ui, r: Rect, fill: Color32, edge: Color32) {
    ui.painter().rect(r, CORNERS, fill, Stroke::new(1., edge), StrokeKind::Inside);
}

/// Botões da janela. Identificadores estáveis preservam o foco durante rolagens.
pub fn button(ui: &Ui, r: Rect, name: &str, glyph: Option<Icon>, primary: bool, enabled: bool) -> Response {
    let pal = palette(ui.ctx());
    let b = ui.interact(r, ui.scope_id().with(("botao", name)), if enabled { Sense::click() } else { Sense::hover() });
    b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    let lit = enabled && (b.hovered() || b.has_focus());
    let mut ink = if primary { pal.paper } else { pal.ink };
    let mut bg = if primary { pal.ink } else { pal.paper };
    if lit {
        bg = bg.lerp_to_gamma(ink, 0.08);
    }
    if !enabled {
        ink = pal.quiet;
        bg = pal.side;
    }
    panel(
        ui,
        r,
        bg,
        if b.has_focus() {
            pal.quiet
        } else if primary {
            bg
        } else {
            pal.edge
        },
    );
    let extra = if glyph.is_some() { 23. } else { 0. };
    let mut job = text(name, 13.5, SEMI, ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width((r.width() - 16. - extra).max(1.));
    let g = ui.painter().layout_job(job);
    let start = r.center().x - (g.size().x + extra) / 2.;
    if let Some(icon_id) = glyph {
        icon(ui.painter(), icon_id, pos2(start + 7., r.center().y), 14., if icon_id == Icon::Stop { pal.red } else { ink }, bg);
    }
    ui.painter().galley(pos2(start + extra, r.center().y - g.size().y / 2.), g, ink);
    b
}

pub fn dropdown(ui: &Ui, r: Rect, label: &str, name: &str, enabled: bool) -> Response {
    let pal = palette(ui.ctx());
    let b = ui.interact(r, ui.scope_id().with(("lista", label)), if enabled { Sense::click() } else { Sense::hover() });
    b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, enabled, format!("{label}: {name}")));
    let edge = if enabled && (b.hovered() || b.has_focus()) { pal.quiet } else { pal.edge };
    panel(ui, r, pal.paper, edge);
    line_at(
        ui.painter(),
        r.left_center() + vec2(11., 0.),
        egui::Align2::LEFT_CENTER,
        text(name, SMALL, MEDIUM, if enabled { pal.ink } else { pal.quiet }),
        r.width() - 38.,
    );
    icon(ui.painter(), Icon::Chevron, r.right_center() - vec2(15., 0.), 9., pal.quiet, pal.paper);
    b.on_hover_text(format!("{label} · {name}"))
}

pub fn end_of(r: Rect, width: f32, height: f32) -> Rect {
    Rect::from_center_size(r.right_center() - vec2(width / 2., 0.), vec2(width, height))
}

pub fn section(ui: &mut Ui, title: &str, pal: Palette) {
    let r = slot(ui, 44.);
    label(ui, r.translate(vec2(0., 5.)), title, 17., SEMI, pal.ink);
}

pub fn shortcut(ui: &Ui, r: Rect, key: &str, pal: Palette) {
    let mut right = r.right();
    for k in key.split('+').rev() {
        let job = text(k, SMALL, MEDIUM, pal.ink);
        let g = ui.painter().layout_job(job);
        let width = (g.size().x + 16.).max(26.);
        let chip = Rect::from_center_size(pos2(right - width / 2., r.center().y), vec2(width, 25.));
        ui.painter().rect(chip, 5., pal.side, (1., pal.edge), StrokeKind::Inside);
        ui.painter().galley(chip.center() - g.size() / 2., g, pal.ink);
        right -= width + 5.;
    }
}
