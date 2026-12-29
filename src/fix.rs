//! O segundo modelo: ouve de novo o que o TinyASR já escreveu e corrige. O TinyASR continua mostrando o texto ao vivo;
//! aqui só chega fala já dita, em pedaços, para no fim faltar pouco. Sem modelo, com erro ou com demora, vale o texto do TinyASR.
use crate::i18n as t;
use crate::engine::{Shared, lock};
use crate::live::Sentence;
use crate::models;
use crate::wav::RATE;
use crate::win;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use transcribe_cpp::{Backend, CancelToken, Error, Feature, Model, ModelOptions, RunOptions, Session, SessionOptions, TranscriptStyle};

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    Off,
    Opening,
    On,
    Failed(String),
}

enum Job {
    Open(Option<PathBuf>),
    Erase(PathBuf),
    Hear { pcm: Vec<f32>, lang: String, stop: CancelToken, out: Sender<Option<String>> },
}

static JOBS: OnceLock<Sender<Job>> = OnceLock::new();

/// O motor de correção é compilado para processadores de 2013 em diante.
pub fn able() -> bool {
    #[cfg(target_arch = "aarch64")]
    return true;
    #[cfg(target_arch = "x86_64")]
    return is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") && is_x86_feature_detected!("f16c") && is_x86_feature_detected!("bmi2");
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    false
}

fn send(j: Job) {
    if let Some(t) = JOBS.get() {
        let _ = t.send(j);
    }
}

/// Passa a corrigir com este modelo, ou com nenhum.
pub fn open(path: Option<PathBuf>) {
    send(Job::Open(path));
}

/// Apaga um modelo; se for o que está em uso, larga antes.
pub fn erase(path: PathBuf) {
    send(Job::Erase(path));
}

/// Existe enquanto um modelo é aberto. Se sobrou, o Ditto caiu com ele: na próxima vez não insiste.
fn mark() -> PathBuf {
    win::data_dir().join("correction-opening.txt")
}

pub fn start(view: Shared, wake: impl Fn() + Send + 'static) {
    let (tx, rx) = channel();
    if !able() || JOBS.set(tx).is_err() {
        return;
    }
    {
        let mut v = lock(&view);
        if mark().exists() {
            let _ = std::fs::remove_file(mark());
            v.settings.fixer = models::NONE.into();
            v.say(t::CORRECTION_CRASH.get());
        }
        open(models::chosen(&v.settings));
    }
    std::thread::spawn(move || worker(&rx, &view, &wake));
}

struct Loaded {
    path: PathBuf,
    session: Session,
    langs: Vec<String>,
    clean: bool,
}

fn worker(jobs: &Receiver<Job>, view: &Shared, wake: &dyn Fn()) {
    transcribe_cpp::disable_logging();
    let mut now: Option<Loaded> = None;
    let tell = |s: State| {
        lock(view).fixer = s;
        wake();
    };
    for job in jobs {
        match job {
            Job::Open(path) if path.is_some() && path.as_ref() == now.as_ref().map(|l| &l.path) => {}
            Job::Open(path) => {
                now = None;
                let Some(path) = path else {
                    tell(State::Off);
                    continue;
                };
                tell(State::Opening);
                let _ = std::fs::create_dir_all(win::data_dir()).and_then(|_| std::fs::write(mark(), ""));
                let r = Loaded::new(&path);
                let _ = std::fs::remove_file(mark());
                match r {
                    Ok(l) => {
                        now = Some(l);
                        tell(State::On);
                    }
                    Err(e) => tell(State::Failed(e)),
                }
            }
            Job::Erase(path) => {
                if now.as_ref().is_some_and(|l| l.path == path) {
                    now = None;
                    tell(State::Off);
                }
                if let Err(e) = std::fs::remove_file(&path) {
                    lock(view).say(t::fmt!("Não consegui apagar o modelo: {e}", "Could not delete the model: {e}", "No se pudo eliminar el modelo: {e}", "无法删除模型：{e}"));
                }
                wake();
            }
            Job::Hear { pcm, lang, stop, out } => {
                let _ = out.send(now.as_mut().filter(|_| !stop.is_cancelled()).and_then(|l| l.hear(&pcm, &lang, &stop)));
            }
        }
    }
}

