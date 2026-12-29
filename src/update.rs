//! GitHub is the source of trust. Select a release and the exact asset for this
//! build, then verify GitHub's SHA-256 digest before replacing any installed file.
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::Path,
    time::Duration,
};

const REPO: &str = match option_env!("DITTO_REPOSITORY") {
    Some(repo) => repo,
    None => "korefs/Ditto",
};
pub const NIGHTLY: Option<&str> = option_env!("DITTO_NIGHTLY");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_BYTES: u64 = 256 * 1024 * 1024;

#[cfg(all(windows, target_arch = "x86_64"))]
const FILE: &str = "Ditto-windows-x86_64.exe";
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const FILE: &str = "Ditto-linux-x86_64";
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
const FILE: &str = "Ditto-macos-x86_64.zip";
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const FILE: &str = "Ditto-macos-aarch64.zip";

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Channel {
    Stable,
    Nightly,
}

impl Channel {
    pub fn installed() -> Self {
        if NIGHTLY.is_some() { Self::Nightly } else { Self::Stable }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Nightly => "nightly",
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Status {
    Idle,
    Checking,
    Downloading,
    Current,
    Unavailable,
    Failed,
    Invalid,
    InstallError,
    Ready,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: u64,
    digest: Option<String>,
}

fn nightly(tag: &str) -> Option<(u64, u64)> {
    let (run, attempt) = tag.strip_prefix("nightly-")?.split_once('.')?;
    Some((run.parse().ok()?, attempt.parse().ok()?))
}

fn stable(tag: &str) -> Option<Version> {
    let v = Version::parse(tag.strip_prefix('v')?).ok()?;
    (v.pre.is_empty() && v.build.is_empty()).then_some(v)
}

// Only an explicit channel switch can move from a nightly to an older stable.
fn candidate(releases: &[Release], channel: Channel, version: &str, build: Option<&str>) -> Result<usize, Status> {
    let published = releases.iter().enumerate().filter(|(_, r)| !r.draft);
    match channel {
        Channel::Stable => {
            let (index, latest) = published
                .filter(|(_, r)| !r.prerelease)
                .filter_map(|(i, r)| Some((i, stable(&r.tag_name)?)))
                .max_by_key(|(_, v)| v.clone())
                .ok_or(Status::Unavailable)?;
            if build.is_none() && latest <= Version::parse(version).map_err(|_| Status::Invalid)? {
                return Err(Status::Current);
            }
            Ok(index)
        }
        Channel::Nightly => {
            let (index, latest) = published
                .filter(|(_, r)| r.prerelease)
                .filter_map(|(i, r)| Some((i, nightly(&r.tag_name)?)))
                .max_by_key(|(_, v)| *v)
                .ok_or(Status::Unavailable)?;
            if let Some(tag) = build
                && latest <= nightly(tag).ok_or(Status::Invalid)?
            {
                return Err(Status::Current);
            }
            Ok(index)
        }
    }
}

impl Asset {
    fn checksum(&self) -> Result<&str, Status> {
        self.digest
            .as_deref()
            .and_then(|s| s.strip_prefix("sha256:"))
            .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
            .ok_or(Status::Invalid)
    }

    fn verify_into(&self, mut source: impl Read, mut out: impl Write) -> Result<(), Status> {
        let expected = self.checksum()?;
        if self.size == 0 || self.size > MAX_BYTES {
            return Err(Status::Invalid);
        }
        let mut hash = Sha256::new();
        let mut bytes = 0;
        let mut buffer = [0u8; 65536];
        loop {
            let n = source.read(&mut buffer).map_err(|_| Status::Failed)?;
            if n == 0 {
                break;
            }
            bytes += n as u64;
            if bytes > self.size {
                return Err(Status::Invalid);
            }
            hash.update(&buffer[..n]);
            out.write_all(&buffer[..n]).map_err(|_| Status::InstallError)?;
        }
        if bytes != self.size || !format!("{:x}", hash.finalize()).eq_ignore_ascii_case(expected) {
            return Err(Status::Invalid);
        }
        out.flush().map_err(|_| Status::InstallError)
    }
}

fn asset(release: &Release) -> Result<&Asset, Status> {
    release
        .assets
        .iter()
        .find(|a| a.name == FILE && a.state == "uploaded")
        .ok_or(Status::Unavailable)
}

fn fetch(channel: Channel, progress: impl Fn(Status)) -> Result<(), Status> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .user_agent(concat!("Ditto/", env!("CARGO_PKG_VERSION")))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into();
    let path = match channel {
        Channel::Stable => "releases/latest",
        Channel::Nightly => "releases?per_page=100",
    };
    let response = agent
        .get(format!("https://api.github.com/repos/{REPO}/{path}"))
        .header("Accept", "application/vnd.github+json")
        .call();
    let mut response = match response {
        Err(ureq::Error::StatusCode(404)) => return Err(Status::Unavailable),
        result => result.map_err(|_| Status::Failed)?,
    };
    let json = response
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_vec()
        .map_err(|_| Status::Failed)?;
    let releases = match channel {
        Channel::Stable => vec![serde_json::from_slice(&json).map_err(|_| Status::Invalid)?],
        Channel::Nightly => serde_json::from_slice(&json).map_err(|_| Status::Invalid)?,
    };
    let release = &releases[candidate(&releases, channel, VERSION, NIGHTLY)?];
    let entry = asset(release)?;
    entry.checksum()?;
    progress(Status::Downloading);
    // Never follow an asset URL supplied in JSON. Only GitHub can redirect the
    // fixed HTTPS download endpoint to its asset CDN.
    let url = format!("https://github.com/{REPO}/releases/download/{}/{FILE}", release.tag_name);
    let mut response = agent.get(url).call().map_err(|_| Status::Failed)?;
    let dir = tempfile::tempdir().map_err(|_| Status::InstallError)?;
    let path = dir.path().join(FILE);
    let output = std::fs::File::create_new(&path).map_err(|_| Status::InstallError)?;
    entry.verify_into(response.body_mut().as_reader(), output)?;
    install(&path).map_err(|_| Status::InstallError)
}

pub fn check(channel: Channel, progress: impl Fn(Status)) -> Status {
    if !crate::profile::UPDATES {
        return Status::Unavailable;
    }
    match fetch(channel, progress) {
        Ok(()) => Status::Ready,
        Err(s) => s,
    }
}

#[cfg(not(target_os = "macos"))]
fn install(path: &Path) -> std::io::Result<()> {
    self_replace::self_replace(path)
}

#[cfg(target_os = "macos")]
fn install(path: &Path) -> std::io::Result<()> {
    use std::{
        ffi::CString,
        io::{Error, Result},
        os::unix::ffi::OsStrExt,
        process::Command,
    };
    // Keep the signature, Info.plist and executable together. Never replace an
    // arbitrary ancestor of a binary built from source.
    let executable = std::env::current_exe()?;
    let bundle = executable
        .ancestors()
        .nth(3)
        .filter(|p| p.extension().is_some_and(|ext| ext == "app") && executable.ends_with("Contents/MacOS/Ditto"))
        .ok_or_else(|| Error::other("not an app bundle"))?;
    let dir = tempfile::tempdir_in(bundle.parent().ok_or_else(|| Error::other("no parent"))?)?;
    let app = dir.path().join("Ditto.app");
    if !Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .arg(path)
        .arg(dir.path())
        .status()?
        .success()
        || !app.join("Contents/MacOS/Ditto").is_file()
        || !Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict"])
            .arg(&app)
            .status()?
            .success()
    {
        return Err(Error::other("invalid app bundle"));
    }
    fn as_c(p: &Path) -> Result<CString> {
        CString::new(p.as_os_str().as_bytes()).map_err(Error::other)
    }
    let (new, old) = (as_c(&app)?, as_c(bundle)?);
    // SAFETY: both strings live through the call. RENAME_SWAP is atomic on APFS.
    if unsafe { libc::renamex_np(new.as_ptr(), old.as_ptr(), libc::RENAME_SWAP) } != 0 {
        return Err(Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(tag: &str, prerelease: bool) -> Release {
        Release {
            tag_name: tag.into(),
            draft: false,
            prerelease,
            assets: vec![],
        }
    }

    #[test]
    fn stable_never_accepts_drafts_prereleases_or_downgrades() {
        let mut draft = sample("v9.0.0", false);
        draft.draft = true;
        let rs = [
            sample("nightly-12.1", true),
            sample("v3.0.0-beta", false),
            sample("v1.1.0", false),
            draft,
            sample("v5.0.0", true),
        ];
        assert_eq!(candidate(&rs, Channel::Stable, "1.0.0", None), Ok(2));
        for v in ["1.1.0", "2.0.0"] {
            assert_eq!(candidate(&rs, Channel::Stable, v, None), Err(Status::Current));
        }
        assert_eq!(candidate(&rs[..2], Channel::Stable, "0.1.0", None), Err(Status::Unavailable));
        assert_eq!(candidate(&rs, Channel::Stable, "2.0.0", Some("nightly-15.1")), Ok(2));
    }

    #[test]
    fn nightly_compares_run_and_attempt_numerically() {
        let rs = [
            sample("v2.0.0", false),
            sample("nightly-9.5", true),
            sample("nightly-10.1", true),
            sample("nightly-10.2", true),
            sample("nightly-11.1", false),
        ];
        assert_eq!(candidate(&rs, Channel::Nightly, "1.0.0", Some("nightly-10.1")), Ok(3));
        assert_eq!(
            candidate(&rs, Channel::Nightly, "1.0.0", Some("nightly-10.2")),
            Err(Status::Current)
        );
        assert_eq!(
            candidate(&rs, Channel::Nightly, "1.0.0", Some("nightly-11.1")),
            Err(Status::Current)
        );
    }

    #[test]
    fn exact_platform_and_integrity_required() {
        let mut release = sample("v1.0.0", false);
        release.assets.push(Asset {
            name: "foreign.exe".into(),
            state: "uploaded".into(),
            size: 3,
            digest: None,
        });
        assert!(asset(&release).is_err());
        release.assets[0].name = FILE.into();
        assert_eq!(asset(&release).unwrap().verify_into(&b"abc"[..], Vec::new()), Err(Status::Invalid));
        release.assets[0].digest = Some(format!("sha256:{:x}", Sha256::digest(b"abc")));
        let file = asset(&release).unwrap();
        for bad in [b"ab".as_slice(), b"abc!", b"abd"] {
            assert_eq!(file.verify_into(bad, Vec::new()), Err(Status::Invalid));
        }
        let mut bytes = Vec::new();
        file.verify_into(&b"abc"[..], &mut bytes).unwrap();
        assert_eq!(bytes, b"abc");
    }
}
