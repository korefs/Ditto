//! O Kirinki trabalha por janelas. Silero marca as pausas sem rodar outro reconhecedor.
use super::Client;
use crate::live::{Open, Sentence, add_words};
use crate::wav::RATE;
use std::collections::VecDeque;
use std::sync::{
    Arc, OnceLock,
    mpsc::{Receiver, TryRecvError},
};
use std::time::{Duration, Instant};
use tinyasr::{DEFAULT_BEAM, Models, Transcription, Vad, VadState};

const SECOND: usize = RATE as usize;
const FRAME: usize = 512;
const PAD: usize = SECOND;
const WINDOW: usize = 14 * SECOND - FRAME;
const TIMEOUT: Duration = Duration::from_secs(8);

struct Part {
    pcm: Arc<Vec<f32>>,
    result: Receiver<Option<String>>,
    audio_start: f64,
    at: f64,
    end: f64,
}

pub(crate) struct Stream<'a> {
    client: Client,
    backup: &'a Models,
    lang: String,
    vad: &'static Vad,
    state: VadState,
    audio: Vec<f32>,
    base: usize,
    scanned: usize,
    speech: Option<(usize, usize)>,
    next_preview: usize,
    preview: Option<Part>,
    queue: VecDeque<Part>,
    from: f64,
    mic: bool,
    live: bool,
}

impl<'a> Stream<'a> {
    pub(crate) fn new(client: Client, backup: &'a Models, lang: &str, from: f64, mic: bool, live: bool) -> Result<Self, String> {
        static VAD: OnceLock<Result<Vad, &'static str>> = OnceLock::new();
        let vad = VAD.get_or_init(|| Vad::from_onnx(crate::engine::VAD)).as_ref().map_err(|e| e.to_string())?;
        Ok(Self {
            client,
            backup,
            lang: lang.into(),
            vad,
            state: VadState::new(),
            audio: Vec::new(),
            base: 0,
            scanned: 0,
            speech: None,
            next_preview: 0,
            preview: None,
            queue: VecDeque::new(),
            from,
            mic,
            live,
        })
    }

    fn submit(&self, start: usize, end: usize) -> Part {
        let pcm = Arc::new(self.audio[start.saturating_sub(PAD)..self.scanned].to_vec());
        let result = self.client.request(&pcm, &self.lang);
        let time = |i| self.from + (self.base + i) as f64 / SECOND as f64;
        Part { pcm, result, audio_start: time(start.saturating_sub(PAD)), at: time(start), end: time(end) }
    }

    fn commit(&mut self) {
        if let Some((start, end)) = self.speech.take() {
            self.preview = None;
            self.queue.push_back(self.submit(start, end));
        }
        self.discard(self.scanned);
    }

    fn discard(&mut self, n: usize) {
        self.audio.drain(..n);
        self.scanned -= n;
        self.base += n;
    }

    // Só abre o TinyASR para um trecho se o Kirinki falhar, vier vazio ou demorar demais.
    fn collect(&mut self, done: &mut Vec<Sentence>, open: &mut Open, wait: bool) {
        let until = Instant::now() + TIMEOUT;
        while let Some(part) = self.queue.front() {
            let answer = if wait {
                part.result.recv_timeout(until.saturating_duration_since(Instant::now())).ok().flatten()
            } else {
                match part.result.try_recv() {
                    Err(TryRecvError::Empty) => break,
                    r => r.ok().flatten(),
                }
            };
            if let Some(text) = answer {
                let mut sentences = crate::fix::spread(&text, part.at, part.end);
                for s in &mut sentences {
                    s.mic = self.mic;
                }
                done.extend(sentences);
            } else if let Ok(mut asr) = Transcription::new(self.backup, &self.lang, DEFAULT_BEAM) {
                asr.push(&part.pcm);
                asr.finish();
                for words in asr {
                    add_words(done, &words, part.audio_start, self.mic);
                }
            }
            self.queue.pop_front();
            open.open.clear();
        }
    }

    pub(crate) fn push(&mut self, x: &[f32], done: &mut Vec<Sentence>, open: &mut Open) {
        self.audio.extend_from_slice(x);
        while self.scanned + FRAME <= self.audio.len() {
            let frame = &self.audio[self.scanned..self.scanned + FRAME];
            let voiced = self.vad.chunk(&mut self.state, frame) >= 0.45;
            self.scanned += FRAME;
            if voiced {
                let first = self.scanned - FRAME;
                let (start, end) = self.speech.get_or_insert((first, first));
                if *start == *end {
                    self.next_preview = first + SECOND * 3 / 4;
                }
                *end = self.scanned;
            }
            if let Some((start, end)) = self.speech {
                let quiet = self.scanned - end;
                let len = self.scanned - start;
                // Pausas curtas, por exemplo entre nomes, ainda dão contexto ao decoder.
                // Perto do limite de 15 s preferimos uma pausa menor a cortar uma palavra.
                if quiet >= SECOND * 5 / 4 || (len >= 12 * SECOND && quiet >= SECOND / 4) || len >= WINDOW {
                    self.commit();
                    self.collect(done, open, !self.live || self.queue.len() > 2);
                }
            } else if self.scanned >= PAD + SECOND {
                self.discard(self.scanned - PAD);
            }
        }
        self.collect(done, open, false);
        if !self.live || !self.queue.is_empty() {
            return;
        }
        if let Some(part) = &self.preview {
            match part.result.try_recv() {
                Err(TryRecvError::Empty) => return,
                Ok(Some(text)) => open.open = text,
                _ => {}
            }
            self.preview = None;
        }
        if let Some((start, end)) = self.speech
            && end >= self.next_preview
        {
            self.preview = Some(self.submit(start, end));
            self.next_preview = end + SECOND.max((end - start) / 3);
        }
    }

    pub(crate) fn finish(mut self, done: &mut Vec<Sentence>) {
        self.scanned = self.audio.len();
        self.commit();
        self.collect(done, &mut Open::default(), true);
    }
}
