use std::{env, path::PathBuf, process::Command};

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn main() {
    println!("cargo:rerun-if-env-changed=DITTO_REPOSITORY");
    println!("cargo:rerun-if-env-changed=DITTO_NIGHTLY");
    println!("cargo:rerun-if-changed=assets/icon.png");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let nightly = env::var_os("DITTO_NIGHTLY").is_some();
    let dev = !nightly && env::var_os("DITTO_REPOSITORY").is_none();
    if dev {
        let head = git(&["symbolic-ref", "-q", "HEAD"]);
        for key in ["HEAD", "packed-refs"].into_iter().chain(head.as_deref()) {
            if let Some(path) = git(&["rev-parse", "--git-path", key])
                && std::path::Path::new(&path).is_file()
            {
                println!("cargo:rerun-if-changed={path}");
            }
        }
    }
    let revision = git(&["rev-parse", "--short=7", "HEAD"]).unwrap_or_else(|| "local".into());
    println!("cargo:rustc-env=DITTO_REV={revision}");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut icon = image::open("assets/icon.png").unwrap().to_rgba8();
    if dev || nightly {
        let color = if dev { [255, 146, 42, 255] } else { [171, 105, 255, 255] };
        for (x, y, p) in icon.enumerate_pixels_mut() {
            let d = (x as i32 - 201).pow(2) + (y as i32 - 201).pow(2);
            if d <= 49 * 49 {
                *p = image::Rgba(if d < 40 * 40 { color } else { [22, 22, 24, 255] });
            }
        }
    }
    icon.save(out.join("icon.png")).unwrap();
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        use image::codecs::ico::{IcoEncoder, IcoFrame};
        let ico = out.join("icon.ico");
        let frames: Vec<_> = [16, 24, 32, 48, 64, 128, 256].into_iter().map(|n| {
            let pixels = image::imageops::resize(&icon, n, n, image::imageops::FilterType::Lanczos3);
            IcoFrame::as_png(&pixels, n, n, image::ExtendedColorType::Rgba8).unwrap()
        }).collect();
        IcoEncoder::new(std::fs::File::create(&ico).unwrap()).encode_images(&frames).unwrap();
        let name = if dev { "Ditto Dev" } else if nightly { "Ditto Nightly" } else { "Ditto" };
        winresource::WindowsResource::new()
            .set_icon(if dev || nightly { ico.to_str().unwrap() } else { "assets/icon.ico" })
            .set("ProductName", name)
            .set("FileDescription", name)
            .compile()
            .expect("ícone");
    }
}
