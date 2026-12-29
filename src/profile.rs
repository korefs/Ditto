//! Build identity is fixed at compile time. An update preference cannot select a data directory.
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Stable,
    Nightly,
    Dev,
}

pub const CURRENT: Profile = Profile::detect(option_env!("DITTO_REPOSITORY"), option_env!("DITTO_NIGHTLY"));
pub const UPDATES: bool = !cfg!(feature = "teste") && option_env!("DITTO_REPOSITORY").is_some();

impl Profile {
    const fn detect(repository: Option<&str>, nightly: Option<&str>) -> Self {
        match (repository, nightly) {
            (_, Some(_)) => Self::Nightly,
            (Some(_), None) => Self::Stable,
            _ => Self::Dev,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Stable => "Ditto",
            Self::Nightly => "Ditto Nightly",
            Self::Dev => "Ditto Dev",
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Stable => "ditto-ditado",
            Self::Nightly => "ditto-ditado-nightly",
            Self::Dev => "ditto-ditado-dev",
        }
    }

    pub const fn tray_by_default(self) -> bool {
        !matches!(self, Self::Dev)
    }

    const fn folder(self) -> &'static str {
        match self {
            Self::Stable => "Ditados",
            Self::Nightly => "Ditados Nightly",
            Self::Dev => "Ditados Dev",
        }
    }

    pub fn history(self) -> PathBuf {
        if let Some(dir) = std::env::var_os("DITADOS_DIR") {
            return dir.into();
        }
        std::env::home_dir().expect("home directory").join(self.folder())
    }
}

pub const fn version() -> &'static str {
    match CURRENT {
        Profile::Stable => env!("CARGO_PKG_VERSION"),
        Profile::Nightly => option_env!("DITTO_NIGHTLY").unwrap(),
        Profile::Dev => concat!(env!("CARGO_PKG_VERSION"), "-dev+", env!("DITTO_REV")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_dev_starts_without_the_tray() {
        assert!(!Profile::Dev.tray_by_default());
        assert!(Profile::Stable.tray_by_default());
        assert!(Profile::Nightly.tray_by_default());
    }

    #[test]
    fn builds_have_separate_profiles_and_preserve_stable_paths() {
        let stable = Profile::detect(Some("korefs/Ditto"), None);
        let nightly = Profile::detect(Some("korefs/Ditto"), Some("nightly-8.1"));
        let dev = Profile::detect(None, None);
        assert_eq!(stable.id(), "ditto-ditado");
        assert_eq!(stable.folder(), "Ditados");
        assert_eq!(dev, Profile::Dev);
        assert_eq!(nightly, Profile::Nightly);
        for (a, b) in [(stable, nightly), (stable, dev), (nightly, dev)] {
            assert_ne!(a.id(), b.id());
            assert_ne!(a.name(), b.name());
            assert_ne!(a.folder(), b.folder());
        }
    }
}
