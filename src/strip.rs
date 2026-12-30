//! O anel no alto da tela: aparece enquanto o programa ouve e se dobra com a voz. O texto vai direto para onde está o cursor,
//! ou, se a pessoa quiser, aparece embaixo do anel até ela terminar de falar.
use crate::glass::{self, Pane};
use crate::{aura, light};
use ditado::behind::{Back, Behind, Glass};
#[cfg(windows)]
use ditado::behind::leave_out;
use ditado::glow::{Light, Look};
use crate::design::*;
use ditado::engine::{Phase, View};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ditado::ring::{Follower, Style, frame};
#[cfg(windows)]
use ditado::win;
use eframe::egui::{self, text::LayoutJob, Color32, Pos2, Rect, Ui, Vec2, ViewportBuilder, ViewportId, pos2, vec2};

const NAME: &str = "Ditto, anel";
const SIZE: [f32; 2] = [720.0, 250.0];
/// O Windows pinta um risco na primeira linha da janela: ela começa fora da tela.
const UP: f32 = 4.0;
/// O quadrado do anel, com o espaço do brilho em volta.
const RING: f32 = 104.0;

/// O quadro do texto: a largura das linhas, quantas aparecem e o espaço em volta.
const WIDE: f32 = 440.0;
const LINES: usize = 3;
const LINE: f32 = 21.0;
/// A altura do quadro de vidro sem texto.
const BARE: f32 = 112.0;
const PAD: Vec2 = vec2(18.0, 11.0);

#[derive(Default)]
pub struct Strip {
    said: Said,
    pub open: bool,
    voice: Follower,
    light: Light,
    shown: f32,
    last: Option<Instant>,
    #[cfg(windows)]
    raised: Option<Instant>,
    #[cfg(windows)]
    hwnd: Option<isize>,
    behind: Option<Behind>, // só existe depois que alguém liga o vidro
    #[cfg(windows)]
    out: Option<bool>, // a janela já saiu das fotos da tela? com o vidro, precisa
    day: f32, // 1: o que está atrás é claro, e as letras ficam escuras
}

/// O que o anel precisa saber, copiado para não segurar o `View` enquanto pinta.
pub struct Heard {
    wave: Vec<f32>,
    hz: u32,
    finishing: bool,
    note: Option<String>,
    style: Style,
    look: Look,
    glass: Glass,
    said: Option<[String; 2]>, // o que já está certo, e o que ainda pode mudar
}

impl Heard {
    /// Nada se o programa não está ouvindo.
    pub fn from(v: &View) -> Option<Heard> {
        let n = v.now.as_ref()?;
        let said = (v.settings.preview || n.translation.is_some()).then(|| {
            let join = |mut a: Vec<&str>| {
                a.retain(|s| !s.is_empty());
                a.join(" ")
            };
            let mut fixed = join(n.paras.iter().map(|p| p.text.as_str()).collect());
            if let Some(pair) = &n.translation { fixed = format!("{pair}  {fixed}"); }
            [fixed, join(n.open.iter().flat_map(|o| [o.open.as_str(), o.tail.as_str()]).collect())]
        });
        Some(Heard { said, wave: n.wave.clone(), hz: n.hz, finishing: v.phase == Phase::Finishing, note: v.note.as_ref().map(|n| n.0.to_string()), style: v.settings.ring, look: v.settings.glow, glass: v.settings.glass })
    }
}

