//! Escreve no programa ativo enquanto a pessoa fala, e volta atrás quando o reconhecimento muda de ideia.
use crate::{hold, win};
use std::time::{Duration, Instant};

/// Uma palavra que ficou este tempo sem mudar é escrita mesmo sem confirmação.
const SETTLED: Duration = Duration::from_millis(350);

pub struct Typist {
    pub target: isize,
    pub late: bool, // só escreve no fim, no lugar em que a pessoa estiver
    base: String, // o que faltava escrever da gravação anterior vem antes
    goal: String,
    sent: String, // o que já está lá e ainda pode ser corrigido
    skip: usize,  // palavras que ficaram para trás quando a pessoa clicou ou digitou: não se mexe mais nelas
    lead: bool,
    touch: u32,
    last: String,
    since: Instant,
}

impl Typist {
    pub fn new(target: isize) -> Typist {
        Typist { target, late: false, base: String::new(), goal: String::new(), sent: String::new(), skip: 0, lead: false, touch: hold::touches(), last: String::new(), since: Instant::now() }
    }

    /// Outra gravação no mesmo lugar.
    pub fn again(mut self) -> Typist {
        self.base = self.goal.clone();
        self.last.clear();
        self
    }

    /// `fixed` não muda mais; `all` é tudo que se ouviu até agora.
    pub fn hear(&mut self, fixed: &str, all: &str, now: Instant) {
        let sure = if self.last != all {
            let n = self.last.split(' ').zip(all.split(' ')).take_while(|(a, b)| a == b).count();
            let agreed = words(all, n);
            self.last = all.into();
            self.since = now;
            if agreed.len() > fixed.len() { agreed } else { fixed }
        } else if now - self.since > SETTLED {
            all
        } else {
            return;
        };
        let goal = format!("{}{sure}", self.base);
        // mais curto e igual não é correção, é só falta de confirmação
        if !self.goal.starts_with(&goal) || !format!("{}{all}", self.base).starts_with(&self.goal) {
            self.goal = goal;
        }
    }

    /// Acabou de falar: é aqui que o texto entra. Falso se aqui não dá para escrever.
    pub fn aim(&mut self) -> bool {
        if self.late && self.sent.is_empty() {
            self.target = win::front();
        }
        win::can_type(self.target)
    }

    pub fn finish(&mut self, text: &str) {
        self.goal = format!("{}{text} ", self.base);
    }

    /// A gravação foi descartada: o que ela escreveu sai.
    pub fn abandon(&mut self) {
        self.goal = self.base.clone();
    }

    fn current(&self) -> String {
        let rest = &self.goal[words(&self.goal, self.skip).len()..];
        let rest = if self.skip > 0 { rest.trim_start() } else { rest };
        if self.lead && !rest.is_empty() { format!(" {rest}") } else { rest.into() }
    }

    fn touched(&mut self, touch: u32) {
        if self.touch != touch && !self.sent.is_empty() {
            self.skip += self.sent.split_whitespace().count();
            self.lead = !self.sent.ends_with(' ');
            self.sent.clear();
        }
        self.touch = touch;
    }

    /// Um passo: quantas letras apagar, ou o que escrever.
    fn next(&self) -> Option<(usize, String)> {
        let goal = self.current();
        let same: usize = self.sent.chars().zip(goal.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum();
        match self.sent[same..].chars().count() {
            0 if same == goal.len() => None,
            0 => Some((0, goal[same..].chars().take(12).collect())),
            n => Some((n.min(12), String::new())),
        }
    }

    fn did(&mut self, back: usize, add: &str) {
        for _ in 0..back {
            self.sent.pop();
        }
        self.sent.push_str(add);
    }

    /// Escreve o que falta. Falso: não deu agora, por uma tecla apertada ou porque a pessoa está em outra janela.
    pub fn step(&mut self) -> Result<bool, &'static str> {
        loop {
            self.touched(hold::touches());
            let Some((back, add)) = self.next() else { return Ok(true) };
            if win::keys_held() || win::front() != self.target {
                return Ok(false);
            }
            win::type_keys(back, &add)?;
            self.did(back, &add);
        }
    }
}

/// As primeiras `n` palavras de `s`.
fn words(s: &str, n: usize) -> &str {
    if n == 0 {
        return "";
    }
    s.match_indices(' ').nth(n - 1).map_or(s, |(i, _)| &s[..i])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(t: &mut Typist, screen: &mut String) -> usize {
        let mut erased = 0;
        while let Some((back, add)) = t.next() {
            erased += back;
            for _ in 0..back {
                screen.pop();
            }
            screen.push_str(&add);
            t.did(back, &add);
        }
        erased
    }

    #[test]
    fn escreve_o_que_se_confirma_e_corrige_o_resto() {
        let (mut t, mut s, t0) = (Typist::new(1), String::new(), Instant::now());
        t.hear("", "bom dia", t0);
        run(&mut t, &mut s);
        assert_eq!(s, "");
        t.hear("", "bom dia pessoas", t0);
        run(&mut t, &mut s);
        assert_eq!(s, "bom dia");
        t.hear("", "bom dia pessoas", t0 + Duration::from_secs(1));
        run(&mut t, &mut s);
        assert_eq!(s, "bom dia pessoas");
        t.hear("Bom dia, pessoal!", "Bom dia, pessoal! Hoje", t0);
        run(&mut t, &mut s);
        assert_eq!(s, "Bom dia, pessoal!");
        t.finish("Bom dia, pessoal! Hoje é terça.");
        assert_eq!(run(&mut t, &mut s), 0);
        assert_eq!(s, "Bom dia, pessoal! Hoje é terça. ");
    }

    #[test]
    fn depois_de_um_clique_nao_apaga_nada() {
        let (mut t, mut s) = (Typist::new(1), String::new());
        t.finish("um dois");
        run(&mut t, &mut s);
        t.touched(t.touch + 1);
        s.push_str("[clique]");
        t.finish("Um dois, três quatro.");
        assert_eq!(run(&mut t, &mut s), 0);
        assert_eq!(s, "um dois [clique]três quatro. ");
    }

    #[test]
    fn descartar_tira_so_o_da_gravacao() {
        let (mut t, mut s) = (Typist::new(1), String::new());
        t.finish("primeira.");
        run(&mut t, &mut s);
        t = t.again();
        t.finish("segunda");
        run(&mut t, &mut s);
        assert_eq!(s, "primeira. segunda ");
        t.abandon();
        run(&mut t, &mut s);
        assert_eq!(s, "primeira. ");
    }
}
