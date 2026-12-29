//! The display language is independent of the recognition model and of saved file keys.
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Language {
    PtBr,
    En,
    Es,
    ZhCn,
}

pub const DICTATION_KEY: &str = if cfg!(target_os = "macos") { "Option" } else { "Alt" };
pub const LANGUAGES: [Language; 4] = [Language::PtBr, Language::En, Language::Es, Language::ZhCn];
static UI: AtomicU8 = AtomicU8::new(Language::En as u8);

impl Language {
    pub fn from_locale(locale: &str) -> Self {
        match locale
            .split(['-', '_', '.', '@'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "pt" => Self::PtBr,
            "es" => Self::Es,
            "zh" | "cn" => Self::ZhCn,
            _ => Self::En,
        }
    }

    pub fn code(self) -> &'static str {
        ["pt-BR", "en", "es", "zh-CN"][self as usize]
    }

    pub fn name(self) -> &'static str {
        ["Português (Brasil)", "English", "Español", "简体中文"][self as usize]
    }

    pub fn initial_dictation(self) -> &'static str {
        match self {
            Self::PtBr => "pt",
            Self::Es => "es",
            _ => "en",
        }
    }
}

pub fn current() -> Language {
    LANGUAGES[UI.load(Relaxed) as usize]
}

pub fn select(language: Option<Language>) {
    let language = language.unwrap_or_else(|| {
        #[cfg(feature = "teste")]
        if let Ok(locale) = std::env::var("DITADO_LOCALE") {
            return Language::from_locale(&locale);
        }
        Language::from_locale(&sys_locale::get_locale().unwrap_or_default())
    });
    UI.store(language as u8, Relaxed);
}

#[derive(Clone, Copy)]
pub struct Label([&'static str; 4]);
impl Label {
    pub fn with_key(self) -> String {
        self.get().replace("{key}", DICTATION_KEY)
    }
    pub fn get(self) -> &'static str {
        self.0[current() as usize]
    }
}

macro_rules! labels {
    ($($id:ident = $pt:literal, $en:literal, $es:literal, $zh:literal;)*) => {
        $(pub const $id: Label = Label([$pt, $en, $es, $zh]);)*
        #[cfg(test)]
        const ALL: &[Label] = &[$($id),*];
    };
}
include!("i18n/labels.rs");

// Rust checks the placeholders in all four formats at compile time.
#[macro_export]
macro_rules! tr_format {
    ($pt:literal, $en:literal, $es:literal, $zh:literal $(, $arg:expr)* $(,)?) => {{
        use $crate::i18n::Language::*;
        match $crate::i18n::current() {
            PtBr => format!($pt $(, $arg)*),
            En => format!($en $(, $arg)*),
            Es => format!($es $(, $arg)*),
            ZhCn => format!($zh $(, $arg)*),
        }
    }};
}
pub use crate::tr_format as fmt;

pub fn date([year, month, day, ..]: [u16; 6], include_year: bool) -> String {
    let m = month as usize - 1;
    let y = if include_year { format!(" {year}") } else { String::new() };
    match current() {
        Language::En => {
            let month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][m];
            if include_year {
                format!("{month} {day},{y}")
            } else {
                format!("{month} {day}")
            }
        }
        Language::ZhCn => {
            let y = if include_year { format!("{year}年") } else { String::new() };
            format!("{y}{month}月{day}日")
        }
        lang => {
            let month = if lang == Language::Es {
                ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"][m]
            } else {
                ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"][m]
            };
            format!("{day} {month}{y}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_and_speech_fallbacks() {
        for (code, expected) in [
            ("pt_BR.UTF-8", "pt-BR"),
            ("pt-PT", "pt-BR"),
            ("zh-Hans-CN", "zh-CN"),
            ("ZH_cn", "zh-CN"),
            ("es-419", "es"),
            ("en-AU", "en"),
            ("de-DE", "en"),
            ("", "en"),
            ("C", "en"),
        ] {
            assert_eq!(Language::from_locale(code).code(), expected);
        }
        assert_eq!(Language::ZhCn.initial_dictation(), "en");
    }

    #[test]
    fn every_label_has_four_values() {
        for label in ALL {
            assert!(label.0.iter().all(|s| !s.trim().is_empty()), "{:?}", label.0);
        }
    }
}
