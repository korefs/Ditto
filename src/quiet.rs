//! O que os outros programas fazem enquanto a pessoa dita: calam, pausam, abaixam ou nada. Depois tudo volta como estava.
//! A ideia e as medidas vêm do Hex (MIT, Christopher Langton).
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Media::Control::{GlobalSystemMediaTransportControlsSession as Media, GlobalSystemMediaTransportControlsSessionManager as MediaManager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status};
use windows::Win32::Media::Audio::{IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::core::Interface;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum During {
    Mute,
    Pause,
    Lower,
    Nothing,
}

/// Com o nome guardado nas configurações e o que aparece na tela.
pub const CHOICES: [(During, &str, &str); 4] = [(During::Mute, "silenciar", "Silenciar"), (During::Pause, "pausar", "Pausar mídia"), (During::Lower, "abaixar", "Abaixar áudio"), (During::Nothing, "nada", "Não fazer nada")];
/// Para quanto do volume de cada programa se abaixa.
pub const SHARE: f32 = 0.2;

/// Abaixa logo, antes da fala; volta aos poucos, para não assustar.
const DOWN: Duration = Duration::from_millis(120);
const UP: Duration = Duration::from_millis(700);

enum Ask {
    Hold(During, f32),
    Free,
    Bye(Sender<()>),
}

static TX: OnceLock<Mutex<Sender<Ask>>> = OnceLock::new();

/// `notes`: onde anotar o que foi mexido. Se o programa for morto no meio de um ditado, a próxima abertura desfaz.
pub fn watch(notes: PathBuf) {
    TX.get_or_init(|| {
        let (tx, rx) = channel();
        std::thread::spawn(move || worker(&rx, &notes));
        Mutex::new(tx)
    });
}

fn ask(a: Ask) {
    if let Some(tx) = TX.get() {
        let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(a);
    }
}

/// Enquanto existe, os outros programas ficam quietos.
pub struct Hold(());

pub fn hold(how: During, share: f32) -> Hold {
    ask(Ask::Hold(how, share));
    Hold(())
}

impl Drop for Hold {
    fn drop(&mut self) {
        ask(Ask::Free);
    }
}

/// Ao fechar o programa: devolve o som na hora e espera ficar pronto.
pub fn finish() {
    let (tx, rx) = channel();
    ask(Ask::Bye(tx));
    let _ = rx.recv_timeout(Duration::from_secs(2));
}

/// O volume de um programa no Windows.
struct App {
    id: String,
    volume: ISimpleAudioVolume,
}

// SAFETY dos quatro: interface COM viva, usada só na thread que a criou.
impl App {
    fn level(&self) -> Option<f32> {
        unsafe { self.volume.GetMasterVolume() }.ok()
    }
    fn set_level(&self, v: f32) {
        let _ = unsafe { self.volume.SetMasterVolume(v.clamp(0.0, 1.0), std::ptr::null()) };
    }
    fn mute(&self, on: bool) -> bool {
        unsafe { self.volume.SetMute(on, std::ptr::null()) }.is_ok()
    }
    fn muted(&self) -> bool {
        unsafe { self.volume.GetMute() }.map_or(true, |m| m.as_bool())
    }
}

/// Uma mudança a desfazer. `now`: o volume que pusemos; `None` se foi calado.
#[derive(Clone, PartialEq, Debug)]
struct Debt {
    id: String,
    was: f32,
    now: Option<f32>,
}

impl Debt {
    fn write(&self) -> String {
        format!("{}\t{}\t{}\n", self.was, self.now.map_or("mudo".into(), |n| n.to_string()), self.id)
    }
    fn read(line: &str) -> Option<Debt> {
        let mut p = line.splitn(3, '\t');
        let (was, now, id) = (p.next()?.parse().ok()?, p.next()?, p.next()?);
        Some(Debt { id: id.into(), was, now: if now == "mudo" { None } else { Some(now.parse().ok()?) } })
    }
}

/// O volume ainda é o que pusemos? Se a pessoa mexeu no meio, fica o que ela escolheu.
fn ours(level: f32, set: f32) -> bool {
    (level - set).abs() < 0.01
}

enum Held {
    Nothing,
    Muted(Vec<App>),
    Lowered(Vec<(App, f32, f32)>), // como era, como ficou
    Paused(Vec<Media>),
}

fn apps() -> windows::core::Result<Vec<App>> {
    // SAFETY: COM iniciado nesta thread; os textos devolvidos são liberados aqui.
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let manager: IAudioSessionManager2 = all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
        let list = manager.GetSessionEnumerator()?;
        let mut out = Vec::new();
        for i in 0..list.GetCount()? {
            let Ok(s) = list.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            let pid = s.GetProcessId().unwrap_or(0);
            if pid == std::process::id() || !allowed(pid) {
                continue;
            }
            // este nome continua o mesmo quando o programa fecha e abre
            let id = s.GetSessionIdentifier().map(|p| {
                let t = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.as_ptr().cast()));
                t
            });
            if let (Ok(volume), Ok(id)) = (s.cast(), id) {
                out.push(App { id, volume });
            }
        }
        Ok(out)
    }
}

/// Um teste só mexe no programa que ele mesmo abriu.
fn allowed(pid: u32) -> bool {
    !cfg!(feature = "teste") || std::env::var("DITADO_ALVO").is_ok_and(|a| a == pid.to_string())
}
fn allowed_media(m: &Media) -> bool {
    !cfg!(feature = "teste") || std::env::var("DITADO_ALVO_MIDIA").is_ok_and(|a| m.SourceAppUserModelId().is_ok_and(|id| id.to_string().contains(&a)))
}

