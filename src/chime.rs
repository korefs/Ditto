//! Os sons de quando o ditado começa e para. As gravações são as do Hex (MIT, Christopher Langton; veja `LICENSES.md`).
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

pub struct Set {
    pub key: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    start: &'static [u8],
    stop: &'static [u8],
}

macro_rules! set {
    ($key:literal, $name:literal, $about:literal) => {
        Set { key: $key, name: $name, about: $about, start: include_bytes!(concat!("../assets/sounds/", $key, "-start.wav")), stop: include_bytes!(concat!("../assets/sounds/", $key, "-stop.wav")) }
    };
}

/// Na ordem da lista do Hex.
pub static SETS: [Set; 7] = [
    set!("classic", "Teclas clássicas", "Dois cliques no início, um sopro no fim"),
    set!("signature", "Kalimba", "Um motivo de kalimba que sobe e volta para casa"),
    set!("click", "Clique", "Cliques de teclas mecânicas"),
    set!("soft", "Tom suave", "Bipes quentes e arredondados"),
    set!("wood", "Madeira", "Marimba suave e blocos de madeira ocos"),
    set!("analog", "Sintetizador quente", "Um sintetizador analógico suave"),
    set!("thock", "Thock", "Uma tecla de teclado grave e macia"),
];
pub const DEFAULT: usize = 3;
pub const VOLUME: f32 = 0.5;

const HZ: f64 = 48_000.0;
/// Segundos entre o som do começo e o do fim, quando se ouve um conjunto na lista.
const PAUSE: f64 = 0.45;

enum Ask {
    Play(Vec<f32>), // mono, a 48 kHz
    Hush,
}

/// Começou a ouvir.
pub fn start(set: usize, volume: f32) {
    play("comeca", set, volume, decode(SETS[set].start));
}

/// Parou de ouvir.
pub fn stop(set: usize, volume: f32) {
    play("para", set, volume, decode(SETS[set].stop));
}

/// O começo e o fim, um depois do outro. Devolve quanto dura.
pub fn sample(set: usize, volume: f32) -> Duration {
    let mut x = decode(SETS[set].start);
    x.extend(std::iter::repeat_n(0.0, (PAUSE * HZ) as usize));
    x.extend(decode(SETS[set].stop));
    let long = Duration::from_secs_f64(x.len() as f64 / HZ);
    play("amostra", set, volume, x);
    long
}

pub fn hush() {
    ask(Ask::Hush);
}

fn play(what: &str, set: usize, volume: f32, mut x: Vec<f32>) {
    if volume <= 0.0 {
        return;
    }
    if cfg!(feature = "teste") {
        // um teste anota o que tocaria, sem fazer barulho no PC de ninguém
        if let Some(p) = std::env::var_os("DITADO_SONS") {
            use std::io::Write;
            let ms = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() % 1_000_000;
            writeln!(std::fs::OpenOptions::new().append(true).create(true).open(p).unwrap(), "{ms} {what} {} {volume}", SETS[set].key).unwrap();
        }
        x.fill(0.0);
    }
    x.iter_mut().for_each(|x| *x *= volume);
    ask(Ask::Play(x));
}

fn ask(a: Ask) {
    static TX: OnceLock<Mutex<Sender<Ask>>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = channel();
        std::thread::spawn(move || worker(&rx));
        Mutex::new(tx)
    });
    let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(a);
}

/// Toca um por vez: um pedido novo corta o anterior. A saída só fica aberta enquanto toca.
fn worker(rx: &Receiver<Ask>) {
    let mut next = None;
    loop {
        let Some(a) = next.take().or_else(|| rx.recv().ok()) else { return };
        let Ask::Play(x) = a else { continue };
        let long = Duration::from_secs_f64(x.len() as f64 / HZ) + Duration::from_millis(250); // o que a saída ainda guarda
        // sem saída de som o ditado segue igual, só que mudo
        let Ok(stream) = open(x) else { continue };
        match rx.recv_timeout(long) {
            Ok(a) => next = Some(a),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        drop(stream);
    }
}

fn open(x: Vec<f32>) -> Result<cpal::Stream, String> {
    let e = |e: cpal::Error| e.to_string();
    let dev = cpal::default_host().default_output_device().ok_or("sem saída")?;
    let cfg = dev.default_output_config().map_err(e)?;
    if cfg.sample_format() != cpal::SampleFormat::F32 {
        return Err("formato".into());
    }
    let (ch, step, mut n) = (cfg.channels() as usize, HZ / cfg.sample_rate() as f64, 0u64);
    let stream = dev
        .build_output_stream(
            cfg.into(),
            move |out: &mut [f32], _: &_| {
                for frame in out.chunks_exact_mut(ch) {
                    let y = at(&x, n as f64 * step);
                    n += 1;
                    // nas saídas com mais de dois canais, só a frente
                    for (i, o) in frame.iter_mut().enumerate() {
                        *o = if i < 2 { y } else { 0.0 };
                    }
                }
            },
            |_| {},
            None,
        )
        .map_err(e)?;
    stream.play().map_err(e)?;
    Ok(stream)
}

/// O som entre duas amostras.
fn at(x: &[f32], t: f64) -> f32 {
    let i = t as usize;
    let get = |i: usize| x.get(i).copied().unwrap_or(0.0);
    get(i) + (get(i + 1) - get(i)) * (t - i as f64) as f32
}

/// WAV de 16 bits para mono a 48 kHz.
fn decode(wav: &[u8]) -> Vec<f32> {
    let int = |i: usize| u32::from_le_bytes(wav[i..i + 4].try_into().unwrap());
    let (mut i, mut ch, mut rate) = (12, 1, 48_000);
    while i + 8 <= wav.len() {
        let (id, from) = (&wav[i..i + 4], i + 8);
        let to = (from + int(i + 4) as usize).min(wav.len());
        if id == b"fmt " {
            (ch, rate) = (wav[from + 2] as usize, int(from + 4));
        }
        if id == b"data" {
            let mono: Vec<f32> = wav[from..to].chunks_exact(2 * ch).map(|f| f.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0).sum::<f32>() / ch as f32).collect();
            let step = rate as f64 / HZ;
            return (0..(mono.len() as f64 / step) as usize).map(|i| at(&mono, i as f64 * step)).collect();
        }
        i = to + (to & 1);
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todos_os_sons_abrem() {
        for s in &SETS {
            for w in [s.start, s.stop] {
                let x = decode(w);
                let top = x.iter().fold(0f32, |a, x| a.max(x.abs()));
                assert!((0.02..3.0).contains(&(x.len() as f64 / HZ)), "{} dura {}", s.key, x.len());
                assert!((0.02..=1.0).contains(&top), "{} chega a {top}", s.key);
            }
        }
        assert_eq!(SETS[DEFAULT].name, "Tom suave");
    }
}
