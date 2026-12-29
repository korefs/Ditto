//! Uma fonte de som (microfone ou som do PC) virando texto, e como frases viram parágrafos.
use crate::resample::Resampler;
use std::time::Instant;
use tinyasr::{Event, Models, Options, Session, Word};

/// Uma frase pronta. `at` e `end` em segundos desde o início da gravação.
#[derive(Clone, PartialEq, Debug)]
pub struct Sentence {
    pub at: f64,
    pub end: f64,
    pub mic: bool,
    pub text: String,
    pub closed: bool,
}

/// Um parágrafo com o tempo em que começa. `mic` só é marcado quando a gravação também ouviu o PC.
#[derive(Clone, PartialEq, Debug)]
pub struct Para {
    pub at: f64,
    pub mic: bool,
    pub text: String,
}

/// Silêncio que sempre separa, e o que separa depois de um ponto final.
const BREAK: f64 = 4.0;
const PAUSE: f64 = 2.0;
/// A partir deste tamanho o próximo ponto final fecha o parágrafo.
const LONG: usize = 280;

pub fn add_words(out: &mut Vec<Sentence>, words: &[Word], from: f64, mic: bool) {
    for w in words {
        let (at, end) = (from + w.start as f64, from + w.end as f64);
        let closed = w.text.trim_end_matches(['"', '”', '»', ')']).ends_with(['.', '?', '!', '…']);
        match out.last_mut() {
            Some(s) if !s.closed && at - s.end < BREAK => {
                if !w.join {
                    s.text.push(' ');
                }
                s.text.push_str(&w.text);
                s.end = end;
                s.closed = closed;
            }
            _ => out.push(Sentence { at, end, mic, text: w.text.clone(), closed }),
        }
    }
}

/// Junta frases em parágrafos, na ordem em que foram ditas, trocando de parágrafo quando troca quem fala.
pub fn paragraphs(mut s: Vec<Sentence>, both: bool) -> Vec<Para> {
    s.sort_by(|a, b| a.at.total_cmp(&b.at));
    let mut out: Vec<Para> = Vec::new();
    let mut last: Option<Sentence> = None;
    for s in s {
        let mic = both && s.mic;
        let joins = match (&last, out.last()) {
            (Some(l), Some(p)) => {
                let gap = s.at - l.end;
                p.mic == mic && gap < BREAK && !(l.closed && (p.text.len() >= LONG || gap >= PAUSE))
            }
            _ => false,
        };
        match out.last_mut() {
            Some(p) if joins => {
                p.text.push(' ');
                p.text.push_str(&s.text);
            }
            _ => out.push(Para { at: s.at, mic, text: s.text.clone() }),
        }
        last = Some(s);
    }
    out
}

/// As palavras que ainda podem mudar: `open` foi relida com contexto, `tail` é o que acabou de chegar.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Open {
    pub mic: bool,
    pub open: String,
    pub tail: String,
}

enum Recognizer<'m> {
    Tiny(Session<'m>),
    Kirinki(Box<crate::kirinki::Stream<'m>>),
}

pub struct Live<'m> {
    session: Recognizer<'m>,
    resampler: Resampler,
    from: f64,
    mic: bool,
    pub done: Vec<Sentence>,
    pub open: Open,
}

impl<'m> Live<'m> {
    /// `from`: quando esta fonte começou, em segundos da gravação.
    pub fn new(models: &'m Models, lang: &str, rate: u32, from: f64, mic: bool) -> Result<Self, String> {
        Self::recognizer(models, lang, rate, from, mic, None)
    }

    pub(crate) fn recognizer(models: &'m Models, lang: &str, rate: u32, from: f64, mic: bool, client: Option<crate::kirinki::Client>) -> Result<Self, String> {
        let t = Instant::now();
        let opt = Options { clock: Some(Box::new(move || t.elapsed().as_secs_f64())), ..Options::default() };
        let open = Open { mic, ..Open::default() };
        let session = match client {
            Some(c) => Recognizer::Kirinki(Box::new(crate::kirinki::Stream::new(c, models, lang, from, mic, true)?)),
            None => Recognizer::Tiny(Session::new(models, lang, opt)?),
        };
        Ok(Live { session, resampler: Resampler::new(rate), from, mic, done: Vec::new(), open })
    }

    /// Recebe o som como veio do aparelho e devolve o mesmo em 16 kHz.
    pub fn push(&mut self, pcm: &[f32]) -> Vec<f32> {
        let x = self.resampler.push(pcm);
        self.push_16k(&x);
        x
    }

    pub fn push_16k(&mut self, x: &[f32]) {
        match &mut self.session {
            Recognizer::Tiny(s) => {
                let ev = s.push(x);
                self.apply(ev);
            }
            Recognizer::Kirinki(s) => s.push(x, &mut self.done, &mut self.open),
        }
    }

    pub fn finish(mut self) -> Vec<Sentence> {
        match self.session {
            Recognizer::Tiny(ref mut s) => {
                let ev = s.finish();
                self.apply(ev);
            }
            Recognizer::Kirinki(s) => s.finish(&mut self.done),
        }
        self.done
    }

    fn apply(&mut self, events: Vec<Event>) {
        for e in events {
            match e {
                Event::Commit(w) => {
                    add_words(&mut self.done, &w, self.from, self.mic);
                    self.open.open.clear();
                    self.open.tail.clear();
                }
                Event::Replace(w) => {
                    self.done.clear();
                    add_words(&mut self.done, &w, self.from, self.mic);
                }
                Event::Partial { open, tail } => {
                    self.open.open = join(&open);
                    self.open.tail = join(&tail);
                }
                Event::Eou { .. } => {}
            }
        }
    }
}

fn join(words: &[Word]) -> String {
    let mut s = String::new();
    for w in words {
        if !s.is_empty() && !w.join {
            s.push(' ');
        }
        s.push_str(&w.text);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(text: &str, start: f32) -> Word {
        Word { text: text.into(), start, end: start + 0.4, join: false }
    }

    #[test]
    fn sentences_become_paragraphs() {
        let mut s = Vec::new();
        add_words(&mut s, &[w("Oi,", 0.0), w("tudo", 0.5), w("bem?", 1.0), w("Sim.", 2.0)], 0.0, true);
        assert_eq!(s.len(), 2);
        assert_eq!(paragraphs(s.clone(), false), [Para { at: 0.0, mic: false, text: "Oi, tudo bem? Sim.".into() }]);
        // depois de uma pausa longa, outro parágrafo
        add_words(&mut s, &[w("Agora", 6.0), w("outra.", 6.5)], 0.0, true);
        assert_eq!(paragraphs(s, false).len(), 2);
    }

    #[test]
    fn two_sides_stay_apart_in_order() {
        let (mut a, mut b) = (Vec::new(), Vec::new());
        add_words(&mut a, &[w("Alô?", 0.0), w("Beleza.", 4.0)], 0.0, true);
        add_words(&mut b, &[w("Opa,", 0.0), w("fala.", 0.5)], 2.0, false);
        a.extend(b);
        let p = paragraphs(a, true);
        assert_eq!(p.iter().map(|p| (p.mic, p.text.as_str())).collect::<Vec<_>>(), [(true, "Alô?"), (false, "Opa, fala."), (true, "Beleza.")]);
    }
}
