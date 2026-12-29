//! Teste do motor inteiro, sem microfone: `cargo run --release --features teste --example engine -- <parte>`
use ditado::engine::*;
use ditado::library::Library;
use ditado::player::Player;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn main() {
    let part = std::env::args().nth(1).unwrap();
    let dir = std::env::temp_dir().join(format!("ditados-teste-{part}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let t = |f: &str| std::path::absolute("tests").unwrap().join(f);
    let sleep = |ms| std::thread::sleep(Duration::from_millis(ms));
    if part == "arquivos" {
        std::fs::copy(t("speech48k.wav"), dir.join("2026-12-20 10h00m00.wav")).unwrap(); // ficou sem texto
        std::fs::write(dir.join("quebrado.mp3"), b"nada").unwrap();
    }
    let set = Settings { type_out: false, during: ditado::quiet::During::Nothing, ..Default::default() };
    let lib = Library { dir: dir.clone() };
    let view: Shared = Arc::new(Mutex::new(View::new(set, lib.load())));
    let e = Engine::start(view.clone(), lib.clone(), || ());
    let wait = |what: &str, secs: u64, f: &dyn Fn(&View) -> bool| {
        let t = Instant::now();
        while !f(&lock(&view)) {
            assert!(t.elapsed().as_secs() < secs, "demorou demais: {what}");
            sleep(5);
        }
        println!("{what}: {:.2?}", t.elapsed());
    };
    wait("modelo", 10, &|v| v.phase == Phase::Idle);
    match part.as_str() {
        "dois" => {
            // SAFETY: nenhuma outra thread lê o ambiente agora.
            unsafe { std::env::set_var("DITADO_MIC", t("speech48k.wav")); std::env::set_var("DITADO_PC", t("pc.wav")) };
            e.send(Cmd::Toggle);
            wait("ouvindo", 3, &|v| v.phase == Phase::Listening);
            sleep(8000);
            lock(&view).settings.hear = [true, true];
            sleep(4000);
            let v = lock(&view);
            let n = v.now.as_ref().unwrap();
            println!("ao vivo: {:?}\n   {:?}", n.paras, n.open);
            drop(v);
            sleep(9000);
            e.send(Cmd::Toggle);
            wait("texto final", 3, &|v| v.phase == Phase::Idle);
        }
        "arquivos" => {
            for f in ["voice-note.ogg", "video.mp4"] {
                e.add(t(f), None, None);
            }
            e.add(dir.join("quebrado.mp3"), None, None);
            wait("fila", 30, &|v| v.jobs.iter().all(|j| matches!(j.state, JobState::Failed(_))));
            for j in &lock(&view).jobs {
                if let JobState::Failed(why) = &j.state { println!("falhou {}: {why}", j.name) }
            }
        }
        "mic" => {
            // abre o microfone de verdade por 3 s, só mede o nível e joga fora
            e.send(Cmd::Toggle);
            wait("ouvindo o microfone", 3, &|v| v.phase == Phase::Listening);
            let mut max = 0f32;
            for _ in 0..300 { sleep(10); max = max.max(lock(&view).now.as_ref().map_or(0.0, |n| n.level[0])); }
            println!("nível {max:.6}, aviso: {:?}", lock(&view).note.as_ref().map(|n| n.0.clone()));
            e.send(Cmd::Cancel);
            wait("descartou", 3, &|v| v.phase == Phase::Idle);
            println!("sobrou: {}", std::fs::read_dir(&dir).unwrap().count());
        }
        "som" => {
            // toca baixo demais para se ouvir e confere que o som do PC chega, acelerado e com salto
            let mut p = Player::default();
            p.take("x", Some(&t("low.wav")), 19.9);
            lock(&view).settings.hear = [false, true];
            e.send(Cmd::Toggle);
            wait("ouvindo o PC", 3, &|v| v.phase == Phase::Listening);
            sleep(1200);
            println!("silêncio: nível {:.6}", lock(&view).now.as_ref().unwrap().level[PC]);
            p.play().unwrap();
            let mut max = 0f32;
            for _ in 0..150 { sleep(10); max = max.max(lock(&view).now.as_ref().unwrap().level[PC]); }
            println!("tocando: nível {max:.6}, lugar {:.2}s", p.at());
            p.seek(10.0).unwrap();
            for _ in 0..3 { p.next_speed().unwrap(); }
            sleep(1500);
            println!("de 10 s em 2x, depois de 1,5 s: {:.2}s", p.at());
            p.seek(19.0).unwrap();
            sleep(1500);
            p.tick();
            println!("no fim: tocando {}, lugar {:.2}", p.playing(), p.at());
            e.send(Cmd::Cancel);
            wait("descartou", 3, &|v| v.phase == Phase::Idle);
            println!("sobrou: {}", std::fs::read_dir(&dir).unwrap().count());
        }
        _ => panic!("dois, arquivos ou som"),
    }
    for i in &lock(&view).items {
        println!("\n===== {}\n{}", i.id, std::fs::read_to_string(lib.path(&i.id)).unwrap());
    }
    println!("nota: {:?}", lock(&view).note.as_ref().map(|n| &n.0));
}
