//! Segurar o Alt da esquerda para falar. Alt+Tab, Alt+F4 e um toque rápido no Alt continuam como sempre;
//! o AltGr (o da direita) fica de fora, porque digita símbolos.
use crate::engine::{Cmd, Engine};
use crate::win::{self, SENDING};
#[cfg(windows)]
use crate::win::HiddenAlt;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::{Relaxed, SeqCst}};
use std::time::{Duration, Instant};

/// Espera antes de abrir o microfone: num Alt+Tab o Tab quase sempre chega antes.
const WAIT: Duration = Duration::from_millis(120);
/// Só a partir daqui é ditado. Solto antes, foi um toque no Alt.
pub const SURE: Duration = Duration::from_millis(300);
/// Outra tecla até aqui diz que era um atalho. Depois, a pessoa já está falando e a fala não se perde.
const SHORTCUT: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Hold {
    since: Option<Instant>,
    spoiled: bool,
    on: bool,
    sure: bool,
    own: bool,
}

#[derive(PartialEq, Debug)]
enum Step {
    Start,
    Sure,
    Own, // passou da hora de ser atalho: o Alt é só nosso
    Stop,
    Slip,
}

impl Hold {
    fn step(&mut self, alt: bool, other: bool, now: Instant) -> Option<Step> {
        if !alt {
            let was = std::mem::take(self);
            return was.on.then_some(if was.sure { Step::Stop } else { Step::Slip });
        }
        let held = now - *self.since.get_or_insert(now);
        if other && (!self.on || held < SHORTCUT) {
            self.spoiled = true;
            return std::mem::take(&mut self.on).then_some(Step::Slip);
        }
        if self.spoiled {
            return None;
        }
        if !self.on && held >= WAIT {
            self.on = true;
            return Some(Step::Start);
        }
        if self.on && !self.sure && held >= SURE {
            self.sure = true;
            return Some(Step::Sure);
        }
        if self.sure && !self.own && held >= SHORTCUT {
            self.own = true;
            return Some(Step::Own);
        }
        None
    }
}

static TOUCHES: AtomicU32 = AtomicU32::new(0);
/// Só durante um ditado que digita: fora dele não se olha tecla nenhuma além do Alt.
pub static TYPING: AtomicBool = AtomicBool::new(false);

/// Muda quando a pessoa clica ou digita, porque aí o cursor pode ter saído do fim do texto ditado.
pub fn touches() -> u32 {
    TOUCHES.load(Relaxed)
}

/// Falso em pausa: o Alt e o atalho de teclado não fazem nada, só os botões da janela.
pub static LISTENS: AtomicBool = AtomicBool::new(false);

/// A native Wayland window cannot target other applications via X11.
pub fn available() -> bool {
    #[cfg(target_os = "linux")]
    return win::x11_window();
    #[cfg(not(target_os = "linux"))]
    true
}

pub fn watch(engine: Engine) {
    std::thread::spawn(move || {
        let mut hold = Hold::default();
        let mut armed = false;
        #[cfg(windows)]
        let mut hidden: Option<HiddenAlt> = None;
        #[cfg(windows)]
        win::hurry();
        loop {
            let listening = LISTENS.load(Relaxed);
            #[cfg(windows)]
            if !listening {
                hidden = None;
            } else if hidden.as_ref().is_some_and(HiddenAlt::leaked) {
                drop(hidden.take()); // primeiro sai o gancho antigo
                hidden = hide(); // sem outro, vale o que o Windows diz do Alt
            }
            #[cfg(windows)]
            let (alt, other) = match &mut hidden {
                Some(h) => (h.held(), false),
                None if listening => keys(),
                None => (false, false),
            };
            #[cfg(unix)]
            let (alt, other) = if listening { keys() } else { (false, false) };
            // A key already held when taking over belongs to the previous profile.
            armed = listening && (armed || !alt);
            match hold.step(armed && alt, other, Instant::now()) {
                Some(Step::Start) => engine.send(Cmd::Hold),
                #[cfg(windows)]
                Some(Step::Sure) => mask(),
                #[cfg(windows)]
                Some(Step::Own) => hidden = hide(),
                #[cfg(unix)]
                Some(Step::Sure | Step::Own) => {},
                Some(Step::Stop) => engine.send(Cmd::Release),
                Some(Step::Slip) => engine.send(Cmd::Slip),
                None => {}
            }
            #[cfg(windows)]
            if !alt {
                hidden = None;
            }
            if TYPING.load(Relaxed) && !SENDING.load(SeqCst) && win::any_key() && !SENDING.load(SeqCst) {
                TOUCHES.fetch_add(1, Relaxed);
            }
            #[cfg(unix)]
            std::thread::sleep(Duration::from_millis(10));
            #[cfg(windows)]
            match &hidden {
                Some(h) => h.wait(),
                None => std::thread::sleep(Duration::from_millis(10)),
            }
        }
    });
}

