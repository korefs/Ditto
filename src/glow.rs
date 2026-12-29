//! A luz que desce do alto da tela com a voz: movimento, cores e medidas do Voice Glow 0.5.0, de Jakub Antalik (MIT, ver
//! `LICENSES.md`), de cabeça para baixo. As outras animações que descem usam o mesmo movimento.
//! Aqui só a conta; quem pinta é `light.rs` do programa.
use crate::i18n as t;
use crate::ring::{Follower, Style};
use std::f64::consts::{PI, TAU};

pub const LOBES: usize = 7;
/// Lugar, largura, altura e a faixa de som que cada mancha de cor segue.
const SHAPES: [(f64, f64, f64, usize); LOBES] = [(0.0, 74.0, 46.0, 0), (-36.0, 54.0, 40.0, 1), (36.0, 54.0, 40.0, 1), (-72.0, 48.0, 32.0, 2), (72.0, 48.0, 32.0, 2), (-108.0, 42.0, 26.0, 1), (108.0, 42.0, 26.0, 1)];
const SPACING: f64 = 0.85;
const SPAN: f64 = 36.0 * LOBES as f64 * SPACING;
const REACH: f64 = 1.2;
const SPREAD: f64 = 1.05;
const FLOW: f64 = 48.0;
const BEND: f64 = 60.0;
const IDLE: f64 = 0.18;
/// Mais ligeiro que o original (0,325 e 0,86), para acompanhar as frases.
const RISE: (f64, f64) = (0.14, 0.5);
const GAIN: f64 = 2.2;
const THRESHOLD: f64 = 0.02;

/// Nome guardado, nome na tela e as cores.
pub const PALETTES: [(&str, t::Label, [[u8; 3]; LOBES]); 8] = [
    ("colorido", t::COLORFUL, [[255, 70, 120], [60, 190, 255], [175, 70, 255], [60, 220, 130], [255, 150, 40], [90, 100, 255], [40, 200, 190]]),
    ("oceano", t::OCEAN, [[80, 140, 255], [40, 200, 230], [120, 90, 255], [30, 170, 210], [160, 80, 240], [60, 110, 255], [40, 190, 180]]),
    ("por-do-sol", t::SUNSET, [[255, 110, 60], [255, 180, 40], [255, 60, 90], [255, 210, 80], [240, 70, 140], [255, 140, 50], [230, 50, 110]]),
    ("floresta", t::FOREST, [[70, 220, 120], [40, 200, 180], [140, 230, 80], [30, 170, 140], [190, 235, 70], [50, 190, 110], [30, 150, 120]]),
    ("doce", t::CANDY, [[255, 90, 170], [255, 120, 220], [210, 80, 255], [255, 150, 190], [180, 110, 255], [255, 70, 140], [230, 100, 240]]),
    ("gelo", t::ICE, [[150, 230, 255], [90, 200, 255], [190, 240, 255], [120, 190, 255], [160, 220, 250], [80, 170, 255], [200, 235, 255]]),
    ("ouro", t::GOLD, [[255, 200, 70], [255, 170, 40], [255, 220, 110], [240, 150, 30], [255, 235, 140], [230, 160, 40], [250, 210, 90]]),
    ("cinza", t::GRAY, [[215, 215, 215], [180, 180, 180], [190, 190, 190], [160, 160, 160], [170, 170, 170], [150, 150, 150], [155, 155, 155]]),
];

/// Depois das prontas vêm as cores da própria pessoa.
pub const MINE: usize = PALETTES.len();

/// O que a pessoa escolhe. `gain`, `reach` e `speed` vão de 0 a 1, e 0,5 é o normal.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub dots: bool,
    pub palette: usize,
    pub gain: f32,
    pub reach: f32,
    pub speed: f32,
    pub mine: [[u8; 3]; 4],
}

impl Default for Look {
    fn default() -> Self {
        Look { dots: false, palette: 0, gain: 0.5, reach: 0.5, speed: 0.5, mine: [[255, 60, 120], [255, 170, 40], [60, 200, 255], [150, 80, 255]] }
    }
}

