//! As gravações: cada uma é um arquivo Markdown na pasta Ditados, que qualquer programa pode ler ou editar.
use crate::live::Para;
use crate::win;
use std::path::{Path, PathBuf};

/// Data e hora locais.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct When(pub [u16; 6]);

const MONTHS: [&str; 12] = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];

impl When {
    /// O nome de arquivo: `2026-12-28 03h22m10`.
    pub fn stem(self) -> String {
        let [y, mo, d, h, m, s] = self.0;
        format!("{y:04}-{mo:02}-{d:02} {h:02}h{m:02}m{s:02}")
    }
    fn iso(self) -> String {
        let [y, mo, d, h, m, s] = self.0;
        format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02}:{s:02}")
    }
    /// Lê as duas formas acima.
    pub fn parse(s: &str) -> Option<When> {
        let mut n = s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(|p| p.parse().ok());
        let mut w = [0; 6];
        for x in &mut w {
            *x = n.next()??;
        }
        ((1..=12).contains(&w[1]) && (1..=31).contains(&w[2]) && w[3] < 24 && w[4] < 60 && w[5] < 60).then_some(When(w))
    }
    /// Dias desde uma data fixa, para saber o que foi ontem.
    fn day(self) -> i64 {
        let [y, m, d, ..] = self.0.map(|x| x as i64);
        let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
        y * 365 + y / 4 - y / 100 + y / 400 + (m * 306 + 5) / 10 + d
    }
    pub fn short(self, now: When) -> String {
        let [y, mo, d, ..] = self.0;
        match now.day() - self.day() {
            0 => "Hoje".into(),
            1 => "Ontem".into(),
            _ if y == now.0[0] => format!("{d} {}", MONTHS[mo as usize - 1]),
            _ => format!("{d} {} {y}", MONTHS[mo as usize - 1]),
        }
    }
    pub fn long(self) -> String {
        let [y, mo, d, h, m, _] = self.0;
        format!("{d} {} {y}, {h:02}:{m:02}", MONTHS[mo as usize - 1])
    }
}

/// `0:26`, `1:18:04`.
pub fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

fn parse_clock(s: &str) -> Option<f64> {
    s.split(':').try_fold(0.0, |a, x| Some(a * 60.0 + x.parse::<u32>().ok()? as f64))
}

#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub id: String, // o nome do arquivo, sem .md
    pub title: String,
    pub when: When,
    pub secs: f64,
    pub audio: Option<PathBuf>, // dentro da pasta, ou o arquivo original de quem foi aberto
    pub lang: String,
    pub paras: Vec<Para>,
}

const MIC: &str = "Mic: ";

impl Item {
    pub fn text(&self, times: bool) -> String {
        let line = |p: &Para| {
            let mic = if p.mic { MIC } else { "" };
            if times { format!("[{}] {mic}{}", clock(p.at), p.text) } else { format!("{mic}{}", p.text) }
        };
        self.paras.iter().map(line).collect::<Vec<_>>().join("\n\n")
    }

    fn markdown(&self, dir: &Path) -> String {
        let audio = self.audio.as_ref().map(|a| a.strip_prefix(dir).unwrap_or(a).display().to_string()).unwrap_or_default();
        format!(
            "---\nquando: {}\nduração: {}\nlíngua: {}\náudio: {audio}\n---\n\n# {}\n\n{}\n",
            self.when.iso(),
            clock(self.secs),
            self.lang,
            self.title,
            self.text(true)
        )
    }

    fn parse(id: &str, dir: &Path, s: &str) -> Option<Item> {
        let mut item = Item { id: id.into(), title: id.into(), when: When::parse(id).unwrap_or(When([2000, 1, 1, 0, 0, 0])), secs: 0.0, audio: None, lang: String::new(), paras: Vec::new() };
        let s = s.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        let (head, body) = s.strip_prefix("---\n")?.split_once("\n---\n")?;
        for l in head.lines() {
            let Some((k, v)) = l.split_once(':') else { continue };
            let v = v.trim();
            match k.trim() {
                "quando" => item.when = When::parse(v).unwrap_or(item.when),
                "duração" => item.secs = parse_clock(v).unwrap_or(0.0),
                "língua" => item.lang = v.into(),
                "áudio" if !v.is_empty() => item.audio = Some(dir.join(v)),
                _ => {}
            }
        }
        let mut titled = false;
        for l in body.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if !titled && let Some(t) = l.strip_prefix("# ") {
                item.title = t.trim().into();
                titled = true;
            } else if let Some((t, text)) = l.strip_prefix('[').and_then(|l| l.split_once(']'))
                && let Some(at) = parse_clock(t)
            {
                let text = text.trim();
                let own = text.strip_prefix(MIC);
                item.paras.push(Para { at, mic: own.is_some(), text: own.unwrap_or(text).into() });
            } else if let Some(p) = item.paras.last_mut() {
                // uma linha que alguém quebrou ao editar
                p.text = format!("{} {l}", p.text);
            } else {
                item.paras.push(Para { at: 0.0, mic: false, text: l.into() });
            }
        }
        Some(item)
    }
}

