<p align="center">
  <img src="assets/icon.png" width="76" height="76" alt="">
</p>

<h1 align="center">Ditto</h1>

<p align="center">
  <strong>Hold <kbd>Left Alt</kbd> to speak. Release to type.</strong><br>
  Ultrafast offline dictation
</p>

<p align="center">
  <img src="docs/media/dictation.gif" width="664" alt="A glowing ring follows the speaker’s voice as TinyASR transcribes “Let’s meet at the station at ten. I’ll bring the camera.”">
</p>

Click into a message, a document, or a code editor. Hold **Left Alt** (**Left Option** on Mac) and speak. [TinyASR](vendor/tinyasr/README.md) shows your words at the top of the screen. Release the key and Ditto inserts the finished text at your cursor.

For hands-free dictation, tap **Left Alt** (**Left Option** on Mac) twice quickly, then tap it once more to stop. This shortcut is on by default. You can turn it off in **Settings → Shortcuts → Hands-free dictation**.

Ditto includes a TinyASR language pack for **English, Portuguese, Spanish, and Italian**. Dictation runs on your CPU without an account, an API key, or an internet connection.

### Dictate in another language

Under **Settings → Dictation → Translation**, choose a target language and download its OPUS-MT model. English pairs directly with Portuguese, Spanish and Italian in both directions. Each download covers one direction (70–88 MB, or 238 MB for English to Brazilian Portuguese). Select **Off** to disable translated dictation.

With microphone input only and typing enabled, hold **Left Alt + Left Windows** (Linux X11 **Left Alt + Left Super**, Mac **Left Option + Left Command**) together. Check the language pair in the preview. Release either key to insert the translation at the original window. Left Alt alone still types in the spoken language.

Translation runs locally after optional correction. The preview and history keep the source transcript. If translation fails or times out, Ditto skips insertion. The standard build uses the CPU. Optional CUDA builds can use an NVIDIA GPU and retry on the CPU.

### Choose your transcription model