impl Loaded {
    fn new(path: &Path) -> Result<Loaded, String> {
        let why = |e: Error| match e {
            Error::ModelLoad(_) | Error::UnsupportedRole(_) | Error::InvalidArgument(_) => t::BAD_MODEL.get().to_string(),
            Error::OutOfMemory(_) => t::NO_MEMORY.get().into(),
            e => t::fmt!("Não consegui abrir o modelo: {e}", "Could not open the model: {e}", "No se pudo abrir el modelo: {e}", "无法打开模型：{e}"),
        };
        let model = Model::load_with(path, &ModelOptions { backend: Backend::Cpu, ..Default::default() }).map_err(why)?;
        let threads = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 8)) as i32;
        let session = model.session_with(&SessionOptions { n_threads: threads, ..Default::default() }).map_err(why)?;
        let langs = model.capabilities().map(|c| c.languages).unwrap_or_default();
        let clean = model.supports(Feature::TranscriptStyle);
        let mut l = Loaded { path: path.into(), session, langs, clean };
        l.hear(&vec![0.0; RATE as usize], "pt", &CancelToken::new()); // a primeira vez é mais lenta
        Ok(l)
    }

    fn hear(&mut self, pcm: &[f32], lang: &str, stop: &CancelToken) -> Option<String> {
        self.session.set_cancel_token(stop);
        let mut o = RunOptions { language: self.langs.iter().any(|l| l == lang).then(|| lang.into()), ..Default::default() };
        if self.clean {
            o.transcript_style = TranscriptStyle::Clean;
        }
        let mut r = self.session.run(pcm, &o);
        if matches!(r, Err(Error::Unsupported(_))) && o.language.take().is_some() {
            r = self.session.run(pcm, &o); // há modelos que só descobrem a língua sozinhos
        }
        // cortado ou repetindo sem parar vem como erro: aí vale o TinyASR
        r.ok().map(|t| t.text.trim().to_string())
    }
}

const SEC: f64 = RATE as f64;
/// Tamanho de um pedaço, em segundos: os modelos ouvem até uns 30 de cada vez, e com muito pouco inventam.
const LEAST: f64 = 8.0;
const READY: f64 = 12.0;
const MOST: f64 = 26.0;
/// Silêncio que sempre corta.
const GAP: f64 = 3.0;
/// Som a mais antes e depois da fala.
const PAD: f64 = 0.4;

struct Part {
    from: f64,
    to: f64,
    glued: bool, // o corte foi no meio de uma frase: vale ou não vale junto com o anterior
    text: Receiver<Option<String>>,
}

/// O que a pessoa está dizendo, indo para a correção aos poucos.
pub struct Take {
    lang: String,
    stop: CancelToken,
    pcm: Vec<f32>,
    base: u64, // amostra da gravação em que `pcm` começa
    from: f64, // até aqui já foi, em segundos
    glued: bool,
    parts: Vec<Part>,
}

impl Drop for Take {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

impl Take {
    pub fn new(lang: &str) -> Take {
        Take { lang: lang.into(), stop: CancelToken::new(), pcm: Vec::new(), base: 0, from: 0.0, glued: false, parts: Vec::new() }
    }

    /// Som em 16 kHz, a partir da amostra `at` da gravação.
    pub fn hear(&mut self, at: u64, x: &[f32]) {
        let i = at.saturating_sub(self.base) as usize;
        if self.pcm.len() < i {
            self.pcm.resize(i, 0.0);
        }
        self.pcm.truncate(i);
        self.pcm.extend_from_slice(x);
    }

    /// Manda o que já dá. `said`: as frases que não mudam mais.
    pub fn cut(&mut self, said: &[Sentence]) {
        while let Some((to, glued)) = self.next(said) {
            self.ship(said, to);
            self.glued = glued;
        }
    }

