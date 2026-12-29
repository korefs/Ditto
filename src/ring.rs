//! O movimento do anel de voz: portado do Voice Ring 0.2.0, de Jakub Antalik (MIT, ver `LICENSES.md`).
//! Aqui só a conta; quem pinta é `aura.rs` do programa.
use crate::i18n as t;
use std::collections::VecDeque;
use std::f64::consts::{PI, TAU};

/// Como o anel responde à voz.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Style {
    Pulse, // abre de dentro para fora a cada sílaba e fecha, como uma onda de som
    Sway,  // o do Voice Ring: dobra e balança
    // sem anel: estas descem do alto da tela, com o movimento de `glow.rs`
    Light,
    Ribbons,
    Bars,
    Drops,
    Aurora,
    Sparks,
}

impl Style {
    pub fn falls(self) -> bool {
        !matches!(self, Style::Pulse | Style::Sway)
    }
}

/// Com o nome guardado nas configurações e o que aparece na tela.
pub const STYLES: [(Style, &str, t::Label, t::Label); 8] = [
    (Style::Pulse, "pulsar", t::PULSE, t::PULSE_HINT),
    (Style::Sway, "ondular", t::SWAY, t::SWAY_HINT),
    (Style::Light, "luz", t::LIGHT, t::LIGHT_HINT),
    (Style::Ribbons, "fitas", t::RIBBONS, t::RIBBONS_HINT),
    (Style::Bars, "barras", t::BARS, t::BARS_HINT),
    (Style::Drops, "gotas", t::DROPS, t::DROPS_HINT),
    (Style::Aurora, "aurora", t::AURORA, t::AURORA_HINT),
    (Style::Sparks, "faiscas", t::SPARKS, t::SPARKS_HINT),
];

pub const RINGS: usize = 6;
pub const SEGS: usize = 96;
/// Quantas amostras de som cada leitura usa.
pub const WINDOW: usize = 1024;

/// O que a voz faz agora, já suavizado, de 0 a 1.
#[derive(Default, Clone, Debug)]
pub struct Voice {
    pub level: f64,
    pub bands: [f64; 3],
    pub soft: f64,
    pub soft_bands: [f64; 3],
    pub drive: f64,
    pub processing: f64,
    pub spin: f64,
    /// Quanto cada anel está aberto, do de dentro ao de fora.
    pub open: [f64; RINGS],
}

/// Quanto cada anel fica atrás do de dentro, em segundos: é o que faz a abertura correr para fora.
const LAG: f64 = 0.035;
/// A abertura acompanha a sílaba: abre logo e fecha antes da próxima.
const BEAT: (f64, f64) = (0.045, 0.1);
/// Em quantos segundos se esquece a sílaba mais forte, que serve de medida para as outras.
const RECALL: f64 = 1.5;

/// Acompanha o som: sobe rápido, desce devagar, e respira no silêncio.
pub struct Follower {
    pub voice: Voice,
    pub t: f64,
    clock: f64,
    level: f64,
    bands: [f64; 3],
    floor: [f64; 3],
    heard: f64,
    raw: (f64, [f64; 3]),
    smooth: Vec<f64>,
    beat: f64,
    loud: f64, // a sílaba mais forte dos últimos instantes
    past: VecDeque<(f64, f64)>, // quando, e quanto estava aberto
}

const SENSITIVITY: f64 = 0.85;
const THRESHOLD: f64 = 0.04;
const ATTACK: f64 = 0.06;
const RELEASE: f64 = 0.32;
const IDLE: f64 = 0.1;
const CALM: f64 = 0.4;
const RATE: f64 = 1.6;
const DRIVE_GAIN: f64 = 2.0 * 0.9;
const SOFT: (f64, f64) = (0.35, 0.9);
/// Hz: peito, vogais, chiado.
const BANDS: [(f64, f64); 3] = [(80.0, 300.0), (300.0, 2000.0), (2000.0, 6000.0)];

