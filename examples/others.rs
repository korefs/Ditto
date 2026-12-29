//! Testa `quiet` num programa aberto só para isso: `cargo run --release --features teste --example others -- <parte> <pid>`
//! volume: abaixa, cala e devolve; morre: abaixa e morre sem devolver; volta: abre de novo e devolve; ver: mostra o volume mudando; pausa: um vídeo de mentira.
#[cfg(not(windows))]
fn main() {
    eprintln!("This example controls Windows audio sessions.");
}
#[cfg(windows)]
fn main() {
    audio::run();
}
#[cfg(windows)]
mod audio {
    use ditado::quiet::{self, During};
    use std::time::{Duration, Instant};
    use windows::Foundation::Uri;
    use windows::Media::Core::MediaSource;
    use windows::Media::Playback::MediaPlayer;
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::*;
    use windows::core::{HSTRING, Interface};

    fn session(pid: u32) -> Option<ISimpleAudioVolume> {
        // SAFETY: COM iniciado no começo do programa.
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let m: IAudioSessionManager2 = all
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .ok()?
                .Activate(CLSCTX_ALL, None)
                .ok()?;
            let list = m.GetSessionEnumerator().ok()?;
            let of = |i| list.GetSession(i).ok()?.cast::<IAudioSessionControl2>().ok();
            (0..list.GetCount().ok()?)
                .filter_map(of)
                .find(|s| s.GetProcessId().unwrap_or(0) == pid)?
                .cast()
                .ok()
        }
    }

    pub fn run() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut args = std::env::args().skip(1);
        let part = args.next().unwrap();
        let pid: u32 = args.next().unwrap_or_default().parse().unwrap_or(0);
        let sleep = |ms| std::thread::sleep(Duration::from_millis(ms));
        let notes = std::env::temp_dir().join("ditto-teste-volumes.txt");
        let see = || {
            session(pid).map(|s| unsafe {
                (
                    (s.GetMasterVolume().unwrap() * 100.0).round() / 100.0,
                    s.GetMute().unwrap().as_bool(),
                )
            })
        };
        // SAFETY: nenhuma outra thread lê o ambiente agora.
        unsafe { std::env::set_var("DITADO_ALVO", pid.to_string()) };
        match part.as_str() {
            "volume" => {
                quiet::watch(notes.clone());
                let s = session(pid).expect("o programa de teste não tem som");
                unsafe { s.SetMasterVolume(0.8, std::ptr::null()).unwrap() };
                let check = |what: &str, want: (f32, bool)| {
                    println!("{} {what}: {:?}", if see() == Some(want) { "certo " } else { "ERRADO" }, see())
                };
                let h = quiet::hold(During::Lower, 0.2);
                sleep(250);
                check("abaixado para 20% de 80%", (0.16, false));
                drop(h);
                sleep(300);
                println!("       voltando: {:?}", see());
                sleep(700);
                check("devolvido", (0.8, false));
                let h = quiet::hold(During::Lower, 0.2);
                sleep(250);
                drop(h);
                sleep(200);
                let h = quiet::hold(During::Lower, 0.2); // outro ditado antes de terminar de voltar
                sleep(250);
                check("dois ditados colados", (0.16, false));
                drop(h);
                sleep(1000);
                check("devolvido", (0.8, false));
                let h = quiet::hold(During::Mute, 0.2);
                sleep(200);
                check("calado", (0.8, true));
                drop(h);
                sleep(200);
                check("devolvido", (0.8, false));
                let h = quiet::hold(During::Lower, 0.2);
                sleep(250);
                unsafe { s.SetMasterVolume(0.5, std::ptr::null()).unwrap() };
                drop(h);
                sleep(1000);
                check("a pessoa mexeu no meio, fica o dela", (0.5, false));
                let h = quiet::hold(During::Lower, 0.2);
                sleep(250);
                quiet::finish();
                check("fechar o Ditto devolve na hora", (0.5, false));
                std::mem::forget(h);
                println!("anotação apagada: {}", !notes.exists());
            }
            "morre" => {
                quiet::watch(notes.clone());
                let h = quiet::hold(During::Lower, 0.2);
                sleep(300);
                println!("abaixado: {:?}, anotado: {}", see(), notes.exists());
                std::mem::forget(h);
                std::process::exit(1);
            }
            "volta" => {
                quiet::watch(notes.clone());
                sleep(500);
                println!("depois de abrir de novo: {:?}, anotação apagada: {}", see(), !notes.exists());
            }
            "ver" => {
                let (t, mut was) = (Instant::now(), None);
                while t.elapsed() < Duration::from_secs(12) {
                    let is = see();
                    if is != was {
                        let ms = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() % 1_000_000;
                        println!("{ms} volume {is:?}");
                        was = is;
                    }
                    sleep(40);
                }
            }
            "pausa" => {
                unsafe { std::env::set_var("DITADO_ALVO_MIDIA", "others") };
                quiet::watch(notes);
                let file = std::path::absolute("tests/quiet.wav").unwrap();
                let p = MediaPlayer::new().unwrap();
                p.SetSource(
                    &MediaSource::CreateFromUri(
                        &Uri::CreateUri(&HSTRING::from(format!("file:///{}", file.display().to_string().replace('\\', "/")))).unwrap(),
                    )
                    .unwrap(),
                )
                .unwrap();
                p.Play().unwrap();
                sleep(2000);
                let state = || p.PlaybackSession().unwrap().PlaybackState().unwrap().0; // 3 tocando, 4 pausado
                println!("antes {}", state());
                let h = quiet::hold(During::Pause, 0.2);
                sleep(1000);
                println!("durante {}", state());
                drop(h);
                sleep(1000);
                println!("depois {}", state());
                p.Pause().unwrap();
                sleep(500);
                let h = quiet::hold(During::Pause, 0.2);
                sleep(500);
                drop(h);
                sleep(1000);
                println!("já estava pausado, continua {}", state());
            }
            _ => {}
        }
    }
}