impl Look {
    pub fn gained(&self) -> f64 {
        self.gain as f64 * 2.0
    }
    pub fn reached(&self) -> f64 {
        0.5 + self.reach as f64
    }
    pub fn paced(&self) -> f64 {
        self.speed as f64 * 2.0
    }
    pub fn colors(&self) -> [[u8; 3]; LOBES] {
        // a volta inteira sem duas iguais lado a lado
        PALETTES.get(self.palette).map_or_else(|| [0, 1, 2, 3, 0, 2, 1].map(|i| self.mine[i]), |p| p.2)
    }
    /// As cores em volta do anel, de 10 em 10 graus. Nada nas de sempre: ele tem as dele.
    pub fn wheel(&self) -> Option<[[f32; 3]; 37]> {
        let c = self.colors();
        (self.palette != 0).then(|| {
            std::array::from_fn(|i| {
                let at = i as f32 / 36.0 * LOBES as f32;
                let (a, b, t) = (c[at as usize % LOBES], c[(at as usize + 1) % LOBES], at.fract());
                std::array::from_fn(|k| (a[k] as f32 * (1.0 - t) + b[k] as f32 * t) / 255.0)
            })
        })
    }
}

/// Um instante pronto para pintar, em pontos a partir do meio da borda.
#[derive(Clone, Debug)]
pub struct Frame {
    pub lobes: [[f32; 3]; LOBES], // lugar, largura e altura
    pub colors: [[f32; 3]; LOBES],
    pub fringes: [[f32; 3]; 3], // as cores do arco: longe da borda, no meio e perto
    pub h: f32,
    pub w: f32,
    pub lift: f32,
    pub glow: f32,
    pub bend: f32,
    pub level: f32,
    pub dots: bool,
    pub style: Style,
    pub bands: [f32; 3],
    pub run: f32, // o relógio, que anda mais depressa com a voz
}

#[derive(Default)]
pub struct Light {
    ear: Follower,
    level: f64,
    bands: [f64; 3],
    phase: f64,
    t: f64,
    run: f64,
}

fn shape(raw: f64, threshold: f64) -> f64 {
    let t = ((raw - threshold) / (1.0 - threshold)).max(0.0);
    ((1.0 - (-3.0 * t).exp()) / (1.0 - (-3f64).exp())).min(1.0)
}

fn follow(prev: f64, to: f64, dt: f64) -> f64 {
    prev + (to - prev) * (1.0 - (-dt / if to > prev { RISE.0 } else { RISE.1 }).exp())
}

impl Light {
    pub fn read(&mut self, wave: &[f32], hz: f64, dt: f64) {
        self.ear.read(wave, hz, dt);
    }
    pub fn pretend(&mut self, level: f64) {
        self.ear.pretend(level);
    }
    pub fn silence(&mut self) {
        self.ear.silence();
    }

    pub fn step(&mut self, dt: f64, look: &Look, style: Style) -> Frame {
        self.ear.step(dt, false);
        self.t += dt;
        let gain = GAIN * look.gained();
        let (level, bands) = self.ear.raw();
        self.level = follow(self.level, shape(level * gain, THRESHOLD), dt);
        for (b, raw) in self.bands.iter_mut().zip(bands) {
            *b = follow(*b, shape(raw * gain * 0.6, THRESHOLD * 0.6), dt);
        }
        let breath = 0.5 + 0.5 * (TAU * self.t / 4.0).sin();
        let eff = self.level + (1.0 - self.level) * IDLE * breath;
        self.run += dt * (0.45 + 1.5 * eff) * look.paced();
        self.phase = (self.phase + FLOW * eff * dt * look.paced()).rem_euclid(SPAN);
        let w = 0.85 + SPREAD * eff;
        let h = 0.5 + REACH * look.reached() * eff;
        let lobes = SHAPES.map(|(x, wide, high, band)| {
            let x = (x * SPACING + self.phase + SPAN / 2.0).rem_euclid(SPAN) - SPAN / 2.0;
            // some antes de dar a volta, para não pular de um lado ao outro
            let edge = (1.0 - (x / (SPAN / 2.0 + 4.0)).powi(2)).max(0.0);
            [x * w, wide * w, high * h * ((0.6 + 0.7 * self.bands[band]) * edge).max(0.02)].map(|v| v as f32)
        });
        let grey = PALETTES.get(look.palette).is_some_and(|p| p.0 == "cinza");
        // as cores passeiam um pouco; as que a pessoa escolheu ficam como ela escolheu
        let hue = if grey || look.palette == MINE { 0.0 } else { 24.0 * -(TAU * self.t / 12.0).cos() };
        let tint = |c: [u8; 3]| tint(c, hue, if grey { 0.0 } else if look.palette == MINE { 1.0 } else { 1.2 });
        Frame {
            lobes,
            colors: look.colors().map(tint),
            fringes: [[255, 70, 80], [90, 255, 150], [80, 140, 255]].map(tint),
            h: h as f32,
            w: w as f32,
            lift: (BEND * look.reached() * eff) as f32,
            glow: ((0.15 + 0.85 * eff) * if grey { 0.75 } else { 1.0 }) as f32,
            bend: eff as f32,
            level: self.level as f32,
            dots: look.dots,
            style,
            bands: self.bands.map(|b| b as f32),
            run: self.run as f32,
        }
    }
}