fn shape(raw: f64, threshold: f64) -> f64 {
    if raw <= threshold {
        return 0.0;
    }
    let t = (raw - threshold) / (1.0 - threshold);
    ((1.0 - (-3.0 * t).exp()) / (1.0 - (-3f64).exp())).clamp(0.0, 1.0)
}

fn follow(prev: f64, to: f64, dt: f64, (up, down): (f64, f64)) -> f64 {
    prev + (to - prev) * (1.0 - (-dt / if to > prev { up } else { down }).exp())
}

impl Default for Follower {
    fn default() -> Self {
        Follower { voice: Voice::default(), t: 0.0, clock: 0.0, level: 0.0, bands: [0.0; 3], floor: [1.0; 3], heard: 0.0, raw: Default::default(), smooth: vec![0.0; WINDOW / 2], beat: 0.0, loud: 0.0, past: VecDeque::new() }
    }
}

impl Follower {
    /// Lê as últimas `WINDOW` amostras, como o AnalyserNode do navegador.
    pub fn read(&mut self, wave: &[f32], hz: f64, dt: f64) {
        self.listen(wave, hz, dt, SENSITIVITY);
    }

    fn listen(&mut self, wave: &[f32], hz: f64, dt: f64, sensitivity: f64) {
        if wave.len() != WINDOW {
            return self.silence();
        }
        let rms = (wave.iter().map(|&x| x as f64 * x as f64).sum::<f64>() / WINDOW as f64).sqrt();
        self.raw.0 = rms * 5.0 * sensitivity;
        let mut z: Vec<(f64, f64)> = wave
            .iter()
            .enumerate()
            .map(|(i, &x)| {
                let a = TAU * i as f64 / WINDOW as f64;
                (x as f64 * (0.42 - 0.5 * a.cos() + 0.08 * (2.0 * a).cos()), 0.0)
            })
            .collect();
        fft(&mut z);
        for (s, z) in self.smooth.iter_mut().zip(&z) {
            *s = 0.5 * *s + 0.5 * z.0.hypot(z.1) / WINDOW as f64;
        }
        let bin = hz / WINDOW as f64;
        for (b, (lo, hi)) in BANDS.into_iter().enumerate() {
            let from = (lo / bin).floor() as usize;
            let to = ((hi / bin).ceil() as usize).clamp(from, self.smooth.len() - 1);
            let bytes = self.smooth[from..=to].iter().map(|s| (255.0 * (20.0 * s.log10() + 100.0) / 70.0).floor().clamp(0.0, 255.0));
            let v = bytes.sum::<f64>() / (to - from + 1) as f64 / 255.0;
            // o ruído constante da sala vira o chão e sai da conta; a voz, que vai e vem, fica
            let f = &mut self.floor[b];
            *f = if v < *f { v } else { *f + (v - *f) * (1.0 - (-dt / 8.0).exp()) };
            self.raw.1[b] = (v - *f).max(0.0) / (1.0 - *f).max(0.05) * 2.2 * sensitivity;
        }
    }

    /// Uma voz de mentira, para mostrar o anel sem microfone.
    pub fn pretend(&mut self, level: f64) {
        let t = self.clock;
        self.raw = (level, [level, level * (0.72 + 0.28 * (t * 2.3).sin()), level * (0.6 + 0.4 * (t * 3.7 + 2.0).sin())]);
    }

    /// O volume e as três faixas deste instante, antes de suavizar.
    pub fn raw(&self) -> (f64, [f64; 3]) {
        self.raw
    }

    pub fn silence(&mut self) {
        self.raw = Default::default();
    }

