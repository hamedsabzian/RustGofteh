<div align="center">

# RustGofteh | راست‌گفته

**Offline voice typing in Persian (Farsi) and English**

On Windows, hold <kbd>Alt</kbd> + <kbd>Win</kbd>, speak, then release to type at the cursor.

**[Download for Windows 10 or 11](https://github.com/hamedsabzian/RustGofteh/releases/latest/download/RustGofteh-Setup.exe)** · [macOS and Linux previews](#downloads) · [فارسی](README.md)

<img src="docs/typing-en.gif" width="810" alt="Illustrated Windows example showing the shortcut and a sample note">

[App screenshot](docs/en.png) · [Releases](https://github.com/hamedsabzian/RustGofteh/releases) · [Report a problem](https://github.com/hamedsabzian/RustGofteh/issues/new)

</div>

## Downloads

Each installer includes the Shenava Rizeh speech model. Dictation runs on your computer without an account or internet connection.

| Platform | Download |
| --- | --- |
| Windows 10 or 11 | [Automatic detection](https://github.com/hamedsabzian/RustGofteh/releases/latest/download/RustGofteh-Setup.exe) or smaller [64-bit](https://github.com/hamedsabzian/RustGofteh/releases/latest/download/RustGofteh-Setup-x64.exe) and [32-bit](https://github.com/hamedsabzian/RustGofteh/releases/latest/download/RustGofteh-Setup-x86.exe) installers |
| macOS 13+ (preview) | [Universal DMG for Apple Silicon and Intel](https://github.com/hamedsabzian/RustGofteh/releases/latest/download/RustGofteh-macOS.dmg) |
| Ubuntu 22.04 and compatible systems (preview) | [amd64 for Intel/AMD](https://github.com/hamedsabzian/RustGofteh/releases/latest/download/RustGofteh-Linux-amd64.deb) or [arm64](https://github.com/hamedsabzian/RustGofteh/releases/latest/download/RustGofteh-Linux-arm64.deb) |

The automatic installer picks the 32-bit or 64-bit build. Windows installers are unsigned. Checksums are available on the [release page](https://github.com/hamedsabzian/RustGofteh/releases/latest).

## Windows

1. Install and launch RustGofteh. Click **English** in the top corner to switch the interface.
2. Choose **English** under **Spoken language** for English dictation. Both settings default to Persian and work independently.
3. Click in a text field, hold **Alt + Win**, speak, then release to type. Press **Esc** while holding to cancel.

![RustGofteh desktop window](docs/en.png)

Sounds are off and clipboard paste is on by default. Updates preserve your preferences. Close the window to keep dictating. Click the blue tray icon to return or select **Quit** to stop. In **Settings**, control live text, sounds, Ctrl+V paste, startup and history retention. If an elevated app blocks input, copy the result from **History**. If nothing is recognized, check microphone access for desktop apps in Windows Settings.

## macOS and Linux

On macOS drag the app into Applications. Grant microphone access and, for automatic paste into other apps, Accessibility permission. The Mac app has an ad hoc signature only. It is not Apple-notarized and macOS may block it. [Apple guidance](https://support.apple.com/en-us/102445)

On Linux open the deb with your software installer. Installing dependencies may require Internet access. Audio uses PulseAudio or a PipeWire PulseAudio server.

Click **English** to change menus and choose your spoken language separately. Click **Start dictation**, speak, then click again. On Mac and X11 press **Ctrl + Shift + Space** once to start and again to stop while the destination stays focused. Choose F8 or F9 instead of Space in Settings. On Wayland use the shortcut inside the window and paste manually with **Ctrl + V**.

By default the transcript stays on your clipboard. History keeps up to 50 items until quit. Live preview, startup and persistent history are Windows-only. For custom models see [Use another model](#use-another-model).

## Change the Windows shortcut

Open **Settings → Dictation shortcut**. Choose one of 11 combinations of two to four modifiers, such as **Ctrl + Win**. Your next dictation uses the new shortcut and the choice is saved. Click **Default** to restore **Alt + Win**. Pick a different combination if Windows or another app already uses it.

![Shortcut settings](docs/settings-en.png)

## Updates

Install v1.2 or newer once using the downloads above. The app then checks GitHub for stable releases daily while running. Use **Check for updates** at the bottom of the window anytime, or disable daily checks in **Settings**. Dictation works offline. Update checks send the app name and version to GitHub without any audio, text or model paths.

Choose **Download update** to fetch the matching package. RustGofteh checks the file size and SHA-256 digest against GitHub's release metadata before opening it. Copy any unsaved history before quitting. Confirm the installer on Windows, quit and drag the replacement app into Applications on Mac, or finish installing the deb through your Linux package installer. Reopen the app afterward. Downloads can remain in your cache. If the updater is unavailable, use the [release page](https://github.com/hamedsabzian/RustGofteh/releases/latest).

## Use another model

Alongside the bundled Shenava Rizeh model, RustGofteh supports compatible models from [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr). Download the [Persian model](https://raw.githubusercontent.com/dkaraush/tinyasr/8bdecc4d2bdd3eb53f3c7961372f8b102ea86dd0/models/fa.tzf.gz) or the [Persian and English model](https://raw.githubusercontent.com/dkaraush/tinyasr/8bdecc4d2bdd3eb53f3c7961372f8b102ea86dd0/models/en-fa.tzf.gz), then select the download directly under **Model → Choose model file**. No extraction is necessary.

Choose a trusted **.tzf** or **.tzf.gz** file for tinyasr (up to 256 MiB uncompressed). The model must support Persian, English or both. ONNX and Whisper models cannot be loaded directly.

The app shows the active file and available languages. A new model takes effect on the next dictation. Keep the file in place because the app remembers its path. If the file becomes unavailable at startup, RustGofteh falls back to Shenava Rizeh. **Restore bundled model** switches back without deleting your file.

![Speech model selection](docs/model-en.png)

## Privacy

Audio is processed locally and never recorded to disk by RustGofteh. History holds the last 50 results until you quit. Optional persistence uses Windows DPAPI under your account. Turn it off to remove the saved history file. Copy and paste can expose text to Windows clipboard history.

## Feedback

If RustGofteh helps you write, consider starring [the project on GitHub](https://github.com/hamedsabzian/RustGofteh).

When [reporting a problem](https://github.com/hamedsabzian/RustGofteh/issues/new), include your RustGofteh version, operating system, spoken language and the app you tried to type into. A short, non-sensitive example is enough. Please leave out personal recordings.

## Credits

RustGofteh is an independent desktop client using **[Shenava Rizeh v1.6 by Reza2kn](https://huggingface.co/Reza2kn/Shenava-Rizeh-v1.6)**, [tinyasr by dkaraush](https://github.com/dkaraush/tinyasr/tree/8bdecc4d2bdd3eb53f3c7961372f8b102ea86dd0) and [Silero VAD](https://github.com/snakers4/silero-vad). See [sources and licenses](THIRD_PARTY.md), [GPL-3.0-or-later](LICENSE) and [build instructions](docs/BUILD.md).
