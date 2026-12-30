use std::{env, path::PathBuf, process::Command};

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn kirinki() {
    const DIR: &str = "vendor/kirinki";
    println!("cargo:rerun-if-changed={DIR}");
    let mut cpp = cc::Build::new();
    cpp.cpp(true).std("c++20").opt_level(3).warnings(false)
        .include(format!("{DIR}/include")).include(format!("{DIR}/src"))
        .file(format!("{DIR}/bridge.cpp"))
        .file(format!("{DIR}/gpu.cpp"));
    for unit in ["global_runner", "kbin_loader", "language", "lut_gemm", "mel_frontend",
                 "nn_ops", "overlap_stitcher", "thread_pool", "tokenizer"] {
        cpp.file(format!("{DIR}/src/{unit}.cpp"));
    }
    let msvc = cpp.get_compiler().is_like_msvc();
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        cpp.file(format!("{DIR}/direct_compute.cpp"));
        println!("cargo:rustc-link-lib=d3d11");
        println!("cargo:rustc-link-lib=d3dcompiler");
    }
    if msvc {
        cpp.flag("/utf-8").flag("/EHsc");
    }
    // fix::able checks these features before the correction worker starts.
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") {
        cpp.define("DITTO_AVX2", None);
        if msvc {
            cpp.flag("/arch:AVX2");
        } else {
            cpp.flag("-mavx2").flag("-mfma");
        }
    } else if env::var("TARGET").as_deref() == Ok("aarch64-apple-darwin") {
        cpp.flag("-march=armv8.2-a+fp16+dotprod");
        coreml();
    }
    cpp.compile("kirinki");
    if env::var("TARGET").as_deref() == Ok("x86_64-apple-darwin") {
        // Rust links with -nodefaultlibs. Kirinki's __builtin_cpu_supports
        // needs the x86 CPU detection helpers from Apple's compiler-rt.
        let runtime = xcrun(&["clang", "-arch", "x86_64", "-print-file-name=libclang_rt.osx.a"]);
        assert!(runtime.is_file(), "Clang runtime not found: {}", runtime.display());
        println!("cargo:rustc-link-search=native={}", runtime.parent().unwrap().display());
        println!("cargo:rustc-link-lib=static:-bundle=clang_rt.osx");
    }
}

fn xcrun(args: &[&str]) -> PathBuf {
    let out = Command::new("xcrun").args(args).output().expect("xcrun");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    PathBuf::from(String::from_utf8(out.stdout).unwrap().trim())
}

fn coreml() {
    let sdk = xcrun(&["--sdk", "macosx", "--show-sdk-path"]);
    let swift = xcrun(&["--find", "swiftc"]);
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut cmd = Command::new(&swift);
    cmd.args(["-sdk"]).arg(&sdk)
        .args(["-target", "arm64-apple-macosx11.0", "-parse-as-library", "-O",
               "-whole-module-optimization", "-emit-library", "-static", "-module-name", "DittoKirinki"]);
    for file in std::fs::read_dir("vendor/kirinki/apple").unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|s| s == "swift") {
            cmd.arg(path);
        }
    }
    assert!(cmd.arg("-o").arg(out.join("libDittoKirinki.a")).status().unwrap().success());
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-search=native={}/usr/lib/swift", sdk.display());
    println!("cargo:rustc-link-search=native={}/lib/swift/macosx", swift.parent().unwrap().parent().unwrap().display());
    println!("cargo:rustc-link-lib=static=DittoKirinki");
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    for framework in ["CoreML", "Foundation", "Accelerate", "NaturalLanguage", "CryptoKit"] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}

fn main() {
    kirinki();
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/permissions.m");
        cc::Build::new().file("src/permissions.m").flag("-fblocks").compile("permissions");
        println!("cargo:rustc-link-lib=framework=AVFoundation");
        println!("cargo:rustc-link-lib=framework=ApplicationServices");
    }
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