/// Gira as cores, clareia e satura, como os filtros do navegador.
fn tint(c: [u8; 3], hue: f64, sat: f64) -> [f32; 3] {
    let c = c.map(|v| v as f64 / 255.0);
    let (s, k) = (hue * PI / 180.0).sin_cos();
    let mul = |m: [[f64; 3]; 3], c: [f64; 3]| m.map(|r| (r[0] * c[0] + r[1] * c[1] + r[2] * c[2]).clamp(0.0, 1.0));
    let (r, g, b) = (0.213, 0.715, 0.072);
    let turned = mul(
        [
            [r + k * 0.787 - s * r, g - k * g - s * g, b - k * b + s * 0.928],
            [r - k * r + s * 0.143, g + k * 0.285 + s * 0.14, b - k * b - s * 0.283],
            [r - k * r - s * 0.787, g - k * g + s * g, b + k * 0.928 + s * b],
        ],
        c,
    );
    let lit = turned.map(|v| (v * 1.15).min(1.0));
    let q = 1.0 - sat;
    mul([[r + (1.0 - r) * sat, g * q, b * q], [r * q, g + (1.0 - g) * sat, b * q], [r * q, g * q, b + (1.0 - b) * sat]], lit).map(|v| v as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(l: &mut Light, look: &Look, level: f64, secs: f64) -> Frame {
        let mut f = None;
        for _ in 0..(secs * 60.0) as usize {
            l.pretend(level);
            f = Some(l.step(1.0 / 60.0, look, Style::Light));
        }
        f.unwrap()
    }
    fn tall(f: &Frame) -> f32 {
        f.lobes.iter().fold(0.0, |a, l| a.max(l[2]))
    }

    /// Desce com a voz, recolhe no silêncio, e as escolhas mudam o tamanho sem sair da janela do anel (720 × 250).
    #[test]
    fn desce_com_a_voz() {
        let (mut l, mut look) = (Light::default(), Look::default());
        let rest = run(&mut l, &look, 0.0, 2.0);
        let said = run(&mut l, &look, 0.3, 1.0);
        let after = run(&mut l, &look, 0.0, 4.0);
        assert!(tall(&said) > 1.8 * tall(&rest) && tall(&after) < 1.4 * tall(&rest), "{} {} {}", tall(&rest), tall(&said), tall(&after));
        look.gain = 0.1;
        assert!(tall(&run(&mut Light::default(), &look, 0.1, 1.0)) < tall(&run(&mut Light::default(), &Look::default(), 0.1, 1.0)));
        look = Look { gain: 1.0, reach: 1.0, ..look };
        let mut l = Light::default();
        for _ in 0..600 {
            let f = run(&mut l, &look, 1.0, 0.02);
            // 1,875 e 0,7475 são as medidas da camada mais larga em `light.rs`, e 0,77 é onde cada mancha termina
            assert!(f.lobes.iter().all(|l| l[2] * 1.875 * 0.77 < 246.0 && l[0].abs() + l[1] * 0.7475 * 0.77 < 360.0), "{:?}", f.lobes);
        }
    }

    #[test]
    fn cinza_nao_tem_cor() {
        let f = Light::default().step(0.016, &Look { palette: 7, ..Look::default() }, Style::Light);
        assert!(f.colors.iter().all(|c| (c[0] - c[2]).abs() < 0.01 && (c[0] - c[1]).abs() < 0.01));
    }

    /// As cores da pessoa saem na tela como ela escolheu, na luz e no anel; e o anel de sempre não muda.
    #[test]
    fn cores_da_pessoa() {
        let look = Look { palette: MINE, mine: [[200, 0, 0]; 4], ..Look::default() };
        let f = run(&mut Light::default(), &look, 0.3, 3.0);
        assert!(f.colors.iter().all(|c| c[0] > 0.75 && c[1] < 0.01 && c[2] < 0.01), "{:?}", f.colors);
        assert!(look.wheel().unwrap().iter().all(|c| (c[0] - 200.0 / 255.0).abs() < 0.01 && c[1] == 0.0));
        assert!(Look::default().wheel().is_none());
    }
}
