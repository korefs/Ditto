//! Toca uma gravação a partir de qualquer ponto. O ffmpeg decodifica e acelera sem mudar o tom da voz.
use crate::i18n as t;
use crate::media::Sound;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{TryRecvError, sync_channel};

pub const SPEEDS: [(f64, &str); 4] = [(1.0, "1×"), (1.25, "1,25×"), (1.5, "1,5×"), (2.0, "2×")];

struct Run {
    _stream: cpal::Stream,
    played: Arc<AtomicU64>, // quadros que já saíram
    done: Arc<AtomicBool>,
    from: f64,
    pace: f64, // segundos da gravação por quadro
}

#[derive(Default)]
pub struct Player {
    pub id: String,
    pub secs: f64,
    pub speed: usize,
    path: Option<PathBuf>,
    at: f64,
    run: Option<Run>,
}

impl Player {
    /// Passa para outra gravação, parado no começo.
    pub fn take(&mut self, id: &str, path: Option<&Path>, secs: f64) {
        if self.id != id {
            *self = Player { id: id.into(), secs, speed: self.speed, path: path.map(Into::into), at: 0.0, run: None };
        }
    }

    pub fn has_sound(&self) -> bool {
        self.path.is_some()
    }

    pub fn playing(&self) -> bool {
        self.run.is_some()
    }

    pub fn at(&self) -> f64 {
        self.run.as_ref().map_or(self.at, |r| (r.from + r.played.load(Relaxed) as f64 * r.pace).min(self.secs))
    }

    /// Chamado a cada quadro da janela: no fim, volta ao começo.
    pub fn tick(&mut self) {
        if self.run.as_ref().is_some_and(|r| r.done.load(Relaxed)) {
            self.run = None;
            self.at = 0.0;
        }
    }

    pub fn pause(&mut self) {
        self.at = self.at();
        self.run = None;
    }

    pub fn seek(&mut self, at: f64) -> Result<(), String> {
        let plays = self.playing();
        self.run = None;
        self.at = at.clamp(0.0, (self.secs - 0.2).max(0.0));
        if plays { self.play() } else { Ok(()) }
    }

    pub fn next_speed(&mut self) -> Result<(), String> {
        self.speed = (self.speed + 1) % SPEEDS.len();
        self.seek(self.at())
    }

    pub fn play(&mut self) -> Result<(), String> {
        let path = self.path.as_ref().ok_or(t::NO_AUDIO.get())?;
        let fail = |e: cpal::Error| t::fmt!("Não consegui tocar o som: {e}", "Could not play audio: {e}", "No se pudo reproducir el audio: {e}", "无法播放音频：{e}");
        let dev = cpal::default_host().default_output_device().ok_or(t::OUTPUT_MISSING.get())?;
        let cfg = dev.default_output_config().map_err(fail)?;
        if cfg.sample_format() != cpal::SampleFormat::F32 {
            return Err(t::fmt!("Saída de som não suportada: {}", "Unsupported audio output: {}", "Salida de audio no compatible: {}", "不支持的音频输出：{}", cfg.sample_format()));
        }
        let (rate, ch, speed) = (cfg.sample_rate(), cfg.channels() as usize, SPEEDS[self.speed].0);
        let mut sound = Sound::open(path, self.at, rate, 2, speed)?;
        let (tx, rx) = sync_channel::<Vec<f32>>(8);
        std::thread::spawn(move || {
            loop {
                let x = sound.read(rate as usize / 10 * 2);
                if x.is_empty() || tx.send(x).is_err() {
                    return;
                }
            }
        });
        let (played, done) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicBool::new(false)));
        let (p, d) = (played.clone(), done.clone());
        let (mut now, mut i) = (Vec::new(), 0);
        let stream = dev
            .build_output_stream(
                cfg.into(),
                move |out: &mut [f32], _: &_| {
                    out.fill(0.0);
                    let mut n = 0;
                    for frame in out.chunks_exact_mut(ch) {
                        if i + 1 >= now.len() {
                            i = 0;
                            now = match rx.try_recv() {
                                Ok(x) => x,
                                Err(TryRecvError::Empty) => Vec::new(), // ainda não chegou: silêncio
                                Err(TryRecvError::Disconnected) => {
                                    d.store(true, Relaxed);
                                    Vec::new()
                                }
                            };
                            if now.len() < 2 {
                                break;
                            }
                        }
                        if ch == 1 {
                            frame[0] = (now[i] + now[i + 1]) / 2.0;
                        } else {
                            frame[..2].copy_from_slice(&now[i..i + 2]);
                        }
                        i += 2;
                        n += 1;
                    }
                    p.fetch_add(n, Relaxed);
                },
                |_| {},
                None,
            )
            .map_err(fail)?;
        stream.play().map_err(fail)?;
        self.run = Some(Run { _stream: stream, played, done, from: self.at, pace: speed / rate as f64 });
        Ok(())
    }
}
