//! O que os outros programas fazem enquanto a pessoa dita: calam, pausam, abaixam ou nada. Depois tudo volta como estava.
//! A ideia e as medidas vêm do Hex (MIT, Christopher Langton).
use crate::i18n as t;
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum During {
    Mute,
    Pause,
    Lower,
    Nothing,
}

/// Com o nome guardado nas configurações e o que aparece na tela.
pub const CHOICES: [(During, &str, t::Label); 4] = [
    (During::Mute, "silenciar", t::MUTE),
    (During::Pause, "pausar", t::PAUSE_MEDIA),
    (During::Lower, "abaixar", t::LOWER_AUDIO),
    (During::Nothing, "nada", t::NOTHING),
];
/// Para quanto do volume de cada programa se abaixa.
pub const SHARE: f32 = 0.2;

#[cfg(windows)]
#[path = "quiet_windows.rs"]
mod windows_audio;
#[cfg(windows)]
pub use windows_audio::{Hold, finish, hold, watch};
