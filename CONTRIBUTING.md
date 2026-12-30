# Contributing to Ditto

You can help without writing Rust. A short reproduction of a shortcut conflict, a clearer translation or a test on a different microphone can make dictation more reliable for everyone.

Please follow the [Code of Conduct](CODE_OF_CONDUCT.md). If you suspect a privacy or security problem, follow [SECURITY.md](SECURITY.md) before sharing details.

## Report a bug or suggest a change

Search [existing issues](https://github.com/korefs/Ditto/issues) first. If you need to [open an issue](https://github.com/korefs/Ditto/issues/new), tell us what you were trying to do.

For a bug, include the Ditto version and channel, OS, CPU architecture, steps to reproduce, expected result and actual result. On Linux, mention X11 or Wayland. For dictation problems, include the dictation language, audio source and correction model, if any.

Use a harmless sentence such as “Let's meet at the station at ten.” Include what Ditto typed. Crop screenshots to hide your history, other apps and file paths. Never attach someone else's recording without permission.

For a larger change, describe the use case and proposed behavior in an issue first so others can flag platform or accessibility concerns early. Small fixes can go straight to a pull request.

## Build and test locally

Fork [korefs/Ditto](https://github.com/korefs/Ditto), clone your fork and create a branch from `main`. Run the commands below from the repository root with stable Rust. The built-in speech models are already in `models/`. You can test basic dictation without downloading a correction model.

For file import and playback, install FFmpeg on your `PATH`. Optional model downloads use curl.

### Windows x64

Install the Rust MSVC toolchain, Visual Studio Build Tools with **Desktop development with C++**, Git Bash and CMake. The [build wrapper](tools/build.sh) expects CMake at `C:/Program Files/CMake/bin/cmake.exe` and keeps the native build's temporary paths short.

Run in **Git Bash**.

```bash
bash tools/build.sh test --locked --lib --bins
bash tools/build.sh build --locked --release --bin Ditto
```

The executable is `target/release/Ditto.exe`.

### Linux x64

On Debian or Ubuntu, install the native build dependencies used by the [release workflow](.github/workflows/release.yml).

```bash
sudo apt-get update
sudo apt-get install -y build-essential pkg-config cmake libasound2-dev libx11-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libgl1-mesa-dev
```

Use an X11 session to test the global shortcut and text insertion. On native Wayland, you can still test recording and file import.

### macOS on Apple silicon or Intel

Install Xcode Command Line Tools and CMake. On Apple silicon, run `export TRANSCRIBE_CMAKE_ARGS=-DGGML_NATIVE=OFF` in your shell before building, as in the release workflow. Testing dictation may require Microphone, Input Monitoring and Accessibility permissions.

### Commands for Linux and macOS

```bash
cargo test --locked --lib --bins
cargo build --locked --release --bin Ditto
```

The executable is `target/release/Ditto`.

### Optional translation acceleration

The default build runs OPUS-MT on the CPU. For an NVIDIA build, install the CUDA Toolkit with nvcc, set `CUDA_TOOLKIT_ROOT_DIR` to its directory and add `--features translation-cuda` to the build command on Windows or Linux. Keep the matching cuBLAS libraries on the runtime search path. Enable GPU in **Settings → Dictation → Translation**. A GPU may add latency for short messages.

To exercise the six language directions locally, point `DITTO_OPUS_TEST` at the folder containing the downloaded OPUS-MT files. Run `cargo test --locked --lib translate::tests::local_models -- --ignored --nocapture` (replace `cargo` with `bash tools/build.sh` on Windows). No downloads happen during this test.

## Check the behavior you changed

Local Cargo builds, including `--release`, run as **Ditto Dev** and cannot replace themselves through GitHub. Run `bash tools/build.sh run --locked --bin Ditto` in Git Bash on Windows or `cargo run --locked --bin Ditto` on Linux and macOS. The Dev version in Settings includes the Git revision when available. Leave `DITTO_REPOSITORY` and `DITTO_NIGHTLY` unset for development.

For a scripted UI test, build with `--features teste`, set `DITADOS_DIR` to a disposable directory and provide synthetic audio via `DITADO_MIC` and `DITADO_PC`. Test builds disable updates and skip desktop hotkey registration.

| Area | What to try |
| --- | --- |
| Dictation | Focus an empty document. With text preview enabled, hold Left Alt (Left Option on Mac), speak, then release. The final text should appear once at the cursor. Check a quick tap and a normal keyboard shortcut too. |
| History | Search for a word in a sample transcript, reopen the recording and check that its timestamps still work. |
| Correction | Try the built-in recognizer alone and, if available, a local correction model. Check that skipping the first-run download still leaves dictation usable. |
| Translation | Edit [labels.rs](src/i18n/labels.rs) in the order Brazilian Portuguese, English, Spanish, Simplified Chinese. Keep placeholders such as `{key}` intact. Check long labels and Chinese glyphs in the running app. |
| Updates or packaging | Run `python3 .github/scripts/test_release.py` with Python 3.11 or newer (`python` on Windows). The tests simulate GitHub locally. See the [release guide](docs/releases.md). |

The interface and dictation languages are independent. The interface falls back to English. The bundled recognizer supports English, Portuguese, Spanish and Italian.

## Submit a pull request

- Keep the change focused. Add a regression test for a bug when practical.
- Use a [Conventional Commit](https://www.conventionalcommits.org/en/v1.0.0/) title such as `fix: keep Alt+Tab from starting dictation`. Release Please uses commit messages on `main` to prepare the next version.
- Explain what changed, link any relevant issue and list the commands and platforms you tested. For visual changes, a cropped screenshot with sample data helps reviewers.
- Leave version bumps and changelog generation to Release Please. Stable publication is a separate manual step.

Ditto uses [GPL-3.0-or-later](LICENSES.md). If you add a third-party asset, model or dependency, include its source and license and update the notices where appropriate.