/// O começo do que foi dito vira o nome, até a pessoa escolher outro.
pub fn title_of(text: &str) -> String {
    let mut t = String::new();
    for w in text.split_whitespace() {
        if t.chars().count() + w.chars().count() > 38 {
            break;
        }
        if !t.is_empty() {
            t.push(' ');
        }
        t.push_str(w);
        if t.chars().count() > 12 && w.ends_with(['.', '?', '!']) {
            break;
        }
    }
    let t = t.trim_end_matches(['.', ',', ':', ';', ' ']).to_string();
    if t.is_empty() { "Gravação".into() } else { t }
}

#[derive(Clone)]
pub struct Library {
    pub dir: PathBuf,
}

impl Library {
    fn md(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.md"))
    }

    /// As mais novas primeiro.
    pub fn load(&self) -> Vec<Item> {
        let Ok(files) = std::fs::read_dir(&self.dir) else { return Vec::new() };
        let mut all: Vec<Item> = files
            .flatten()
            .filter_map(|f| {
                let p = f.path();
                let id = p.file_name()?.to_str()?.strip_suffix(".md")?.to_string();
                Item::parse(&id, &self.dir, &std::fs::read_to_string(&p).ok()?)
            })
            .collect();
        all.sort_by(|a, b| (b.when, &b.id).cmp(&(a.when, &a.id)));
        all
    }

    /// Gravações que ficaram sem texto porque o programa ou o PC caiu no meio.
    pub fn orphans(&self) -> Vec<PathBuf> {
        let Ok(files) = std::fs::read_dir(&self.dir) else { return Vec::new() };
        let ours = |p: &PathBuf| p.file_name().and_then(|n| n.to_str()?.strip_suffix(".wav")).is_some_and(|s| When::parse(s).is_some() && !self.md(s).exists());
        files.flatten().map(|f| f.path()).filter(ours).collect()
    }

    /// Um nome livre para algo feito agora.
    pub fn new_id(&self, when: When) -> String {
        let s = when.stem();
        let free = |id: &String| !self.md(id).exists() && !self.dir.join(format!("{id}.wav")).exists();
        std::iter::once(s.clone()).chain((2..).map(|n| format!("{s} {n}"))).find(free).unwrap_or(s)
    }

    /// Escreve ao lado e troca de uma vez, para nunca deixar um arquivo pela metade.
    pub fn save(&self, item: &Item) -> Result<(), String> {
        let (to, tmp) = (self.md(&item.id), self.dir.join(format!("{}.tmp", item.id)));
        std::fs::create_dir_all(&self.dir)
            .and_then(|_| std::fs::write(&tmp, item.markdown(&self.dir)))
            .and_then(|_| std::fs::rename(&tmp, &to))
            .map_err(|e| format!("Não consegui salvar em {}: {e}", self.dir.display()))
    }

    /// Lê de novo antes de mudar, porque o arquivo pode ter sido editado por fora.
    pub fn read(&self, id: &str) -> Option<Item> {
        Item::parse(id, &self.dir, &std::fs::read_to_string(self.md(id)).ok()?)
    }

    pub fn rename(&self, id: &str, title: &str) -> Result<(), String> {
        let mut item = self.read(id).ok_or("O arquivo não está mais lá")?;
        item.title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        self.save(&item)
    }

    /// Manda para a Lixeira o texto e o som gravado aqui, nunca o arquivo original de quem foi só aberto.
    pub fn delete(&self, item: &Item) -> Result<(), String> {
        let mut all = vec![self.md(&item.id)];
        all.extend(item.audio.clone().filter(|a| a.starts_with(&self.dir) && a.is_file()));
        win::trash(&all).then_some(()).ok_or("O Windows não deixou apagar".into())
    }

    pub fn path(&self, id: &str) -> PathBuf {
        self.md(id)
    }
}

