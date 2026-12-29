//! Converte o áudio do microfone (48 kHz, 44,1 kHz...) para os 16 kHz do modelo, em fluxo contínuo.
//! Sinc janelado: corta o que passa de 8 kHz, que senão viraria ruído na fala.

const OUT: f64 = 16_000.0;
const ZEROS: f64 = 16.0;
const FINE: f64 = 256.0;

pub struct Resampler {
    step: f64, // amostras de entrada por amostra de saída
    half: usize,
    table: Vec<f32>, // metade do filtro (é simétrico), FINE pontos por amostra
    buf: Vec<f32>,
    pos: f64, // próxima saída, em amostras de `buf`
}

impl Resampler {
    pub fn new(rate: u32) -> Self {
        let step = rate as f64 / OUT;
        let cut = 0.95 * (1.0 / step).min(1.0);
        let half = (ZEROS * step.max(1.0)).ceil() as usize;
        let table = (0..=half * FINE as usize + 1)
            .map(|i| {
                let x = i as f64 / FINE;
                let a = std::f64::consts::PI * x * cut;
                let sinc = if x == 0.0 { 1.0 } else { a.sin() / a };
                let w = (x / half as f64).min(1.0) * std::f64::consts::PI;
                (cut * sinc * (0.42 + 0.5 * w.cos() + 0.08 * (2.0 * w).cos())) as f32
            })
            .collect();
        Resampler { step, half, table, buf: vec![0.0; half], pos: half as f64 }
    }

    pub fn push(&mut self, x: &[f32]) -> Vec<f32> {
        if self.step == 1.0 {
            return x.to_vec();
        }
        self.buf.extend_from_slice(x);
        let mut out = Vec::with_capacity((x.len() as f64 / self.step) as usize + 1);
        while self.pos as usize + self.half < self.buf.len() {
            let first = (self.pos - self.half as f64).ceil() as usize;
            let last = (self.pos + self.half as f64).floor() as usize;
            let y = (first..=last)
                .map(|i| {
                    let d = (i as f64 - self.pos).abs() * FINE;
                    let k = d as usize;
                    let f = (d - k as f64) as f32;
                    self.buf[i] * (self.table[k] * (1.0 - f) + self.table[k + 1] * f)
                })
                .sum();
            out.push(y);
            self.pos += self.step;
        }
        let drop = (self.pos as usize).saturating_sub(self.half).min(self.buf.len());
        self.buf.drain(..drop);
        self.pos -= drop as f64;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f64) -> Vec<f32> {
        (0..rate).map(|i| (i as f64 * hz * std::f64::consts::TAU / rate as f64).sin() as f32).collect()
    }
    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn keeps_speech_and_removes_aliases() {
        for rate in [16_000, 22_050, 44_100, 48_000, 96_000] {
            let y = Resampler::new(rate).push(&tone(rate, 1000.0));
            assert!((y.len() as i32 - 16_000).abs() < 40, "{rate}: {}", y.len());
            assert!((rms(&y[100..15_000]) - 0.7071).abs() < 0.01, "{rate}: {}", rms(&y));
            if rate > 24_000 {
                let y = Resampler::new(rate).push(&tone(rate, 11_000.0));
                assert!(rms(&y[100..15_000]) < 0.005, "{rate}: alias {}", rms(&y));
            }
        }
    }

    #[test]
    fn pieces_give_the_same_as_the_whole() {
        let x = tone(44_100, 440.0);
        let whole = Resampler::new(44_100).push(&x);
        let mut r = Resampler::new(44_100);
        let parts: Vec<f32> = x.chunks(441).flat_map(|c| r.push(c)).collect();
        assert_eq!(whole.len(), parts.len());
        assert!(whole.iter().zip(&parts).all(|(a, b)| (a - b).abs() < 1e-4));
    }
}