**TinyASR** is built in and selected by default. On compatible processors, open **Settings → Dictation → Transcription model** to download [Kirinki-Global](https://huggingface.co/FeanorLabs/Kirinki-Global) (133 MB). Once installed, Kirinki handles previews, recordings and file imports locally. It can improve accuracy, but previews arrive in chunks and may be slower, especially on x64. Sentence times are estimated within each chunk. The same four dictation languages are available with either model.

New profiles on Apple silicon get a one-time invitation to use Kirinki. No download starts until you accept. Each profile remembers its choice, and switching back to TinyASR requires no download. If Kirinki cannot transcribe a chunk, Ditto retries it with TinyASR.

With Kirinki selected, **Settings → Dictation → Processing** shows the active processor. **Automatic** compares warmed-up inference on a short synthetic signal and saves the result locally. It keeps the CPU available during setup and switches to acceleration for new recordings if the test is over 5% faster. You can also choose **CPU** or **GPU** directly. TinyASR and the optional correction model stay on the CPU.

- **Windows** uses NVIDIA CUDA when available, with DirectCompute as an alternative on DirectX 11 hardware. **Linux** supports NVIDIA CUDA. Both use the portable Kirinki download and the installed graphics driver.
- **Apple silicon with macOS 15 or later** offers a separate **Core ML** download (135 MB) for GPU and **Neural Engine** processing. Core ML can run parts of the model on the CPU. The portable model remains available for fallback.

**[TinyASR](https://huggingface.co/TelegramMessenger/TinyASR)** · [75 languages](vendor/tinyasr/README.md#models) · [Benchmark](https://dkaraush.github.io/tinyasr/benchmark.html) · [Live Demo](https://dkaraush.github.io/tinyasr/web/)

## Get Ditto

Choose a [stable release](https://github.com/korefs/Ditto/releases/latest) or try a [nightly build](https://github.com/korefs/Ditto/releases) marked **Pre-release**.

| Platform | Download | Getting started |
| --- | --- | --- |
| Windows x64 | `Ditto-windows-x86_64.exe` | Run it from a folder you can write to. |
| Debian / Ubuntu x64 | `Ditto-linux-x86_64.deb` | Run `sudo apt install ./Ditto-linux-x86_64.deb` in the download folder, then launch Ditto from the app menu. |
| Linux x64 | `Ditto-linux-x86_64.tar.gz` | Extract the archive and run `./Ditto` in an X11 session. |
| Mac with Apple silicon (M1 or newer) | `Ditto-macos-aarch64.zip` | Unzip and move Ditto to Applications. |
| Intel Mac | `Ditto-macos-x86_64.zip` | Unzip and move Ditto to Applications. |

On macOS, Ditto checks three permissions before opening. Allow **Microphone** for recording, **Input Monitoring** for Left Option, and **Accessibility** for typing. Use **Open Settings** beside any missing permission. If Ditto is missing from a list, use **Show in Finder** to locate the running app and add it with **+**. When all three checks pass, choose **Open Ditto**.

The macOS bundles are ad hoc signed and have not been notarized by Apple. After replacing a build, macOS may still show the old permission as enabled. If Ditto reports a missing permission, remove the old entry from that list, add the current app and reopen it.

On Linux, use X11 for system-wide dictation. Under native Wayland you can record and import audio, but global shortcuts and typing into other apps are disabled.

The `.deb` installs Ditto system-wide. To update, download the new package and repeat the install command. For in-app updates, use the `.tar.gz` in a writable folder. On Debian and Ubuntu, install `libxkbcommon-x11-0` and `curl` when using the archive.

Ditto follows your system language. The interface supports English, Brazilian Portuguese, Spanish, and Simplified Chinese, with English as the fallback. Change it in **Settings → General → Interface language**. The dictation language has its own selector.

Release builds automatically check GitHub at startup and every six hours. **Settings → General → Updates** lets you switch channels, disable automatic checks, or check now. A verified update takes effect the next time you quit and reopen Ditto. [How releases work](docs/releases.md)

### Running multiple builds

Stable keeps your existing settings and `~/Ditados` history. Nightly uses `~/Ditados Nightly`, and local builds use `~/Ditados Dev`. The **NIGHTLY** and **DEV** badges identify the active build. Each profile remembers its own preferences. Downloaded correction models are shared.

To run builds side by side, keep the executables in separate folders. The first profile to enable shortcuts gets Left Alt (Left Option on Mac) and the global recording shortcut. Pause shortcuts in that profile, then enable them in the other window. The Record button works in either window.

On Windows, versions released before profiles were introduced keep the shortcut until you quit from the tray. If you still use one of those versions, open it first and quit it before enabling shortcuts in Dev.

<details>
<summary>Build Ditto from source</summary>

On Windows, install Rust for x64 MSVC, Visual Studio C++ Build Tools, the Windows SDK, Git Bash, and CMake. The [build script](tools/build.sh) looks for CMake in `C:/Program Files/CMake/bin`. Run this command from the project root in Git Bash.

```bash
bash tools/build.sh build --locked --release --bin Ditto
```

The Windows executable is `target/release/Ditto.exe`.

On Linux and macOS, install Rust, CMake, and a C++ toolchain. On Ubuntu, install the development libraries with `sudo apt install build-essential cmake pkg-config libasound2-dev libx11-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libgl1-mesa-dev`. On macOS, install Xcode Command Line Tools. Build the executable with `cargo build --locked --release --bin Ditto` and run `target/release/Ditto`. Use the packaged macOS app for microphone permissions and automatic updates.

</details>

## Search a recording by word

Which way were we going after the station? Press <kbd>Ctrl</kbd> + <kbd>F</kbd> in Ditto and search for `bridge`. In the sample below, the directions start at **0:14**. Click the timestamp to hear them again.

![Ditto in dark mode with a searchable history, a 42-second waveform, and three timestamped paragraphs from Saturday photo walk](docs/media/transcript.png)

- **Record a conversation.** Record your microphone on any platform. On Windows, you can include system audio or record it on its own. These recordings go to history without typing into another app.
- **Transcribe a file.** Drop in audio or video, or press <kbd>Ctrl</kbd> + <kbd>O</kbd>. For import and playback, install FFmpeg on your `PATH` or put it beside the executable.
- **Keep your notes.** Copy text with or without timestamps, or open the Markdown files in `~/Ditados` (`%USERPROFILE%\Ditados` on Windows).

## Eight ways to see your voice

![Eight voice animations reacting to the same spoken phrase. Pulse, Sway, Light, Ribbons, Bars, Drops, Aurora, and Sparks](docs/media/voice-styles.gif)

Try a ring that pulses above your words or ribbons that sweep down from the top of the screen. Open **Settings → Appearance → Test animation** to preview each style without using the microphone. Pick a palette or mix your own four colors.

## Optional correction with Cohere Nano and Parakeet

On first launch, Ditto offers **Cohere Nano** once on compatible hardware outside Apple silicon. You can install it later in **Settings → Correction**. For microphone-only dictation, a second model can listen to the audio again before Ditto inserts the final text. Your transcription model keeps the live captions running. Changing the transcription model preserves your correction preference.

| Model | Best fit | Download |
| --- | --- | ---: |
| **No correction** | Keep the selected model's transcript | Built in |
| **Cohere Nano** | Recommended multilingual second pass | 528 MB |
| **Parakeet PT-BR** | Brazilian Portuguese | 941 MB |
| **Parakeet v3** | NVIDIA’s multilingual model | 740 MB |

Optional models run offline after download. You can also choose a compatible local `.gguf` file under **Other model**.

## License

Ditto is licensed under [GPL-3.0-or-later](LICENSES.md).
