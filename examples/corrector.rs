//! O caminho inteiro da correção, sem microfone: `corrector <modelo.gguf> <pasta ou .wav> [real]`. Com `real`, o som chega no tempo dele.
use ditado::engine::*;
use ditado::fix::{self, State, Take};
use ditado::live::Live;
use ditado::{models, wav};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    // SAFETY: nenhuma outra thread existe ainda.
    unsafe { std::env::set_var("DITADOS_DIR", std::env::temp_dir().join("ditto-corretor")) };
    let set = Settings { fixer: models::FILE.into(), fixer_file: Some(a[0].clone().into()), ..Default::default() };
    let view: Shared = Arc::new(Mutex::new(View::new(set, Vec::new())));
    let t = Instant::now();
    fix::start(view.clone(), || ());
    while !matches!(lock(&view).fixer, State::On) {
        if let State::Failed(e) = &lock(&view).fixer {
            return println!("falhou: {e}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    eprintln!("abriu em {:.2?}", t.elapsed());
    let m = load_models().unwrap();
    let mut files: Vec<_> = if a[1].ends_with(".wav") { vec![a[1].clone().into()] } else { std::fs::read_dir(&a[1]).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect() };
    files.sort();
    for f in files {
        let b = std::fs::read(&f).unwrap();
        let pcm: Vec<f32> = b[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
        let (mut live, mut take) = (Live::new(&m, "pt", wav::RATE as u32, 0.0, true).unwrap(), Take::new("pt"));
        let (t, mut at) = (Instant::now(), 0);
        for x in pcm.chunks(480) {
            live.push_16k(x);
            take.hear(at, x);
            at += x.len() as u64;
            take.cut(&live.done);
            if a.len() > 2 {
                std::thread::sleep(Duration::from_secs_f64(at as f64 / wav::RATE as f64).saturating_sub(t.elapsed()));
            }
        }
        let end = Instant::now();
        let tiny = live.finish();
        let own = end.elapsed();
        let new = take.finish(tiny.clone(), Duration::from_secs(60), || false);
        let join = |s: &[ditado::live::Sentence]| s.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ");
        println!("{} | {:.1} s | TinyASR {:.0} ms, correção mais {:.0} ms\n  T {}\n  C {}", f.file_stem().unwrap().to_string_lossy(), pcm.len() as f64 / wav::RATE as f64, own.as_secs_f64() * 1e3, (end.elapsed() - own).as_secs_f64() * 1e3, join(&tiny), if new == tiny { "=".into() } else { join(&new) });
    }
}
