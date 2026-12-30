//! Segurar o Alt da esquerda ou tocar duas vezes para falar. Alt+Tab, Alt+F4 e um toque isolado continuam como sempre;
//! o AltGr (o da direita) fica de fora, porque digita símbolos.
use crate::engine::{Cmd, Engine};
use crate::win::{self, SENDING};
#[cfg(windows)]
use crate::win::HiddenAlt;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::{Relaxed, SeqCst}};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

/// Espera antes de abrir o microfone: num Alt+Tab o Tab quase sempre chega antes.
const WAIT: Duration = Duration::from_millis(120);
/// Só a partir daqui é ditado. Solto antes, foi um toque no Alt.
pub const SURE: Duration = Duration::from_millis(300);
/// Outra tecla até aqui diz que era um atalho. Depois, a pessoa já está falando e a fala não se perde.
const SHORTCUT: Duration = Duration::from_secs(1);
/// Da soltura do primeiro toque ao início do segundo.
const DOUBLE_GAP: Duration = Duration::from_millis(350);

#[derive(Default)]
struct Hold {
    press: Press,
    tap: Option<Instant>,
    // O motor solta a referência ao cancelar, falhar ou parar por outro caminho.
    hands_free: Option<Weak<()>>,
}

#[derive(Default)]
struct Press {
    since: Option<Instant>,
    second: bool,
    translate: bool,
    spoiled: bool,
    on: bool,
    sure: bool,
    own: bool,
}

#[derive(PartialEq, Debug)]
enum Step {
    Start,
    Translate,
    HandsFree(Arc<()>),
    Sure,
    Own, // passou da hora de ser atalho: o Alt é só nosso
    Stop,
    Slip,
}

impl Hold {
    fn chord(&mut self, alt: bool, other: bool, combo: bool, double: bool, now: Instant) -> Option<Step> {
        if self.hands_free.is_none() && alt && combo && !self.press.sure && !self.press.spoiled && !self.press.translate {
            self.press.translate = true;
            self.tap = None;
            self.press.second = false;
            if self.press.on { return Some(Step::Translate); }
        }
        if self.press.translate {
            if !alt || !combo {
                let result = if alt && other && !self.press.own {
                    std::mem::take(&mut self.press).on.then_some(Step::Slip)
                } else {
                    self.step(false, other, false, now)
                };
                self.press.spoiled = alt;
                return result;
            }
            return match self.step(true, false, false, now) {
                Some(Step::Start) => Some(Step::Translate),
                Some(Step::Own) => None,
                other => other,
            };
        }
        self.step(alt, other, double, now)
    }

    fn step(&mut self, alt: bool, other: bool, double: bool, now: Instant) -> Option<Step> {
        let p = &mut self.press;
        if !double || other || self.tap.is_some_and(|t| now - t > DOUBLE_GAP) {
            self.tap = None;
            p.second = false;
        }
        if let Some(session) = &self.hands_free {
            if session.strong_count() == 0 {
                self.hands_free = None;
                // Se o motor parou no meio do terceiro toque, não inicie outro ditado com ele.
                p.spoiled |= p.since.is_some();
            } else {
                return self.stop_gesture(alt, other, double, now);
            }
        }
        if !alt {
            let was = std::mem::take(p);
            if double && !other && !was.spoiled && was.since.is_some_and(|t| now - t < SURE) {
                if was.second {
                    let session = Arc::new(());
                    self.hands_free = Some(Arc::downgrade(&session));
                    return Some(Step::HandsFree(session));
                }
                self.tap = Some(now);
            }
            return was.on.then_some(if was.sure { Step::Stop } else { Step::Slip });
        }
        if p.since.is_none() {
            p.second = self.tap.take().is_some();
        }
        p.held(other, now)
    }

    fn stop_gesture(&mut self, alt: bool, other: bool, double: bool, now: Instant) -> Option<Step> {
        let p = &mut self.press;
        if alt && double {
            let down = p.since.is_none();
            p.since.get_or_insert(now);
            p.spoiled |= other;
            // No Windows, soltar o terceiro Alt não deve abrir o menu da janela.
            return (down && !other).then_some(Step::Sure);
        }
        let was = std::mem::take(p);
        if !double || (was.since.is_some() && !was.spoiled && !other) {
            self.hands_free = None;
            p.spoiled = alt;
            return Some(Step::Stop);
        }
        None
    }
}

