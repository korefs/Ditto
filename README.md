<p align="center">
  <img src="assets/icon.png" width="76" height="76" alt="">
</p>

<h1 align="center">Ditto</h1>

<p align="center">
  <strong>Hold <kbd>Left Alt</kbd> to speak. Release to type.</strong><br>
  Offline dictation for Windows, powered by <a href="vendor/tinyasr/README.md">TinyASR</a>.
</p>

<p align="center">
  <img src="docs/media/dictation.gif" width="664" alt="A glowing ring follows the speaker’s voice as TinyASR transcribes “Let’s meet at the station at ten. I’ll bring the camera.”">
</p>

Click into a message, a document, or a code editor. As you speak, **TinyASR** shows your words at the top of the screen. Release the key and Ditto inserts the finished text at your cursor.

The speech model ships inside `Ditto.exe` and runs on your CPU. You can dictate in **English, Portuguese, Spanish, or Italian** without an account, an API key, or an internet connection.

> [!TIP]
> The interface is in Portuguese. For English dictation, open **Início** and choose **Inglês** under **Idioma**. Leave **Microfone** selected as your audio source.

<details>
<summary>Build Ditto from source</summary>

On Windows, install Rust for x64 MSVC, Visual Studio C++ Build Tools, the Windows SDK, Git Bash, and CMake. The [build script](tools/build.sh) looks for CMake in `C:/Program Files/CMake/bin`. Run this command from the project root in Git Bash.

```bash
bash tools/build.sh build --locked --release --bin Ditto
```

Open `target/release/Ditto.exe` to start dictating.

</details>

## Search a recording by word

Which way were we going after the station? Press <kbd>Ctrl</kbd> + <kbd>F</kbd> in Ditto and search for `bridge`. In the sample below, the directions start at **0:14**. Click the timestamp to hear them again.

![Ditto in dark mode with a searchable history, a 42-second waveform, and three timestamped paragraphs from Saturday photo walk](docs/media/transcript.png)

- **Record a conversation.** Choose your microphone, PC audio, or both. When you include PC audio, Ditto saves the transcript to history without typing into another app.
- **Transcribe a file.** Drop in audio or video, or press <kbd>Ctrl</kbd> + <kbd>O</kbd>. For import and playback, put `ffmpeg.exe` beside `Ditto.exe` or on your `PATH`.
- **Keep your notes.** Copy text with or without timestamps, or open the Markdown files in `%USERPROFILE%\Ditados`.

## Eight ways to see your voice

![Eight voice animations reacting to the same spoken phrase. Pulse, Sway, Light, Ribbons, Bars, Drops, Aurora, and Sparks](docs/media/voice-styles.gif)

Try a ring that pulses above your words or ribbons that sweep down from the top of the screen. Open **Configurações → Aparência → Testar animação** to preview each style without using the microphone. Pick a palette or mix your own four colors.

## Optional correction with Cohere Nano and Parakeet

TinyASR always handles live captions. For microphone-only dictation, **Configurações → Correção** lets a second model listen to the audio again before Ditto inserts the final text.

| Model | Best fit | Download |
| --- | --- | ---: |
| **TinyASR** alone | Live dictation with **Sem correção** | Built in |
| **Cohere Nano** | Recommended multilingual second pass | 528 MB |
| **Parakeet PT-BR** | Brazilian Portuguese | 941 MB |
| **Parakeet v3** | NVIDIA’s multilingual model | 740 MB |

Optional models run offline after download. You can also choose a compatible local `.gguf` file under **Outro modelo**.

## License

Ditto is licensed under [GPL-3.0-or-later](LICENSES.md).
