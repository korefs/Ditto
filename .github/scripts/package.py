"""Package the native build. Asset names are shared with src/update.rs."""
import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import tarfile


def run(*args):
    subprocess.run(args, check=True)


def mac_bundle(binary, output, version):
    # Updating replaces this entire bundle to keep the signature intact.
    app = Path("target/Ditto.app")
    contents = app / "Contents"
    for subdir in ("MacOS", "Resources"):
        (contents / subdir).mkdir(exist_ok=True, parents=True)
    shutil.copy2(binary, contents / "MacOS/Ditto")
    for source in ("LICENSES.md", "assets/NotoSansSC-OFL.txt"):
        shutil.copy2(source, contents / "Resources")
    icons = Path("target/Ditto.iconset")
    icons.mkdir(exist_ok=True)
    for size in (16, 32, 128, 256, 512):
        for scale, suffix in ((1, ""), (2, "@2x")):
            px = str(size * scale)
            run("sips", "-z", px, px, "assets/icon.png", "--out", icons / f"icon_{size}x{size}{suffix}.png")
    run("iconutil", "-c", "icns", icons, "-o", contents / "Resources/Ditto.icns")
    prompts = {
        "en": "Ditto uses the microphone to transcribe your speech on this Mac.",
        "es": "Ditto usa el micrófono para transcribir tu voz en este Mac.",
        "pt-BR": "O Ditto usa o microfone para transcrever sua fala neste Mac.",
        "zh-Hans": "Ditto 使用麦克风在本机转写你的语音。",
    }
    for lang, prompt in prompts.items():
        folder = contents / "Resources" / f"{lang}.lproj"
        folder.mkdir(exist_ok=True)
        (folder / "InfoPlist.strings").write_text(f'"NSMicrophoneUsageDescription" = "{prompt}";\n', encoding="utf-8")
    plist = dict(CFBundleIdentifier="com.korefs.ditto", CFBundleName="Ditto", CFBundleExecutable="Ditto",
                 CFBundlePackageType="APPL", CFBundleShortVersionString=version, CFBundleIconFile="Ditto",
                 CFBundleVersion=os.environ["GITHUB_RUN_NUMBER"], CFBundleDevelopmentRegion="en",
                 NSMicrophoneUsageDescription=prompts["en"], NSHighResolutionCapable=True)
    (contents / "Info.plist").write_bytes(plistlib.dumps(plist))
    run("codesign", "--force", "--sign", "-", app)
    run("codesign", "--verify", "--strict", app)
    run("ditto", "-c", "-k", "--keepParent", app, output)


def main():
    platform = os.environ["PLATFORM"]
    host = subprocess.check_output(["rustc", "-vV"], text=True).split("host: ")[1].splitlines()[0]
    target = {"windows-x86_64": "x86_64-pc-windows-msvc", "linux-x86_64": "x86_64-unknown-linux-gnu",
              "macos-x86_64": "x86_64-apple-darwin", "macos-aarch64": "aarch64-apple-darwin"}[platform]
    if host != target:
        raise SystemExit(f"Expected {target}, got {host}")
    package = json.loads(subprocess.check_output(["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"]))
    version = next(p["version"] for p in package["packages"] if p["name"] == "ditto")
    if os.environ["CHANNEL"] == "stable" and os.environ["TAG"] != f"v{version}":
        raise SystemExit("The compiled version does not match the stable release")
    dist = Path(os.environ.get("DITTO_DIST", "dist"))
    dist.mkdir(exist_ok=True, parents=True)
    binary = Path("target/release/Ditto")
    out = dist / f"Ditto-{platform}"
    if platform.startswith("macos-"):
        mac_bundle(binary, out.with_suffix(".zip"), version)
    elif platform.startswith("windows-"):
        shutil.copy2(binary.with_suffix(".exe"), out.with_suffix(".exe"))
    else:
        shutil.copy2(binary, out)
        with tarfile.open(out.with_suffix(".tar.gz"), "w:gz") as archive:
            for source in (binary, Path("LICENSES.md"), Path("assets/NotoSansSC-OFL.txt")):
                archive.add(source, arcname=source.name)


if __name__ == "__main__":
    main()