    pub fn step(&mut self, dt: f64, processing: bool) {
        let v = &mut self.voice;
        v.processing = follow(v.processing, processing as u8 as f64, dt, (0.35, 0.5));
        let p = v.processing;
        let pace = CALM + (1.0 - CALM) * (self.heard * 2.5).max(p).min(1.0);
        self.clock += dt;
        self.t += dt * RATE * pace * (1.0 + 0.5 * p);
        self.level = follow(self.level, shape(self.raw.0, THRESHOLD), dt, (ATTACK, RELEASE));
        self.heard = follow(self.heard, self.level, dt, SOFT);
        let lift = IDLE * (0.5 + 0.5 * (TAU * self.clock / 6.0).sin()) * (1.0 - p);
        v.level = self.level + (1.0 - self.level) * lift;
        v.soft = follow(v.soft, v.level, dt, SOFT);
        for b in 0..3 {
            self.bands[b] = follow(self.bands[b], shape(self.raw.1[b], THRESHOLD * 0.6), dt, (ATTACK, RELEASE * 1.15));
            v.bands[b] = self.bands[b] + (1.0 - self.bands[b]) * lift * 0.6;
            v.soft_bands[b] = follow(v.soft_bands[b], v.bands[b], dt, SOFT);
        }
        v.drive += dt * RATE * (pace + DRIVE_GAIN * self.level + 1.3 * p);
        // comparar com a sílaba mais forte faz fechar entre uma e outra, e não ficar aberto a frase toda
        self.loud = follow(self.loud, self.raw.0, dt, (0.03, RECALL)).max(THRESHOLD * 2.0);
        let part = (self.raw.0 / self.loud).min(1.0).powf(1.3);
        self.beat = follow(self.beat, shape(self.raw.0, THRESHOLD) * part, dt, BEAT);
        self.past.push_front((self.clock, self.beat));
        while self.past.len() > 2 && self.past[self.past.len() - 2].0 < self.clock - LAG * RINGS as f64 {
            self.past.pop_back();
        }
        for (k, open) in v.open.iter_mut().enumerate() {
            let at = self.clock - LAG * k as f64;
            *open = self.past.iter().find(|p| p.0 <= at).map_or(0.0, |p| p.1);
        }
        let home = (v.spin / TAU - 1e-6).ceil() * TAU;
        let settle = ((home - v.spin) * 0.6).min(0.3);
        v.spin += dt * (2.1 * RATE * p + settle * (1.0 - p));
    }
}

/// FFT no lugar, de tamanho potência de 2.
fn fft(z: &mut [(f64, f64)]) {
    let n = z.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            z.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        for i in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (-TAU * k as f64 / len as f64).sin_cos();
                let (a, b) = (z[i + k], z[i + k + len / 2]);
                let b = (b.0 * c - b.1 * s, b.0 * s + b.1 * c);
                z[i + k] = (a.0 + b.0, a.1 + b.1);
                z[i + k + len / 2] = (a.0 - b.0, a.1 - b.1);
            }
        }
        len *= 2;
    }
}

/// Um instante pronto para pintar, num quadrado de lado `size`.
pub struct Frame {
    pub points: Vec<[f32; 2]>, // RINGS × SEGS
    pub alpha: [f32; RINGS],
    pub width: f32,
    pub radius: f32,
    pub angle: f32,
    pub intensity: f32,
    pub halo: f32,
    pub spec: [f32; 4], // x, y, raio, força
    pub fringe: f32,
}

fn hash(a: f64, b: f64) -> f64 {
    let h = (a * 12.9898 + b * 78.233).sin() * 43758.5453;
    h - h.floor()
}