    /// Onde cortar agora, e se é no meio de uma frase.
    fn next(&self, said: &[Sentence]) -> Option<(f64, bool)> {
        let from = said.partition_point(|s| s.end <= self.from);
        let said = &said[from..];
        let (first, last) = (said.first()?.at.max(self.from), said.last()?.end);
        let calm = |s: &Sentence, next: Option<&Sentence>| self.calm(s.end, next.map_or(s.end + 0.4, |n| n.at));
        for w in said.windows(2) {
            if w[1].at - w[0].end >= GAP && w[0].end - first <= MOST {
                return Some(((w[0].end + w[1].at) / 2.0, false));
            }
        }
        if last - first < READY {
            return None;
        }
        let fits = |s: &Sentence| s.closed && (LEAST..=MOST).contains(&(s.end - first));
        if let Some(i) = said.iter().rposition(fits) {
            return Some((calm(&said[i], said.get(i + 1)), false));
        }
        (last - first >= MOST).then(|| (self.calm(first + LEAST, first + MOST), true))
    }

    /// O instante mais quieto entre dois.
    fn calm(&self, a: f64, b: f64) -> f64 {
        const FRAME: usize = 1600;
        let i = |t: f64| ((t * SEC) as u64).saturating_sub(self.base) as usize;
        let (a, b) = (i(a), i(b).min(self.pcm.len()));
        let at = (a..b.saturating_sub(FRAME)).step_by(400).min_by(|x, y| {
            let e = |i: usize| self.pcm[i..i + FRAME].iter().map(|v| v * v).sum::<f32>();
            e(*x).total_cmp(&e(*y))
        });
        (self.base as usize + at.map_or((a + b) / 2, |i| i + FRAME / 2)) as f64 / SEC
    }

    fn ship(&mut self, said: &[Sentence], to: f64) {
        let mine: Vec<&Sentence> = said.iter().filter(|s| s.end > self.from && s.at < to).collect();
        let i = |t: f64| ((t * SEC) as u64).saturating_sub(self.base) as usize;
        if let (Some(a), Some(b)) = (mine.first(), mine.last()) {
            let (a, b) = ((a.at - PAD).max(self.from), (b.end + PAD).min(to));
            let b = i(b).min(self.pcm.len());
            let pcm = self.pcm[i(a).min(b)..b].to_vec();
            let (out, text) = channel();
            send(Job::Hear { pcm, lang: self.lang.clone(), stop: self.stop.clone(), out });
            self.parts.push(Part { from: self.from, to, glued: self.glued, text });
        }
        self.from = to;
        self.pcm.drain(..i(to).min(self.pcm.len()));
        self.base = (to * SEC) as u64;
    }

