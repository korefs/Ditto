"""Package the native build. Asset names are shared with src/update.rs."""
import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import tarfile
import tempfile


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


def deb_version(version, channel, tag):
    if channel == "nightly":
        return f"{version}~nightly.{tag.removeprefix('nightly-')}"
    return version


def linux_deb(binary, output, version):
    with tempfile.TemporaryDirectory() as tmp:
        # dpkg-shlibdeps reads debian/control relative to its working directory.
        root = Path(tmp) / "debian/ditto"
        (root / "DEBIAN").mkdir(parents=True)
        (root.parent / "control").touch()
        for source, dest in [
            (binary, "usr/bin/ditto"),
            ("assets/icon.png", "usr/share/icons/hicolor/256x256/apps/ditto.png"),
            ("LICENSES.md", "usr/share/doc/ditto/copyright"),
            ("assets/NotoSansSC-OFL.txt", "usr/share/doc/ditto/NotoSansSC-OFL.txt"),
        ]:
            path = root / dest
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, path)
            path.chmod(0o755 if source == binary else 0o644)

        desktop = root / "usr/share/applications/ditto-ditado.desktop"
        desktop.parent.mkdir(parents=True)
        desktop.write_text("""[Desktop Entry]
Type=Application
Name=Ditto
Comment=Ultrafast offline dictation
Exec=/usr/bin/ditto
Icon=ditto
Terminal=false
Categories=Utility;Accessibility;
""", encoding="utf-8")
        run("desktop-file-validate", desktop)

        # ELF metadata covers linked libraries. The window stack also loads libraries at runtime.
        deps = subprocess.check_output(
            ["dpkg-shlibdeps", "-O", "-edebian/ditto/usr/bin/ditto"], cwd=tmp, text=True
        ).strip().removeprefix("shlibs:Depends=")
        (root / "DEBIAN/control").write_text(f"""Package: ditto
Version: {version}
Architecture: amd64
Section: sound
Priority: optional
Maintainer: Ditto maintainers <korefs@users.noreply.github.com>
Homepage: https://github.com/korefs/Ditto
Depends: {deps}, libx11-6, libxkbcommon-x11-0, libxi6, libxcursor1, libxrandr2, libgl1, libegl1, libwayland-client0
Recommends: curl, ffmpeg, xdg-utils
Description: Ultrafast offline dictation
 Transcribe speech locally and insert text at the cursor on X11.
""", encoding="utf-8")
        run("dpkg-deb", "--root-owner-group", "-Zxz", "-z3", "--build", root, output)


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
        linux_deb(binary, out.with_suffix(".deb"), deb_version(version, os.environ["CHANNEL"], os.environ["TAG"]))


if __name__ == "__main__":
    main()