/// A pele que todos os anéis seguem, para dobrarem juntos: ondas largas e uma ondulação fina, sem mudar o tamanho médio.
fn skin(lobe: f64, fine: f64, t: f64) -> impl Fn(f64, f64, f64) -> f64 {
    let k = 1.0 / 1.75;
    let sinc = |a: f64| if a < 1e-6 { 1.0 } else { a.sin() / a };
    let (p1, p2, p3, p4) = (0.9 * t, -0.7 * t + 1.3, 2.1 * t, -1.6 * t);
    let len = |x: f64, y: f64, z: f64| (x * x + y * y + z * z).sqrt();
    let mean = lobe * (0.55 * p1.sin() * sinc(len(2.1, 1.3, 0.0) * k) + 0.45 * p2.sin() * sinc(len(1.9, 1.7, 0.0) * k))
        + fine * 0.5 * ((p3 - p4).cos() * sinc(len(4.3 - 2.9, -3.7, -3.1) * k) - (p3 + p4).cos() * sinc(len(4.3 + 2.9, 3.7, -3.1) * k));
    move |x, y, z| {
        let (x, y, z) = (x * k, y * k, z * k);
        lobe * (0.55 * (2.1 * x + 1.3 * y + p1).sin() + 0.45 * (1.7 * z - 1.9 * y + p2).sin()) + fine * (4.3 * x - 3.1 * z + p3).sin() * (3.7 * y + 2.9 * x + p4).sin() - mean
    }
}