fn playing() -> windows::core::Result<Vec<Media>> {
    let all = MediaManager::RequestAsync()?.join()?.GetSessions()?;
    Ok(all.into_iter().filter(|m| allowed_media(m) && m.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == Status::Playing)).collect())
}

fn worker(rx: &Receiver<Ask>, notes: &Path) {
    // SAFETY: uma vez por thread; vale até ela acabar.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut debts: Vec<Debt> = std::fs::read_to_string(notes).unwrap_or_default().lines().filter_map(Debt::read).collect();
    settle(&mut debts, notes);
    let mut held = Held::Nothing;
    let mut next = None;
    loop {
        let Some(a) = next.take().or_else(|| rx.recv().ok()) else { return };
        let old = std::mem::replace(&mut held, Held::Nothing);
        match a {
            Ask::Hold(how, share) => {
                free(old, None);
                settle(&mut debts, notes);
                held = begin(how, share, &debts, notes);
            }
            Ask::Free => {
                next = free(old, Some(rx));
                save(&debts, notes);
            }
            Ask::Bye(done) => {
                free(old, None);
                save(&debts, notes);
                let _ = done.send(());
            }
        }
    }
}

fn begin(how: During, share: f32, debts: &[Debt], notes: &Path) -> Held {
    let note = |new: Vec<Debt>| save(&[debts, &new].concat(), notes);
    match how {
        During::Nothing => Held::Nothing,
        During::Pause => Held::Paused(playing().unwrap_or_default().into_iter().filter(|m| m.TryPauseAsync().and_then(|p| p.join()).unwrap_or(false)).collect()),
        During::Mute => {
            let loud: Vec<App> = apps().unwrap_or_default().into_iter().filter(|a| !a.muted()).collect();
            note(loud.iter().map(|a| Debt { id: a.id.clone(), was: 1.0, now: None }).collect());
            Held::Muted(loud.into_iter().filter(|a| a.mute(true)).collect())
        }
        During::Lower => {
            let list = apps().unwrap_or_default().into_iter().filter_map(|a| a.level().map(|v| (a, v, v * share.clamp(0.0, 1.0))));
            let list: Vec<(App, f32, f32)> = list.filter(|x| x.1 - x.2 > 0.002).collect();
            note(list.iter().map(|(a, was, now)| Debt { id: a.id.clone(), was: *was, now: Some(*now) }).collect());
            slide(DOWN, None, |t| list.iter().for_each(|(a, was, now)| a.set_level(was + (now - was) * t)));
            Held::Lowered(list)
        }
    }
}

/// Devolve tudo. Com `rx`, volta aos poucos; um pedido novo apressa a volta e é devolvido para ser atendido.
fn free(held: Held, rx: Option<&Receiver<Ask>>) -> Option<Ask> {
    match held {
        Held::Nothing => {}
        Held::Muted(list) => list.iter().for_each(|a| _ = a.mute(false)),
        Held::Paused(list) => list.iter().for_each(|m| _ = m.TryPlayAsync().and_then(|p| p.join())),
        Held::Lowered(mut list) => {
            list.retain(|(a, _, now)| a.level().is_some_and(|v| ours(v, *now)));
            let long = if rx.is_some() { UP } else { Duration::ZERO };
            return slide(long, rx, |t| list.iter().for_each(|(a, was, now)| a.set_level(now + (was - now) * t)));
        }
    }
    None
}

/// Chama `f` de 0 a 1 ao longo de `long`, começando e terminando devagar.
fn slide(long: Duration, rx: Option<&Receiver<Ask>>, f: impl Fn(f32)) -> Option<Ask> {
    let from = Instant::now();
    loop {
        let next = rx.and_then(|r| r.try_recv().ok());
        if from.elapsed() >= long || next.is_some() {
            f(1.0);
            return next;
        }
        let t = from.elapsed().as_secs_f32() / long.as_secs_f32();
        f(t * t * (3.0 - 2.0 * t));
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// Desfaz o que ficou de uma vez em que o programa morreu no meio. O que é de um programa fechado espera ele abrir.
fn settle(debts: &mut Vec<Debt>, notes: &Path) {
    if debts.is_empty() {
        return;
    }
    let list = apps().unwrap_or_default();
    debts.retain(|d| {
        let mut seen = false;
        for a in list.iter().filter(|a| a.id == d.id) {
            seen = true;
            match d.now {
                None => _ = a.mute(false),
                Some(now) if a.level().is_some_and(|v| ours(v, now)) => a.set_level(d.was),
                Some(_) => {}
            }
        }
        !seen
    });
    save(debts, notes);
}

fn save(debts: &[Debt], notes: &Path) {
    if debts.is_empty() {
        let _ = std::fs::remove_file(notes);
    } else {
        let _ = notes.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(notes, debts.iter().map(Debt::write).collect::<String>());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anotacao_vai_e_volta() {
        for now in [None, Some(0.2)] {
            let d = Debt { id: r"{0.0.0}|\Device\x.exe%b{0}".into(), was: 0.75, now };
            assert_eq!(Debt::read(d.write().trim_end()), Some(d));
        }
        assert_eq!(Debt::read("lixo"), None);
    }
}