    /// Acabou. `said` é tudo que o TinyASR ouviu; volta corrigido onde deu. `busy`: a pessoa já quer falar de novo.
    pub fn finish(mut self, said: Vec<Sentence>, limit: Duration, mut busy: impl FnMut() -> bool) -> Vec<Sentence> {
        let until = Instant::now() + limit;
        self.cut(&said);
        self.ship(&said, f64::MAX);
        let mut wait = |p: &Part| loop {
            match p.text.recv_timeout(Duration::from_millis(15)) {
                Ok(t) => return t,
                Err(RecvTimeoutError::Disconnected) => return None,
                Err(RecvTimeoutError::Timeout) if busy() || Instant::now() >= until => return None,
                Err(RecvTimeoutError::Timeout) => {}
            }
        };
        let parts = std::mem::take(&mut self.parts);
        let mut out = Vec::new();
        for group in parts.chunk_by(|_, b| b.glued) {
            let texts: Option<Vec<String>> = group.iter().map(&mut wait).collect();
            let (from, to) = (group[0].from, group[group.len() - 1].to);
            let mid = |s: &Sentence| (s.at + s.end) / 2.0;
            let old: Vec<Sentence> = said.iter().filter(|s| mid(s) > from && mid(s) <= to).cloned().collect();
            let tiny = old.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ");
            match texts.and_then(|t| accept(&t.join(" "), &tiny)) {
                Some(new) if !old.is_empty() => out.extend(spread(&new, old[0].at, old[old.len() - 1].end)),
                _ => out.extend(old),
            }
        }
        out
    }
}

/// Frases do texto corrigido, com o tempo dividido pelo tamanho delas.
fn spread(text: &str, at: f64, end: f64) -> Vec<Sentence> {
    let all = text.chars().count().max(1) as f64;
    let mut out: Vec<Sentence> = Vec::new();
    let mut seen = 0;
    for w in text.split_whitespace() {
        let t = |n: usize| at + (end - at) * (n as f64 / all).min(1.0);
        let start = seen;
        seen += w.chars().count() + 1;
        let closed = w.trim_end_matches(['"', '”', '»', ')']).ends_with(['.', '?', '!', '…']);
        match out.last_mut() {
            Some(s) if !s.closed => {
                s.text.push(' ');
                s.text.push_str(w);
                (s.end, s.closed) = (t(seen), closed);
            }
            _ => out.push(Sentence { at: t(start), end: t(seen), mic: true, text: w.into(), closed }),
        }
    }
    out
}

fn plain(w: &str) -> String {
    w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// O texto novo, arrumado, se dá para confiar nele. `old` é o do TinyASR, que ouviu a mesma coisa.
fn accept(new: &str, old: &str) -> Option<String> {
    let new = steady(new);
    let words = |s: &str| s.split_whitespace().map(plain).filter(|w| !w.is_empty()).collect::<Vec<_>>();
    let (n, o) = (words(&new), words(&steady(old)));
    // com uma ou duas palavras ele não tem contexto, e inventa
    if o.len() < 3 || n.is_empty() || loops(&n) {
        return None;
    }
    let far = distance(&n.concat(), &o.concat());
    (far <= FAR && n.len() * 10 >= o.len() * 7).then_some(new) // muito mais curto: sumiu com um pedaço da fala
}

/// Daqui para cima os dois não ouviram a mesma coisa.
const FAR: f32 = 0.6;

/// Três palavras ou mais ditas três vezes seguidas: o modelo se perdeu.
fn loops(w: &[String]) -> bool {
    (3..=w.len() / 3).any(|n| (0..=w.len() - 3 * n).any(|i| w[i..i + n] == w[i + n..i + 2 * n] && w[i..i + n] == w[i + 2 * n..i + 3 * n]))
}

/// Quanto muda de um para o outro: 0 igual, 1 nada a ver.
fn distance(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut last = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let here = (last + usize::from(x != y)).min(row[j] + 1).min(row[j + 1] + 1);
            last = std::mem::replace(&mut row[j + 1], here);
        }
    }
    row[b.len()] as f32 / a.len().max(b.len()).max(1) as f32
}

/// Palavras que ninguém repete de propósito.
const SMALL: [&str; 62] = [
    "a", "o", "as", "os", "um", "uma", "de", "da", "do", "das", "dos", "em", "no", "na", "nos", "nas", "e", "é", "eu", "ele", "ela", "eles", "elas", "você", "que", "pra", "pro", "para", "por", "com", "se", "me", "te", "seu", "sua", "meu", "minha", "mas", "ou", "tá", "foi", "aí", "ao", "à", "the", "i", "to", "of", "and", "in", "is", "it", "el", "la", "los", "las", "y", "en", "il", "di", "lo", "un",
];

