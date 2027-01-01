# RustGofteh

Offline voice typing in Persian and English for Windows 10 and 11. [فارسی](README.md)

**[Download the Windows installer](https://github.com/hamedsabzian/RustGofteh/releases/latest/download/RustGofteh-Setup.exe)**

The installer picks the 32-bit or 64-bit build and includes the model. No account, separate runtime or network connection is needed to dictate. The installer is unsigned. Checksums are available on the [release page](https://github.com/hamedsabzian/RustGofteh/releases/latest).

1. Install and launch RustGofteh. Click **English** in the top corner to switch the interface.
2. Choose **English** under **Spoken language** for English dictation. Both settings default to Persian and work independently.
3. Click in a text field, hold **Alt + Win**, speak, then release to type. Press **Esc** while holding to cancel.

![RustGofteh desktop window](docs/en.png)

Close the window to keep dictating. Click the blue tray icon to return or select **Quit** to stop. In **Settings**, control live text, sounds, Ctrl+V paste, startup and history retention. If an elevated app blocks input, copy the result from **History**. If nothing is recognized, check microphone access for desktop apps in Windows Settings.

## Change the shortcut

Open **Settings → Dictation shortcut**. Choose one of 11 combinations of two to four modifiers, such as **Ctrl + Win**. Your next dictation uses the new shortcut and the choice is saved. Click **Default** to restore **Alt + Win**. Pick a different combination if Windows or another app already uses it.

![Shortcut settings](docs/settings-en.png)

## Use another model

Alongside the bundled Shenava Rizeh model, RustGofteh supports compatible models from [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr). Download the [Persian model](https://raw.githubusercontent.com/dkaraush/tinyasr/8bdecc4d2bdd3eb53f3c7961372f8b102ea86dd0/models/fa.tzf.gz) or the [Persian and English model](https://raw.githubusercontent.com/dkaraush/tinyasr/8bdecc4d2bdd3eb53f3c7961372f8b102ea86dd0/models/en-fa.tzf.gz), then select the download directly under **Model → Choose model file**. No extraction is necessary.

Choose a trusted **.tzf** or **.tzf.gz** file for tinyasr (up to 256 MiB uncompressed). The model must support Persian, English or both. ONNX and Whisper models cannot be loaded directly.

The app shows the active file and available languages. A new model takes effect on the next dictation. Keep the file in place because the app remembers its path. If the file becomes unavailable at startup, RustGofteh falls back to Shenava Rizeh. **Restore bundled model** switches back without deleting your file.

![Speech model selection](docs/model-en.png)

## Privacy

Audio is processed locally and never recorded to disk by RustGofteh. History holds the last 50 results until you quit. Optional persistence uses Windows DPAPI under your account. Turn it off to remove the saved history file. Copy and paste can expose text to Windows clipboard history.

## Credits

RustGofteh is an independent Windows client using **[Shenava Rizeh v1.6 by Reza2kn](https://huggingface.co/Reza2kn/Shenava-Rizeh-v1.6)**, [tinyasr by dkaraush](https://github.com/dkaraush/tinyasr/tree/8bdecc4d2bdd3eb53f3c7961372f8b102ea86dd0) and [Silero VAD](https://github.com/snakers4/silero-vad). See [sources and licenses](THIRD_PARTY.md), [GPL-3.0-or-later](LICENSE) and [build instructions](docs/BUILD.md).