/// A janela do anel existe sempre, fora da tela: abrir uma a cada Alt mostraria a animação do Windows e um fundo branco.
pub fn show(s: &mut Strip, ctx: &egui::Context, now: Option<Heard>) {
    s.open = now.is_some();
    #[cfg(unix)]
    if !s.open {
        s.voice = Follower::default();
        s.light = Light::default();
        s.said = Said::default();
        s.shown = 0.0;
        s.last = None;
        return;
    }
    #[cfg(unix)]
    let position = ctx.input(|i| [(i.viewport().monitor_size.unwrap_or_default().x - SIZE[0]).max(0.) / 2., -UP]);
    #[cfg(windows)]
    let position = [-4000.0, 0.0];
    let builder = ViewportBuilder::default()
        .with_title(NAME)
        .with_inner_size(SIZE)
        .with_position(position)
        .with_decorations(false)
        .with_transparent(true)
        .with_has_shadow(false)
        .with_mouse_passthrough(true)
        .with_resizable(false)
        .with_taskbar(false)
        .with_always_on_top()
        .with_active(false);
    ctx.show_viewport_immediate(ViewportId::from_hash_of("faixa"), builder, |ui, _| {
        #[cfg(windows)]
        if s.hwnd.is_none() {
            s.hwnd = win::find(NAME);
        }
        #[cfg(windows)]
        if let Some(h) = s.hwnd {
            win::keep_inactive(h);
            win::bare(h);
            let hide = cfg!(feature = "teste") && std::env::var_os("DITADO_CHIP").is_none();
            let raise = s.raised.is_none_or(|t| t.elapsed() > Duration::from_millis(500));
            if raise {
                s.raised = Some(Instant::now());
            }
            // antes de aparecer: com o vidro ela não pode estar no próprio retrato
            let out = now.as_ref().map_or(s.out == Some(true), |n| n.glass.back == Back::Glass && !(cfg!(feature = "teste") && std::env::var_os("DITADO_FUNDO").is_some()));
            if s.out.unwrap_or(false) != out {
                s.out = Some(leave_out(h, out) && out);
            }
            win::on_top_edge(h, s.open && !hide, UP, raise);
        }
        let Some(n) = &now else {
            s.voice = Follower::default();
            s.light = Light::default();
            s.said = Said::default();
            s.shown = 0.0;
            s.last = None;
            #[cfg(windows)]
            if let Some(b) = &s.behind {
                b.rest();
            }
            return;
        };
        let t = Instant::now();
        let dt = s.last.replace(t).map_or(1.0 / 60.0, |l| (t - l).as_secs_f32()).min(0.05);
        s.shown = (s.shown + dt / 0.18).min(1.0);
        let mid = ui.max_rect().center().x;
        let falls = n.style.falls();
        let whole = ui.max_rect();
        let over = falls && n.glass.over;
        let top = pos2(mid, UP + if over { 12.0 } else if falls { 72.0 } else { RING + 4.0 });
        let glassy = s.look_behind(ui, &n.glass);
        let around = glassy && n.glass.around;
        let back = if glassy || n.glass.back == Back::Shadow { n.glass.back } else { Back::Black };
        s.said.ink(s.day);
        let g = n.said.as_ref().and_then(|[sure, open]| s.said.arrange(ui, sure, open, dt));
        let pane = |rect, radius, show| Pane { rect, radius, down: UP, glass: n.glass, day: s.day, show };
        let said = g.is_some().then(|| s.said.rect(top));
        let mut room = light::Room::free(UP);
        if let Some(b) = s.behind.as_ref().filter(|_| glassy) {
            // o vidro é só do texto; se a pessoa quiser, o anel fica numa gota, e o que desce, num quadro pendurado na borda
            let hangs = |low: f32| Rect::from_min_max(pos2(mid - WIDE / 2.0 - PAD.x, -60.0), pos2(mid + WIDE / 2.0 + PAD.x, low));
            if falls && around {
                room.low = s.said.low(top, UP + BARE);
                glass::paint(ui, whole, pane(hangs(room.low), 26.0, s.shown), &b.seen, false);
            } else {
                if around {
                    let drop = Rect::from_center_size(pos2(mid, UP + RING / 2.0), Vec2::splat(RING - 6.0));
                    glass::paint(ui, whole, pane(drop, drop.width() / 2.0, s.shown), &b.seen, false);
                }
                if let Some(r) = said {
                    glass::paint(ui, whole, pane(r, 18.0, s.said.shown), &b.seen, false);
                }
            }
        }
        if falls {
            if n.finishing {
                s.light.silence();
            } else {
                s.light.read(&n.wave, n.hz as f64, dt as f64);
            }
        } else {
            if n.finishing {
                s.voice.silence();
            } else {
                s.voice.read(&n.wave, n.hz as f64, dt as f64);
            }
            s.voice.step(dt as f64, n.finishing);
            let ring = Rect::from_center_size(pos2(mid, UP + RING / 2.0), vec2(RING, RING));
            aura::paint(ui, ring, frame(RING as f64, s.voice.t, &s.voice.voice, n.style), n.look.wheel(), s.shown);
        }
        ui.ctx().request_repaint_after(Duration::from_millis(16));
        let low = said.map_or(top.y, |r| r.bottom()).max(if falls && around { UP + BARE } else { 0.0 });
        // o preto que não sobe fica pendurado na borda, e a animação desce por dentro dele
        let hangs = back == Back::Black && falls && !over;
        if said.is_some() && hangs {
            s.said.back(ui, top, true);
        }
        if falls {
            // por cima do vidro e por baixo das letras: atrás delas enfraquece
            match said {
                Some(r) if hangs || (around && !over) => {
                    room.hole = Rect::from_min_max(pos2(-1e4, r.top() + PAD.y), pos2(1e4, 1e4));
                    room.soft = [-6.0, 14.0];
                }
                Some(r) if back == Back::Glass => {
                    room.hole = r;
                    room.soft = if around { [-6.0, 14.0] } else { [-1.5, 0.5] };
                }
                Some(r) if back == Back::Shadow => (room.hole, room.shade) = (r, SHADE * s.said.shown),
                _ => {}
            }
            light::paint(ui, whole, s.light.step(dt as f64, &n.look, n.style), room, 1.0, s.shown);
        }
        match (said, back) {
            (Some(r), Back::Shadow) if !falls => shade(ui, r, s.said.shown),
            (Some(_), Back::Black) if !hangs => s.said.back(ui, top, false),
            _ => {}
        }
        if let Some(g) = g {
            s.said.write(ui, top, falls, g);
        }
        if let Some(note) = &n.note {
            let p = ui.painter();
            let g = p.layout_job(text(note, SMALL, REGULAR, if glassy { ink(s.day)[0] } else { Color32::from_gray(200) }));
            let chip = Rect::from_center_size(pos2(mid, low + 14.0), g.size() + vec2(26.0, 12.0));
            match s.behind.as_ref().filter(|_| glassy) {
                Some(b) => glass::paint(ui, whole, Pane { rect: chip, radius: chip.height() / 2.0, down: UP, glass: n.glass, day: s.day, show: s.shown }, &b.seen, false),
                None => _ = p.rect_filled(chip, chip.height() / 2.0, Color32::BLACK),
            }
            p.galley(chip.center() - g.size() / 2.0, g, Color32::WHITE);
        }
    });
}

