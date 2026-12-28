<p align="center"><img src="design/icon/boncuk.svg" width="112" alt="A cobalt glass eye bead on a red cord"></p>
<h1 align="center">Boncuk</h1>
<p align="center">A small, free and open-source screen and voice recorder that hangs from the top of your screen. For Mac and Windows.</p>
<p align="center"><b><a href="https://boncuk.ramazandogna.com">Download</a></b> · <a href="CHANGELOG.md">What is in each version</a> · <a href="https://boncuk.ramazandogna.com/stats/">Numbers</a> · <a href="README.tr.md">Türkçe</a></p>

<p align="center"><a href="https://boncuk.ramazandogna.com/assets/boncuk-intro-av1-1080-D_0HyWOb.mp4"><img src="design/film/preview.webp" width="800" alt="Watch the film about Boncuk, 1 minute 16 seconds"></a><br>
<sub><b><a href="https://boncuk.ramazandogna.com/assets/boncuk-intro-av1-1080-D_0HyWOb.mp4">Watch the film with sound</a></b>, 76 seconds · <a href="design/film/boncuk-intro-en.mp4">H.264, for older devices</a></sub></p>

In Turkey, a *nazar boncuğu* is a glass eye that hangs in the place you treasure most and takes the bad look on itself. This one hangs from the notch, or from the top of a screen without one, and watches your screen when you ask it to.

- **You said a sentence wrong.** Select it and say it again. No editor needed.
- **The file is too big to send.** Name a size and it gets there.
- **You copied something an hour ago.** One key brings it back.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="design/screens/desktop-en-dark.webp">
  <img src="design/screens/desktop-en-light.webp" alt="The bead hanging from the notch with its panel open">
</picture>

## Install

Download it from [boncuk.ramazandogna.com](https://boncuk.ramazandogna.com). This version is not registered with Apple or Microsoft yet, so both systems stop the first start. You allow it once.

**Mac** (macOS 14 or later, Apple silicon and Intel in one file)
1. Open the `.dmg` and drag Boncuk into Applications.
2. Open it and press Done. In System Settings, Privacy & Security, choose **Open Anyway**.

**Windows** (10 or 11, 64-bit)
1. Open the `setup.exe`. If Windows says that it does not know it, choose **More info**, then **Run anyway**.
2. Press Next until it is done. It needs no administrator.

You can also [build it yourself](CONTRIBUTING.md#build-and-run).

## What it does

| | |
|---|---|
| **Screen** | Whole screen, one window or an area, at 30, 60 or 120 frames a second. Pause, resume, ten seconds back. |
| **Voice** | Say one part again, record over, cut, undo. The original take is never changed. Noise removal, level for YouTube or narration. |
| **Camera and picture** | Four camera shapes, nine positions, grid and magnet, switched while recording. |
| **Render** | Drop a video or a sound, say how small it should be, or choose resolution, H.265 or H.264, frames and sound. |
| **Queue** | Recordings and renders are prepared one after the other while you go on. Stop one, take it out, or drag it to the front. |
| **Shrink** | Smaller copies, compared with the original before they are saved. |
| **Clipboard** | Text, pictures and files that you copied, one key away in any app. Enter pastes. |
| **Player** | Speed, number keys to jump, full screen, captions made on the Mac (macOS 26). |
| **Private** | No account, and recordings stay on your computer. Once a day Boncuk is counted without your name: version, system, country. [Everyone sees the numbers](https://boncuk.ramazandogna.com/stats/). [Privacy and security](https://boncuk.ramazandogna.com/privacy/). |
| **Up to date** | A new version installs itself while you are not using Boncuk. You can turn that off too. |

The exact behaviour of each one is in [docs/features.md](docs/features.md).

| Ready | Confirm | Render |
|---|---|---|
| ![Screen tab](design/screens/screen-en-light.webp) | ![Confirm before recording](design/screens/confirm-en-light.webp) | ![A video about to be rendered to 10 MB](design/screens/render-en-light.webp) |
| **Say it again** | **Library** | **First start** |
| ![A selected part of a voice recording](design/screens/voice-en-light.webp) | ![Library](design/screens/library-en-light.webp) | ![Choosing a language](design/screens/language-en-light.webp) |

![Clipboard history](design/screens/clips-en-light.webp)

## Shortcuts

| Keys | Action |
|---|---|
| ⌃⌥B · ⌃⌥R · ⌘⇧V | Open Boncuk · start or stop · clipboard, from any app |
| ⌘1 … ⌘5 | Screen, voice, library, render, clipboard |
| ⌘R · ⌘P · ⌘J | Start or stop · pause · ten seconds back |
| ⌘M ⌘S ⌘K ⌘G | Microphone, computer sound, camera, picture |

On Windows it is Ctrl in place of ⌘, and Ctrl+Alt in place of ⌃⌥. The keys can be changed in the settings.

## On Windows

The bead, the panel, the player and the files are the same. These parts differ, because Windows offers no equal:

- There are no captions yet.
- With the camera or a picture on, a recorded window has to stay in front. What covers it is recorded too.
- The sound of the computer includes the small sounds of Boncuk, unless you turn them off.
- The panes are solid instead of glass.

## Built with

Rust and [Tauri 2](https://tauri.app), plain TypeScript for the panel, and the system's own parts for capture and encoding: ScreenCaptureKit and VideoToolbox on the Mac, Windows.Graphics.Capture and Media Foundation on Windows. The reasons are in [docs/architecture.md](docs/architecture.md), the look in [docs/design.md](docs/design.md), and what has and has not been tried in the [roadmap](docs/roadmap.md).

## Contributing

Something odd? Open an issue and say which computer, which system and which Boncuk version. Code, translations and tests on Windows, on Intel Macs or on Macs without a notch are welcome: [CONTRIBUTING.md](CONTRIBUTING.md).

Made by [Ramazan Doğan](https://ramazandogna.com). [MIT licence](LICENSE).