/// Um trecho achado: o parágrafo, a frase em volta e onde nela está o que se procurou (em bytes).
#[derive(Clone, PartialEq, Debug)]
pub struct Found {
    pub para: usize,
    pub around: String,
    pub hit: std::ops::Range<usize>,
}

/// Sem maiúsculas nem acentos, uma letra por letra, para os lugares continuarem os mesmos.
fn fold(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    }
}

/// Onde `what` aparece em `text`, em bytes.
pub fn hits(text: &str, what: &str) -> Vec<std::ops::Range<usize>> {
    let what: Vec<char> = what.trim().chars().map(fold).collect();
    if what.is_empty() {
        return Vec::new();
    }
    let t: Vec<(usize, char)> = text.char_indices().map(|(i, c)| (i, fold(c))).collect();
    let end = |i: usize| t.get(i).map_or(text.len(), |x| x.0);
    let (mut out, mut i) = (Vec::new(), 0);
    while i + what.len() <= t.len() {
        if t[i..i + what.len()].iter().zip(&what).all(|(a, b)| a.1 == *b) {
            out.push(end(i)..end(i + what.len()));
            i += what.len();
        } else {
            i += 1;
        }
    }
    out
}

/// O primeiro lugar em que a gravação fala disso. O título também conta: aí não há trecho.
pub fn search(item: &Item, what: &str) -> Option<Option<Found>> {
    for (para, p) in item.paras.iter().enumerate() {
        if let Some(h) = hits(&p.text, what).first() {
            let from = p.text[..h.start].char_indices().rev().nth(13).map_or(0, |x| x.0);
            let from = if from == 0 { 0 } else { p.text[from..h.start].find(' ').map_or(from, |s| from + s + 1) };
            let to = p.text[h.end..].char_indices().nth(40).map_or(p.text.len(), |x| h.end + x.0);
            return Some(Some(Found { para, around: p.text[from..to].into(), hit: h.start - from..h.end - from }));
        }
    }
    (!hits(&item.title, what).is_empty()).then_some(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item() -> Item {
        let p = |at, mic, t: &str| Para { at, mic, text: t.into() };
        Item {
            id: "2026-12-28 03h22m10".into(),
            title: "Reunião: projeto novo".into(),
            when: When([2026, 12, 28, 3, 22, 10]),
            secs: 4684.0,
            audio: Some(PathBuf::from(r"C:\d\2026-12-28 03h22m10.wav")),
            lang: "pt".into(),
            paras: vec![p(0.0, true, "Alô, [teste] às 10:30."), p(3700.0, false, "Tudo ótimo com a AÇÃO.")],
        }
    }

    #[test]
    fn markdown_goes_and_comes_back() {
        let (dir, i) = (Path::new(r"C:\d"), item());
        let md = i.markdown(dir);
        assert!(md.contains("áudio: 2026-12-28 03h22m10.wav\n") && md.contains("[1:01:40] Tudo"));
        assert_eq!(Item::parse(&i.id, dir, &md).unwrap(), i);
        // salvo pelo Bloco de Notas, com uma linha quebrada à mão
        let edited = format!("\u{feff}{}", md.replace("com a", "com\na").replace('\n', "\r\n"));
        assert_eq!(Item::parse(&i.id, dir, &edited).unwrap(), i);
        assert!(Item::parse("nota", dir, "# uma nota qualquer da pessoa").is_none());
    }

    #[test]
    fn search_ignores_case_and_accents() {
        let i = item();
        let f = search(&i, "acao").unwrap().unwrap();
        assert_eq!((f.para, &f.around[f.hit.clone()]), (1, "AÇÃO"));
        assert_eq!(search(&i, "PROJETO"), Some(None));
        assert_eq!(search(&i, "nada disso"), None);
        assert_eq!(hits("ana Aná", "ana"), [0..3, 4..8]);
    }

    #[test]
    fn days_and_titles() {
        let now = When([2027, 1, 1, 9, 0, 0]);
        assert_eq!(When([2027, 1, 1, 0, 0, 0]).short(now), "Hoje");
        assert_eq!(When([2026, 12, 31, 23, 59, 0]).short(now), "Ontem");
        assert_eq!(When([2026, 12, 9, 0, 0, 0]).short(now), "9 dez 2026");
        assert_eq!(When([2028, 3, 1, 0, 0, 0]).day() - When([2028, 2, 28, 0, 0, 0]).day(), 2);
        assert_eq!(When::parse(&now.stem()), Some(now));
        assert_eq!(title_of("Bom dia, pessoal! Hoje eu quero testar"), "Bom dia, pessoal!");
        assert_eq!(title_of("  "), "Gravação");
    }
}