/// Quanto a sombra escurece.
const SHADE: f32 = 0.8;

/// Uma sombra macia atrás das letras, sem caixa nenhuma. A que fica na frente do que desce é pintada junto com ele, em `light`.
pub fn shade(ui: &Ui, r: Rect, show: f32) {
    let mut p = ui.painter().clone();
    p.set_opacity(show);
    p.add(egui::Shadow { offset: [0, 0], blur: 30, spread: 2, color: Color32::from_black_alpha((SHADE * 255.0) as u8) }.as_shape(r, 18));
}

/// A cor do texto certo e a do que ainda pode mudar. `day` de 0 a 1: do fundo escuro ao claro.
fn ink(day: f32) -> [Color32; 2] {
    let mix = |a: f32, b: f32| Color32::from_gray(egui::lerp(a..=b, day) as u8);
    [mix(245.0, 18.0), mix(190.0, 84.0)]
}

impl Strip {
    /// Pede o retrato do que está atrás. Falso enquanto o vidro está desligado, não há retrato, ou este Windows não deixa.
    fn look_behind(&mut self, ui: &Ui, glass: &Glass) -> bool {
        if glass.back != Back::Glass {
            self.day = 0.0;
            return false;
        }
        let b = self.behind.get_or_insert_default();
        let px = ui.ctx().pixels_per_point();
        let near = ui.input(|i| i.stable_dt).min(0.05) / 0.2;
        if cfg!(feature = "teste") && std::env::var_os("DITADO_FUNDO").is_some() {
            // nas fotos do teste, uma paisagem de mentira: a janela fora da tela não tem nada atrás
            let bright = std::env::var("DITADO_FUNDO").is_ok_and(|v| v == "claro");
            b.seen.lock().unwrap().get_or_insert_with(|| glass::scene((SIZE[0] * px) as usize, ((SIZE[1] - UP) * px) as usize, bright));
        } else {
            #[cfg(unix)]
            return false;
            #[cfg(windows)]
            let Some((h, true)) = self.hwnd.zip(self.out) else { return false };
            #[cfg(windows)]
            b.ask(win::seen_area(h));
        }
        let seen = b.seen.lock().unwrap();
        let Some(shot) = &*seen else { return false };
        // onde ficam as letras; perto do meio-termo não muda, para não ficar piscando
        let light = shot.light([(SIZE[0] - WIDE) / 2.0 * px, 60.0 * px, WIDE * px, 90.0 * px]);
        let to = if light > 0.62 { 1.0 } else if light < 0.5 { 0.0 } else { self.day.round() };
        self.day += (to - self.day).clamp(-near, near);
        #[cfg(feature = "teste")]
        if let Some(f) = std::env::var_os("DITADO_RETRATO") {
            let _ = std::fs::write(f, [&(shot.size[0] as u32).to_le_bytes()[..], &(shot.size[1] as u32).to_le_bytes(), &shot.pixels].concat());
        }
        true
    }
}

/// O texto embaixo do anel: só as últimas linhas. As novas entram por baixo e as antigas somem por cima.
#[derive(Default)]
struct Said {
    from: usize, // as letras antes desta já saíram há tempo: não se arruma mais as linhas delas
    size: Vec2,
    up: f32, // quanto o texto já subiu
    shown: f32,
    day: f32,
}