pub fn frame(size: f64, t: f64, v: &Voice, style: Style) -> Frame {
    let half = size / 2.0;
    let (lv, drive, p) = (v.level, v.drive, v.processing);
    let voice = 0.5 * lv + 0.5 * v.soft;
    let radius = half * 0.56 * (1.0 + 0.17 * v.soft) * (1.0 - 0.06 * p);
    let pulses = style == Style::Pulse;
    // pulsando, a pele quase não dobra: quem fala é a abertura
    let bend = if pulses { 0.3 } else { 1.45 };
    let field = skin(0.02 + (0.14 * v.soft_bands[0] + 0.06 * lv) * bend, 0.01 + (0.07 * v.soft_bands[1] + 0.03 * v.bands[2]) * bend, drive);
    // quieto, o anel descansa menor, e a abertura o leva um pouco além do tamanho do outro jeito
    let radius = if pulses { half * 0.5 * (1.0 + 0.32 * v.open.iter().sum::<f64>() / RINGS as f64) * (1.0 - 0.06 * p) } else { radius };

    // direção no plano, dobra e raio de cada ponto
    let mut built: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(RINGS * SEGS);
    let mut alpha = [0f32; RINGS];
    for (ring, a) in alpha.iter_mut().enumerate() {
        let k = ring as f64;
        let turn = if ring % 2 == 1 { 1.0 } else { -1.0 };
        let spin = 0.16 * (0.5 + hash(k, 2.1)) * turn;
        let lean = (0.91 * (0.2 + 0.8 * hash(k, 3.1)) + 0.03 * (t * 0.27 + k * 1.3).sin() + 0.08 * (drive * 0.35 + k * 1.7).sin()).max(0.02);
        let dir = hash(k, 7.7) * TAU + t * 0.05 * turn + drive * spin;
        let (nx, ny, nz) = (lean.sin() * dir.cos(), lean.sin() * dir.sin(), lean.cos());
        let ul = nx.hypot(nz);
        let (ux, uz) = (nz / ul, -nx / ul);
        let (vx, vy, vz) = (ny * uz, nz * ux - nx * uz, -ny * ux);
        let rk = if pulses {
            // juntos no silêncio; com a voz, os de fora abrem mais e depois
            half * 0.5 * (1.0 + 0.012 * k + v.open[ring] * (0.16 + 0.075 * k)) * (1.0 - 0.06 * p)
        } else {
            radius * (1.0 + 0.02 * (k - (RINGS as f64 - 1.0) / 2.0))
        };
        let mut sum = 0.0;
        for i in 0..SEGS {
            let (s, c) = (i as f64 / SEGS as f64 * TAU).sin_cos();
            let (x, y, z) = (ux * c + vx * s, vy * s, uz * c + vz * s);
            built.push((x, y, field(x, y, z), rk));
            sum += 0.62 + 0.38 * ((z / lean.sin() + 1.0) / 2.0).clamp(0.0, 1.0);
        }
        *a = (sum / SEGS as f64) as f32;
    }
    // tira a média e o deslocamento: sobra só a dobra, e o anel não cresce nem passeia
    let n = built.len() as f64;
    let mean = built.iter().map(|b| b.2).sum::<f64>() / n;
    let dir = |x: f64, y: f64| {
        let l = x.hypot(y);
        if l == 0.0 { (x, y) } else { (x / l, y / l) }
    };
    let (mut c1, mut s1) = (0.0, 0.0);
    for &(x, y, f, _) in &built {
        let (c, s) = dir(x, y);
        c1 += 2.0 * (f - mean) * c / n;
        s1 += 2.0 * (f - mean) * s / n;
    }
    let points = built
        .iter()
        .map(|&(x, y, f, rk)| {
            let (c, s) = dir(x, y);
            let r = rk * (1.0 + f - mean - c1 * c - s1 * s);
            [(half + x * r) as f32, (half - y * r) as f32]
        })
        .collect();
    let at = 2.3 + 0.25 * (t * 0.21).sin() + 2.0 * v.spin;
    Frame {
        points,
        alpha,
        width: (1.85 * (size / 200.0).sqrt()).max(0.6) as f32,
        radius: radius as f32,
        angle: (-PI / 2.0 - 0.35 + 0.5 * (t * 0.07).sin() + 0.4 * (drive * 0.2).sin() + v.spin) as f32,
        intensity: ((0.62 + 0.55 * voice + 0.5 * p) * 0.78) as f32,
        halo: (0.5 * (1.0 + 0.6 * p)) as f32,
        spec: [half + at.cos() * radius, half + at.sin() * radius, radius * (0.5 + 0.25 * p), (0.5 + 0.35 * voice + 0.4 * p) * 1.4].map(|x| x as f32),
        fringe: (0.016 + 0.012 * voice) as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pulsos de 180 Hz com pausas regulares, sem depender de uma gravação pessoal.
    #[test]
    fn abre_e_fecha_com_a_fala() {
        let x: Vec<f32> = (0..48_000 * 7).map(|i| {
            let t = i as f32 / 48_000.;
            let envelope = (t * 2. * std::f32::consts::TAU).sin().max(0.);
            0.4 * envelope * (t * 180. * std::f32::consts::TAU).sin()
        }).collect();
        check_pulses(&x);
    }

    #[test]
    #[ignore = "optional local speech recording"]
    fn real_speech() {
        let wav = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/speech48k.wav")).unwrap();
        let x: Vec<f32> = wav[44..].chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0).take(48_000 * 7).collect();
        check_pulses(&x);
    }

    fn check_pulses(x: &[f32]) {
        let (mut f, mut open) = (Follower::default(), Vec::new());
        for end in (WINDOW..x.len()).step_by(800) {
            f.read(&x[end - WINDOW..end], 48_000.0, 1.0 / 60.0);
            f.step(1.0 / 60.0, false);
            open.push(f.voice.open[RINGS - 1]);
        }
        // conta uma abertura cada vez que passa de 0,5 depois de ter caído abaixo de 0,3
        let (mut shut, mut times) = (true, 0);
        for o in &open {
            if shut && *o > 0.5 {
                (shut, times) = (false, times + 1);
            } else if *o < 0.3 {
                shut = true;
            }
        }
        let top = open.iter().fold(0f64, |a, b| a.max(*b));
        println!("{times} aberturas, até {top:.2}: {}", open.iter().step_by(4).map(|o| format!("{:.0}", o * 9.0)).collect::<String>());
        assert!((6..=28).contains(&times), "{times}");
        assert!((0.7..=1.0).contains(&top), "{top}");
    }

    /// Com uma sílaba, os anéis abrem um depois do outro, de dentro para fora, sem sair do quadro; no silêncio fecham.
    #[test]
    fn pulsa_de_dentro_para_fora() {
        let mut f = Follower::default();
        let far = |f: &mut Follower, level: f64, steps: usize| -> Vec<[f64; RINGS]> {
            let one = |f: &mut Follower| {
                f.pretend(level);
                f.step(1.0 / 60.0, false);
                let fr = frame(100.0, f.t, &f.voice, Style::Pulse);
                std::array::from_fn(|k| fr.points[k * SEGS..][..SEGS].iter().map(|p| (p[0] as f64 - 50.0).hypot(p[1] as f64 - 50.0)).sum::<f64>() / SEGS as f64)
            };
            (0..steps).map(|_| one(f)).collect()
        };
        let rest = far(&mut f, 0.0, 60).pop().unwrap();
        let said = far(&mut f, 0.7, 40);
        let after = far(&mut f, 0.0, 90).pop().unwrap();
        let half = |k: usize| said.iter().position(|r| r[k] - rest[k] > (said[39][k] - rest[k]) / 2.0).unwrap();
        assert!(half(0) < half(3) && half(3) < half(5), "{} {} {}", half(0), half(3), half(5));
        assert!(said[39][5] - rest[5] > 1.5 * (said[39][0] - rest[0]));
        assert!(said[39][5] < 42.0 && said[39][5] > 1.2 * rest[5], "{} {}", rest[5], said[39][5]);
        assert!((after[5] - rest[5]).abs() < 1.0);
    }

    /// Os números vêm do código original rodando com o mesmo som.
    #[test]
    fn igual_ao_original() {
        let wave = |i: usize| {
            let t = i as f64 / 48000.0;
            (0.12 * (TAU * 180.0 * t).sin() * (0.6 + 0.4 * (TAU * 3.0 * t).sin()) + 0.05 * (TAU * 900.0 * t).sin() + 0.02 * (TAU * 3100.0 * t).sin()) as f32
        };
        let near = |a: f64, b: f64, by: f64| assert!((a - b).abs() < by, "{a} e {b}");
        let mut f = Follower::default();
        for n in 0..40 {
            let w: Vec<f32> = (0..WINDOW).map(|i| wave(n * 800 + i)).collect();
            f.listen(&w, 48000.0, 1.0 / 60.0, 1.0);
            f.step(1.0 / 60.0, false);
        }
        let v = &f.voice;
        for (a, b) in [(v.level, 0.6626), (v.soft, 0.5772), (v.drive, 2.0911), (f.t, 0.8886)] {
            near(a, b, 2e-4);
        }
        for (a, b) in v.bands.iter().chain(&v.soft_bands).zip([0.6473, 0.0852, 0.0493, 0.5768, 0.0702, 0.0367]) {
            near(*a, b, 2e-3);
        }
        let fr = frame(100.0, f.t, v, Style::Sway);
        let points = [[70.4724, 33.8983, 35.3566, 74.344], [72.9234, 33.4638, 36.2973, 75.2766], [73.3269, 32.4443, 36.4821, 76.1373], [73.6815, 31.6206, 36.3361, 76.9388], [74.139, 32.6268, 35.6856, 76.7139], [74.6894, 32.2533, 35.3012, 77.244]];
        for (k, want) in points.iter().enumerate() {
            let (a, b) = (fr.points[k * SEGS + 10], fr.points[k * SEGS + 65]);
            for (x, y) in [a[0], a[1], b[0], b[1]].into_iter().zip(want) {
                near(x as f64, *y, 0.02);
            }
        }
        for (a, b) in [(fr.radius, 30.7473), (fr.angle, -1.7273), (fr.intensity, 0.7495), (fr.spec[0], 28.4727), (fr.spec[1], 71.9539), (fr.spec[2], 15.3737), (fr.spec[3], 1.0037), (fr.fringe, 0.0234), (fr.width, 1.3081), (fr.alpha[0], 0.81)] {
            near(a as f64, b, 1e-3);
        }
        for _ in 0..30 {
            f.silence();
            f.step(1.0 / 60.0, true);
        }
        for (a, b) in [(f.voice.processing, 0.7603), (f.voice.spin, 0.8801), (f.voice.level, 0.1527), (f.voice.drive, 3.8394)] {
            near(a, b, 2e-4);
        }
    }
}