impl Press {
    fn held(&mut self, other: bool, now: Instant) -> Option<Step> {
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
/// Só durante um ditado que digita se contam as intervenções no texto.
pub static TYPING: AtomicBool = AtomicBool::new(false);

/// Muda quando a pessoa clica ou digita, porque aí o cursor pode ter saído do fim do texto ditado.
pub fn touches() -> u32 {
    TOUCHES.load(Relaxed)
}

/// Falso em pausa: o Alt e o atalho de teclado não fazem nada, só os botões da janela.
pub static LISTENS: AtomicBool = AtomicBool::new(false);
pub static DOUBLE_TAP: AtomicBool = AtomicBool::new(true);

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
        #[cfg(target_os = "macos")]
        let mut keyboard = win::OptionKeys::default();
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
            #[cfg(target_os = "linux")]
            let (alt, other) = if listening { keys() } else { (false, false) };
            #[cfg(target_os = "macos")]
            let (alt, other, translate) = if listening || TYPING.load(Relaxed) {
                mac_keys(&mut keyboard)
            } else {
                keyboard = win::OptionKeys::default();
                (false, false, false)
            };
            // A key already held when taking over belongs to the previous profile.
            armed = listening && (armed || !alt);
            #[cfg(not(target_os = "macos"))]
            let other = other || (armed && !alt && hold.tap.is_some() && win::any_key());
            #[cfg(not(target_os = "macos"))]
            let translate = armed && alt && other && translation_chord();
            let combo = armed && alt && other && translate && (hold.press.translate || {
                let v = crate::engine::lock(&engine.view);
                let s = &v.settings;
                let pair = crate::translate::pair(&s.lang, &s.translate_to);
                let enabled = s.type_out && s.hear == [true, false];
                drop(v);
                enabled && pair.is_some_and(crate::translate::installed)
            });
            match hold.chord(armed && alt, other, combo, armed && DOUBLE_TAP.load(Relaxed), Instant::now()) {
                Some(Step::Translate) => engine.send(Cmd::Translate),
                Some(Step::Start) => engine.send(Cmd::Hold),
                Some(Step::HandsFree(session)) => engine.send(Cmd::HandsFree(session)),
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
            if TYPING.load(Relaxed) && !SENDING.load(SeqCst) {
                #[cfg(target_os = "macos")]
                let touched = other;
                #[cfg(not(target_os = "macos"))]
                let touched = win::any_key();
                if touched && !SENDING.load(SeqCst) {
                    TOUCHES.fetch_add(1, Relaxed);
                }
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

#[cfg(target_os = "macos")]
fn mac_keys(keyboard: &mut win::OptionKeys) -> (bool, bool, bool) {
    #[cfg(feature = "teste")]
    if !real() {
        let k = FAKE.load(Relaxed);
        return (k & 1 != 0, k & 6 != 0, k & 4 != 0);
    }
    keyboard.poll()
}

#[cfg(not(target_os = "macos"))]
fn translation_chord() -> bool {
    #[cfg(feature = "teste")]
    if !real() { return FAKE.load(Relaxed) & 4 != 0; }
    win::translation_chord()
}

#[cfg(all(not(target_os = "macos"), not(feature = "teste")))]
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
#[cfg(all(feature = "teste", not(target_os = "macos")))]
fn keys() -> (bool, bool) {
    let k = FAKE.load(std::sync::atomic::Ordering::Relaxed);
    if real() { crate::win::alt_keys() } else { (k & 1 != 0, k & 6 != 0) }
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
                out.extend(h.step(alt, other, true, t0 + Duration::from_millis(t)).map(|s| (t, s)));
                t += 10;
            }
        }
        out
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn option_can_start_again_after_typing_and_a_shortcut() {
        let mut keys = win::OptionKeys::default();
        let mut hold = Hold::default();
        let start = Instant::now();
        let mut tick = |ms, count, option| {
            let (alt, other, combo) = keys.update(count, 0, option, false);
            hold.chord(alt, other, combo, true, start + Duration::from_millis(ms))
        };
        assert_eq!(tick(0, 30, false), None);
        assert_eq!(tick(10, 30, true), None);
        assert_eq!(tick(140, 30, true), Some(Step::Start));
        assert_eq!(tick(330, 30, true), Some(Step::Sure));
        assert_eq!(tick(500, 30, false), Some(Step::Stop));
        // A short Option+Tab, even if Tab is released between two polls.
        assert_eq!(tick(600, 30, true), None);
        assert_eq!(tick(640, 31, true), None);
        assert_eq!(tick(770, 31, true), None);
        assert_eq!(tick(800, 31, false), None);
        assert_eq!(tick(900, 31, true), None);
        assert_eq!(tick(1030, 31, true), Some(Step::Start));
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
    fn toque_duplo_dita_ate_o_proximo_toque_isolado() {
        let steps = run(&[
            (80, true, false), (180, false, false), (250, true, false), (2000, false, false),
            (2040, true, false), (2100, true, true), (2500, false, false), // Alt+Tab
            (2600, true, false), (3000, false, false),
        ]);
        assert_eq!(steps, [(250, Step::HandsFree(Arc::new(()))), (2000, Step::Sure), (2500, Step::Sure), (2600, Step::Stop)]);
    }
    #[test]
    fn toque_duplo_aproveita_o_microfone_aberto_no_segundo_toque() {
        assert_eq!(
            run(&[(160, true, false), (510, false, false), (710, true, false), (800, false, false)]),
            [(120, Step::Start), (160, Step::Slip), (630, Step::Start), (710, Step::HandsFree(Arc::new(())))]
        );
    }
    #[test]
    fn intervalo_ou_outra_tecla_desfaz_o_toque_duplo() {
        assert_eq!(run(&[(80, true, false), (440, false, false), (510, true, false), (600, false, false)]), []);
        assert_eq!(run(&[(80, true, false), (150, false, true), (220, true, false), (300, false, false)]), []);
        assert_eq!(run(&[(80, true, false), (150, false, false), (220, true, true), (300, false, false)]), []);
    }
    #[test]
    fn segurar_na_segunda_vez_continua_parando_ao_soltar() {
        assert_eq!(
            run(&[(80, true, false), (150, false, false), (700, true, false), (800, false, false)]),
            [(270, Step::Start), (450, Step::Sure), (700, Step::Stop)]
        );
    }
    #[test]
    fn desativar_para_o_ditado_livre_e_esquece_os_toques() {
        let mut h = Hold::default();
        let start = Instant::now();
        let mut step = |ms, alt, enabled| h.step(alt, false, enabled, start + Duration::from_millis(ms));
        for (ms, alt) in [(0, true), (70, false), (120, true), (190, false)] {
            assert_eq!(step(ms, alt, false), None);
        }
        assert_eq!(step(240, true, true), None);
        assert_eq!(step(300, false, true), None);
        assert_eq!(step(400, true, true), None);
        let session = step(470, false, true);
        assert!(matches!(session, Some(Step::HandsFree(_))));
        assert_eq!(step(500, false, false), Some(Step::Stop));
        assert_eq!(step(510, false, false), None);
    }
    #[test]
    fn parar_pela_janela_no_terceiro_toque_nao_reabre_o_microfone() {
        let mut h = Hold::default();
        let start = Instant::now();
        let mut step = |ms, alt| h.step(alt, false, true, start + Duration::from_millis(ms));
        step(0, true);
        step(70, false);
        step(150, true);
        let session = step(220, false);
        assert_eq!(step(1200, true), Some(Step::Sure));
        drop(session);
        assert_eq!(step(1400, true), None);
        assert_eq!(step(1500, false), None);
        assert_eq!(step(1600, true), None);
        assert_eq!(step(1720, true), Some(Step::Start));
    }
    #[test]
    fn translation_stops_on_either_release_and_never_counts_as_a_tap() {
        for alt in [true, false] {
            let mut h = Hold::default();
            let start = Instant::now();
            assert_eq!(h.chord(true, true, true, true, start), None);
            assert_eq!(h.chord(true, true, true, true, start + WAIT), Some(Step::Translate));
            assert_eq!(h.chord(true, true, true, true, start + SURE), Some(Step::Sure));
            assert_eq!(h.chord(alt, false, false, true, start + SHORTCUT), Some(Step::Stop));
            assert_eq!(h.chord(alt, false, false, true, start + SHORTCUT * 2), None);
            assert!(h.tap.is_none());
        }
    }

    #[test]
    fn late_modifier_upgrades_but_extra_key_cancels() {
        let mut h = Hold::default();
        let now = Instant::now();
        h.chord(true, false, false, true, now);
        assert_eq!(h.chord(true, false, false, true, now + WAIT), Some(Step::Start));
        assert_eq!(h.chord(true, true, true, true, now + WAIT * 2), Some(Step::Translate));
        assert_eq!(h.chord(true, true, false, true, now + WAIT * 2), Some(Step::Slip));
        assert_eq!(h.chord(false, false, false, true, now + SURE), None);
        assert!(h.tap.is_none());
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