/// Tira a gagueira: "no no no efeito" vira "no efeito". O que se repete de propósito ("não, não", "muito muito") fica.
fn steady(s: &str) -> String {
    let w: Vec<&str> = s.split_whitespace().collect();
    let mut out: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < w.len() {
        let p = plain(w[i]);
        // com vírgula ou ponto no meio não é gagueira
        let mut n = 1;
        while i + n < w.len() && !p.is_empty() && plain(w[i + n]) == p && w[i + n - 1].ends_with(char::is_alphanumeric) {
            n += 1;
        }
        let keep = if SMALL.contains(&p.as_str()) { 1 } else { n.min(2) };
        // a primeira guarda a maiúscula; a última, a pontuação
        let end = w[i + n - 1].trim_start_matches(char::is_alphanumeric);
        if keep == 1 && n > 1 && end.is_empty() {
            out.push(w[i]);
        } else if keep == 1 {
            out.push(w[i + n - 1]);
        } else {
            out.extend([w[i], w[i + n - 1]]);
        }
        i += n;
        // e a de duas: "à minha à minha voz"
        while let ([.., a, b], [c, d, ..]) = (&out[..], &w[i..])
            && SMALL.contains(&plain(a).as_str())
            && plain(a) == plain(c)
            && plain(b) == plain(d)
            && [a, b, c].iter().all(|w| w.ends_with(char::is_alphanumeric))
        {
            out.pop();
            out.push(d);
            i += 2;
        }
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(at: f64, end: f64, text: &str) -> Sentence {
        Sentence { at, end, mic: true, text: text.into(), closed: text.ends_with(['.', '?', '!']) }
    }

    #[test]
    fn gagueira_sai_e_repeticao_de_proposito_fica() {
        for (a, b) in [
            ("tira isso no no no no efeito", "tira isso no efeito"),
            ("Ele ele falou o o o texto.", "Ele falou o texto."),
            ("Não, não, não faz isso.", "Não, não, não faz isso."),
            ("ficou muito muito bom", "ficou muito muito bom"),
            ("vai vai vai vai logo", "vai vai logo"),
            ("é isso que, que eu disse", "é isso que, que eu disse"),
            ("o que é é.", "o que é."),
            ("não responde à minha à minha voz", "não responde à minha voz"),
            ("é pra é pra tipo assim", "é pra tipo assim"),
            ("tá da hora, tá da hora.", "tá da hora, tá da hora."),
        ] {
            assert_eq!(steady(a), b);
        }
    }

    #[test]
    fn so_aceita_o_que_parece_com_o_que_foi_ouvido() {
        assert_eq!(accept("Tchau, galera.", "Cara, ó"), None);
        assert_eq!(accept("", "um dois três quatro"), None);
        assert_eq!(accept("Legendas pela comunidade.", "abre o arquivo de ontem"), None);
        assert_eq!(accept("Usa o liquid glass aqui.", "usa o licuid glés aqui").as_deref(), Some("Usa o liquid glass aqui."));
        let l = "o que eu quero dizer é que ".repeat(4);
        assert_eq!(accept(&l, &l), None);
        assert_eq!(accept("Bom dia, pessoal. Hoje eu quero testar.", "Bom dia, pessoal! Hoje eu quero testar o reconhecimento de voz no meu"), None);
        assert_eq!(accept("Primeira parte.", "Primeira parte e depois muito mais coisa que não pode sumir"), None);
    }

    #[test]
    fn corta_nas_pausas_e_no_fim_das_frases() {
        let mut t = Take::new("pt");
        t.hear(0, &vec![0.1; 80 * RATE as usize]);
        let said = [s(1.0, 5.0, "Uma."), s(5.5, 10.0, "Duas."), s(10.4, 12.0, "três"), s(16.5, 18.0, "Quatro."), s(18.2, 60.0, "sem ponto")];
        assert_eq!(t.next(&said[..1]), None);
        let (at, glued) = t.next(&said[..3]).unwrap_or_default();
        assert_eq!((at, glued), (0.0, false), "11 s ainda é pouco");
        t.cut(&said);
        let cuts: Vec<(f64, bool)> = t.parts.iter().map(|p| (p.to, p.glued)).collect();
        assert_eq!(cuts[0], (14.25, false));
        assert!(cuts.len() >= 3 && cuts[2].1, "{cuts:?}");
        assert!(t.parts.iter().all(|p| p.to - p.from <= MOST + 4.5), "{cuts:?}");
        assert!(60.0 - t.from < MOST, "{cuts:?}");
    }

    #[test]
    fn sem_corretor_volta_tudo_igual_e_na_ordem() {
        let mut t = Take::new("pt");
        t.hear(0, &vec![0.1; 70 * RATE as usize]);
        let said = vec![s(1.0, 5.0, "Uma."), s(5.5, 10.0, "Duas."), s(10.4, 14.0, "três"), s(18.5, 60.0, "sem ponto"), s(60.5, 62.0, "Fim.")];
        t.cut(&said[..3]);
        assert_eq!(t.finish(said.clone(), Duration::from_secs(1), || false), said);
    }

    #[test]
    fn o_tempo_acompanha_as_frases() {
        let v = spread("Oi. Tudo bem com você?", 10.0, 21.0);
        assert_eq!(v.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["Oi.", "Tudo bem com você?"]);
        assert!(v[0].at == 10.0 && v[1].at > 11.0 && v[1].end == 21.0, "{v:?}");
    }
}
