//! Só nos testes: `DITADO_ROTEIRO` diz o que apertar e quando, em ms desde a abertura, sem tocar no mouse nem no teclado do PC.
//! `1500:120,107` clica, `1500:b120,107` clica com o botão direito, `tecla=Ctrl+F`, `texto=oi`, `gravar`, `abrir`.
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, pos2};
use std::cell::RefCell;

thread_local!(static PLAN: RefCell<Option<Vec<(f64, String)>>> = const { RefCell::new(None) });

/// Põe na janela o que já está na hora. Devolve `gravar`, `abrir` e `alt=1` (1 Alt, 3 Alt com outra tecla, 5 tradução, 0 solto) para quem chamou fazer.
pub fn play(raw: &mut egui::RawInput) -> Option<String> {
    let now = raw.time.unwrap_or(0.0) * 1000.0;
    let a = PLAN.with_borrow_mut(|p| {
        let p = p.get_or_insert_with(read);
        (p.first()?.0 <= now).then(|| p.remove(0).1)
    })?;
    let (kind, rest) = a.split_once('=').unwrap_or((&a, ""));
    let at = || {
        let (x, y) = rest.split_once(',').unwrap();
        pos2(x.parse().unwrap(), y.parse().unwrap())
    };
    let button = |button, pressed| Event::PointerButton { pos: at(), button, pressed, modifiers: Modifiers::NONE };
    match kind {
        "move" => raw.events.push(Event::PointerMoved(at())),
        "desce" => raw.events.push(button(PointerButton::Primary, true)),
        "sobe" => raw.events.push(button(PointerButton::Primary, false)),
        "bdesce" => raw.events.push(button(PointerButton::Secondary, true)),
        "bsobe" => raw.events.push(button(PointerButton::Secondary, false)),
        "roda" => raw.events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, rest.parse().unwrap()), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Modifiers::NONE }),
        "texto" => raw.events.push(Event::Text(rest.into())),
        "tecla" => {
            let (modifiers, name) = rest.strip_prefix("Ctrl+").map_or((Modifiers::NONE, rest), |n| (Modifiers::CTRL | Modifiers::COMMAND, n));
            let key = Key::from_name(name).unwrap();
            raw.events.push(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
        }
        _ => return Some(a),
    }
    None
}

fn read() -> Vec<(f64, String)> {
    let plan = std::env::var("DITADO_ROTEIRO").unwrap_or_default();
    let steps = plan.split(';').filter_map(|s| s.split_once(':')).map(|(t, a)| (t.parse::<f64>().unwrap(), a));
    steps
        .flat_map(|(t, a)| {
            if a.contains('=') || !a.contains(',') {
                return vec![(t, a.to_string())];
            }
            let (b, at) = a.strip_prefix('b').map_or(("", a), |at| ("b", at));
            vec![(t, format!("move={at}")), (t + 60.0, format!("{b}desce={at}")), (t + 120.0, format!("{b}sobe={at}"))]
        })
        .collect()
}