#[cfg(not(feature = "teste"))]
use crate::win::alt_keys as keys;
#[cfg(all(windows, not(feature = "teste")))]
use crate::win::mask_alt as mask;
#[cfg(not(feature = "teste"))]
#[cfg(windows)]
fn hide() -> Option<HiddenAlt> {
    HiddenAlt::new()
}

/// Nos testes o Alt é de mentira, a não ser no teste que digita de verdade.
#[cfg(feature = "teste")]
pub static FAKE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
#[cfg(feature = "teste")]
fn real() -> bool {
    std::env::var_os("DITADO_ALT").is_some()
}
#[cfg(feature = "teste")]
fn keys() -> (bool, bool) {
    let k = FAKE.load(std::sync::atomic::Ordering::Relaxed);
    if real() { crate::win::alt_keys() } else { (k & 1 != 0, k & 2 != 0) }
}
#[cfg(feature = "teste")]
#[cfg(windows)]
fn hide() -> Option<HiddenAlt> {
    if real() { HiddenAlt::new() } else { None }
}
#[cfg(feature = "teste")]
#[cfg(windows)]
fn mask() {
    if real() {
        crate::win::mask_alt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cada passo é (até quando em ms, Alt, outra tecla); devolve o que saiu e quando, de 10 em 10 ms.
    fn run(plan: &[(u64, bool, bool)]) -> Vec<(u64, Step)> {
        let (mut h, t0, mut out, mut t) = (Hold::default(), Instant::now(), Vec::new(), 0);
        for &(to, alt, other) in plan {
            while t < to {
                out.extend(h.step(alt, other, t0 + Duration::from_millis(t)).map(|s| (t, s)));
                t += 10;
            }
        }
        out
    }

    #[test]
    fn falar_e_soltar() {
        assert_eq!(run(&[(3000, true, false), (3100, false, false)]), [(120, Step::Start), (300, Step::Sure), (1000, Step::Own), (3000, Step::Stop)]);
    }
    #[test]
    fn alt_tab_nao_grava() {
        assert_eq!(run(&[(80, true, false), (140, true, true), (2000, true, false), (2100, false, false)]), []);
    }
    #[test]
    fn alt_tab_devagar_desiste() {
        assert_eq!(run(&[(500, true, false), (560, true, true), (3000, true, false), (3100, false, false)]), [(120, Step::Start), (300, Step::Sure), (500, Step::Slip)]);
    }
    #[test]
    fn toque_no_alt() {
        assert_eq!(run(&[(90, true, false), (400, false, false)]), []);
        assert_eq!(run(&[(200, true, false), (400, false, false)]), [(120, Step::Start), (200, Step::Slip)]);
    }
    #[test]
    fn ctrl_antes_do_alt() {
        assert_eq!(run(&[(50, true, true), (900, true, false), (1000, false, false)]), []);
    }
    #[test]
    fn tecla_no_meio_da_fala_nao_perde() {
        assert_eq!(run(&[(1500, true, false), (1600, true, true), (3000, true, false), (3100, false, false)]).last(), Some(&(3000, Step::Stop)));
    }
    #[test]
    fn duas_vezes_seguidas() {
        assert_eq!(run(&[(1000, true, false), (1100, false, false), (2000, true, false), (2100, false, false)]).len(), 6);
    }
}
