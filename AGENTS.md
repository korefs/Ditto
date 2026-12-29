# Working on Ditto

These instructions apply throughout the repository. Ditto is a native Rust desktop app built with eframe and egui. The Cargo package is `ditto`, the library is `ditado` and the executable is `Ditto`. Keep that casing in commands and packaging.

Read [README.md](README.md) for user-visible behavior and [CONTRIBUTING.md](CONTRIBUTING.md) for platform setup. Check the working tree before editing. Preserve unrelated changes and keep formatting local to the code you touch.

## Where to start

| Task | Files under `src/` |
| --- | --- |
| App shell, history and settings | `main.rs`, `app.rs`, `app/`, `page.rs`, `prefs.rs`, `prefs/`, `design.rs` |
| Shortcut, dictation and text insertion | `hold.rs`, `engine.rs`, `live.rs`, `typist.rs` |
| Voice overlay and animations | `strip.rs`, `ring.rs`, `aura.rs`, `glow.rs`, `light.rs`, `falls.glsl` |
| Recordings, transcripts and imports | `library.rs`, `wav.rs`, `media.rs`, `player.rs` |
| Correction models and first launch | `models.rs`, `fix.rs`, `app/welcome.rs` |
| App updates | `update.rs`, `prefs/updates.rs` |

`src/lib.rs` exposes the platform layer as `win` on every OS. Windows uses `src/win.rs`. Linux and macOS use `src/desktop.rs`. Keep OS-specific calls behind the appropriate conditional compilation guards. Global dictation on Linux requires X11.

## Behavior to preserve

- Keep audio and transcription local. Keep model loading, inference, downloads and file conversion off the UI thread. The UI sends commands to the engine and reads its shared view.
- Preserve Left Alt (Left Option on Mac), quick taps, AltGr and ordinary shortcuts. With preview enabled, insert text once on release. With live typing, respect user edits and focus changes. Keep the overlay from taking focus.
- TinyASR provides live text. If optional correction is missing, fails or times out, retain the original transcript. Offer Cohere Nano at most once per eligible profile. Create `cohere-nano.offered` before opening the modal and download only after acceptance.
- Keep existing `app.ron` keys, including Portuguese keys, and the Markdown history format readable. When changing storage, test loading an older fixture and saving it again.
- Put labels in `src/i18n/labels.rs` and use `t::fmt!` where `i18n` is imported as `t`. Supply `pt-BR`, `en`, `es`, `zh-CN` in that order. Preserve placeholders, the English fallback and the separate dictation setting. Check new Chinese characters against the bundled font subset.
- Keep personal audio, transcripts, screenshots, downloaded models and build outputs out of commits. The tracked models in `models/` are embedded at compile time. Keep changes to `vendor/tinyasr/` intentional and review [license notices](LICENSES.md) when changing third-party material.

## Verification

Run the checks relevant to the edit from the repository root. Add focused regression tests next to the affected Rust module.

| Check | Command |
| --- | --- |
| Windows, in Git Bash | `bash tools/build.sh test --locked --lib --bins` |
| Linux or macOS | `cargo test --locked --lib --bins` |
| Release logic, offline | `python3 .github/scripts/test_release.py` (Python 3.11+, `python` on Windows) |

On Apple silicon, set `TRANSCRIBE_CMAKE_ARGS=-DGGML_NATIVE=OFF` before running Cargo. For documentation-only changes, check links, paths and commands against the working tree. Report the checks you ran, the host platform and any untested behavior.

For scripted UI checks, build with `--features teste` and set `DITADOS_DIR` to a disposable directory. See `src/script.rs` for the `DITADO_ROTEIRO` event format.

- Set `DITADO_MIC` and `DITADO_PC` to synthetic audio files for the enabled sources. The test build can still open real audio devices if a source is unset.
- On Windows, set `DITADO_PAPEL` to a temporary file before enabling `DITADO_DIGITAR`. Inspect the selected scripts in `tests/` first. Some expect `tests/app/Ditto.exe` and local fixtures or interact with desktop settings.

## Releases

Keep asset names in `.github/scripts/package.py` aligned with `src/update.rs`. Preserve platform matching, size and SHA-256 checks and channel separation. Stable must ignore drafts and pre-releases.

Release Please prepares version changes. Nightly builds run only when its version PR merges into `main` or on manual dispatch. Publishing Stable requires a manual workflow run on `main` with the exact version. Use the [release guide](docs/releases.md) for release work. Never trigger a publication as a test.