impl Said {
    fn ink(&mut self, day: f32) {
        self.day = day;
    }

    /// Onde o quadro termina: em `bare` sem texto, e descendo até caber quando ele chega.
    fn low(&self, top: Pos2, bare: f32) -> f32 {
        egui::lerp(bare..=self.rect(top).bottom().max(bare), self.shown)
    }

    /// Arruma as linhas e anda com a animação. Nada enquanto não há texto.
    fn arrange(&mut self, ui: &Ui, sure: &str, open: &str, dt: f32) -> Option<Arc<egui::Galley>> {
        let space = if sure.is_empty() || open.is_empty() { "" } else { " " };
        let count = sure.chars().count();
        let [dry, wet] = ink(self.day);
        if self.from >= count + space.len() + open.chars().count() {
            (self.from, self.up) = (0, 0.0);
        }
        let job = |from: usize| {
            let mut j = LayoutJob::default();
            let line = |c| egui::TextFormat { line_height: Some(LINE), valign: egui::Align::Center, ..format(15.0, REGULAR, c) };
            j.append(&sure.chars().skip(from).collect::<String>(), 0.0, line(dry));
            j.append(&format!("{space}{open}").chars().skip(from.saturating_sub(count)).collect::<String>(), 0.0, line(wet));
            j.wrap.max_width = WIDE;
            j
        };
        let mut g = ui.painter().layout_job(job(self.from));
        if g.text().trim().is_empty() {
            return None;
        }
        // uma fala longa não pode ser arrumada inteira 60 vezes por segundo; corta no começo de uma linha, e as outras ficam iguais
        if g.rows.len() > 4 * LINES {
            let gone = 2 * LINES;
            self.from += g.rows[..gone].iter().map(|r| r.char_count_including_newline().0).sum::<usize>();
            self.up -= gone as f32 * LINE;
            g = ui.painter().layout_job(job(self.from));
        }
        let rows = g.rows.len();
        let to = vec2(g.size().x, rows.min(LINES) as f32 * LINE);
        let near = 1.0 - (-dt / 0.07).exp();
        if self.shown == 0.0 {
            self.size = to;
        }
        // para os lados cresce ligeiro, para não cortar a palavra que chega
        let wide = if to.x > self.size.x { 1.0 - (-dt / 0.025).exp() } else { near };
        self.size += (to - self.size) * vec2(wide, near);
        self.up += (rows.saturating_sub(LINES) as f32 * LINE - self.up) * near;
        self.shown = (self.shown + dt / 0.15).min(1.0);
        Some(g)
    }

    fn rect(&self, top: Pos2) -> Rect {
        Rect::from_min_size(top - vec2(self.size.x / 2.0 + PAD.x, 0.0), self.size + 2.0 * PAD)
    }

    /// O fundo preto. Com a luz ele fica pendurado na borda da tela, e ela desce por dentro dele.
    fn back(&self, ui: &Ui, top: Pos2, hangs: bool) {
        let r = self.rect(top);
        let mut p = ui.painter().clone();
        p.set_opacity(self.shown);
        if hangs {
            let half = WIDE / 2.0 + PAD.x;
            let all = Rect::from_min_max(pos2(top.x - half, 0.0), pos2(top.x + half, r.bottom()));
            p.rect_filled(all, egui::CornerRadius { nw: 0, ne: 0, sw: 24, se: 24 }, Color32::BLACK);
        } else {
            p.rect_filled(r, 16.0, Color32::BLACK);
        }
    }

    fn write(&self, ui: &Ui, top: Pos2, hangs: bool, g: Arc<egui::Galley>) {
        let mut r = self.rect(top);
        if hangs {
            r = r.expand2(vec2(40.0, 0.0)); // o fundo já é largo: nada a cortar dos lados
        }
        // a linha que sai vai sumindo; a máscara é nas letras, porque atrás delas pode estar a luz
        for y in 0..LINE as usize {
            let y = y as f32;
            self.slice(ui, top, r, &g, y, 1.0, if self.up > 0.5 { 0.15 + 0.85 * y / LINE } else { 1.0 });
        }
        self.slice(ui, top, r, &g, LINE, self.size.y + PAD.y - LINE, 1.0);
    }

    fn slice(&self, ui: &Ui, top: Pos2, r: Rect, g: &Arc<egui::Galley>, from: f32, high: f32, seen: f32) {
        let y = r.top() + PAD.y + from;
        let mut p = ui.painter().with_clip_rect(Rect::from_min_max(pos2(r.left(), y), pos2(r.right(), y + high)));
        p.set_opacity(self.shown * seen);
        p.galley(self.rect(top).min + PAD - vec2(0.0, self.up), g.clone(), Color32::WHITE);
    }
}
