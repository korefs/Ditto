//! Abre qualquer áudio ou vídeo pelo ffmpeg.
use crate::i18n as t;
use std::io::Read;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

/// O ffmpeg ao lado do programa, o do Chocolatey sem o atalho dele (que deixaria um processo solto), ou o do PATH.
#[cfg(windows)]
fn ffmpeg() -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("ffmpeg.exe")));
    let choco = PathBuf::from(r"C:\ProgramData\chocolatey\lib\ffmpeg\tools\ffmpeg\bin\ffmpeg.exe");
    beside.into_iter().chain([choco]).find(|p| p.is_file()).unwrap_or("ffmpeg".into())
}

#[cfg(unix)]
fn ffmpeg() -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("ffmpeg")));
    beside.into_iter().chain([PathBuf::from("/opt/homebrew/bin/ffmpeg"), PathBuf::from("/usr/local/bin/ffmpeg")])
        .find(|p| p.is_file()).unwrap_or_else(|| PathBuf::from("ffmpeg"))
}

fn command() -> Command {
    let mut c = Command::new(ffmpeg());
    // só arquivos: uma lista de reprodução não pode ir buscar nada na internet
    #[cfg(windows)]
    c.creation_flags(NO_WINDOW);
    c.args(["-hide_banner", "-nostdin", "-protocol_whitelist", "file,pipe"]).stdin(Stdio::null());
    c
}

const MISSING: t::Label = t::FFMPEG_MISSING;

/// Quantos segundos tem o arquivo.
pub fn seconds(path: &Path) -> Option<f64> {
    let out = command().arg("-i").arg(path).output().ok()?;
    let text = String::from_utf8_lossy(&out.stderr);
    let t = text.split("Duration: ").nth(1)?.split(',').next()?;
    t.split(':').try_fold(0.0, |a, x| Some(a * 60.0 + x.trim().parse::<f64>().ok()?))
}

/// Som decodificado, lido aos poucos. Ao ser descartado, encerra o ffmpeg.
pub struct Sound {
    child: Child,
}

impl Sound {
    pub fn open(path: &Path, from: f64, rate: u32, channels: u16, speed: f64) -> Result<Sound, String> {
        if !path.is_file() {
            return Err(t::AUDIO_MISSING.get().into());
        }
        let mut c = command();
        c.args(["-loglevel", "quiet", "-ss", &format!("{from:.3}"), "-i"]).arg(path);
        c.args(["-map", "0:a:0", "-vn", "-sn", "-dn"]);
        if speed != 1.0 {
            c.args(["-af", &format!("atempo={speed}")]);
        }
        c.args(["-ac", &channels.to_string(), "-ar", &rate.to_string(), "-f", "f32le", "pipe:1"]);
        let child = c.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| MISSING.get())?;
        Ok(Sound { child })
    }

    /// Até `n` amostras; menos só no fim do arquivo.
    pub fn read(&mut self, n: usize) -> Vec<f32> {
        let mut b = Vec::with_capacity(n * 4);
        if let Some(out) = &mut self.child.stdout {
            let _ = out.take(n as u64 * 4).read_to_end(&mut b);
        }
        b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
