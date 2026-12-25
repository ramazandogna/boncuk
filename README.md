<p align="center"><img src="design/icon/boncuk.svg" width="112" alt="A cobalt glass eye bead on a red cord"></p>
<h1 align="center">Boncuk</h1>
<p align="center">A small screen and voice recorder that hangs from your Mac's notch.</p>
<p align="center"><a href="README.tr.md">Türkçe</a> · <a href="docs/features.md">Features</a> · <a href="docs/architecture.md">Architecture</a> · <a href="docs/design.md">Design</a> · <a href="docs/roadmap.md">Roadmap</a> · <a href="CONTRIBUTING.md">Contributing</a></p>

> **Status: the app works, but it is not released.** There is no signed download yet. You can [build it yourself](CONTRIBUTING.md#build-and-run) or open the prototype. The [roadmap](docs/roadmap.md) says what has been tried and what has not.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="design/screens/dark/desktop.webp">
  <img src="design/screens/light/desktop.webp" alt="The bead hanging from the notch with its panel open and a round camera in the corner">
</picture>

## Why

In Turkey, a *nazar boncuğu* is a glass eye that hangs in the place you treasure most and takes the bad look on itself. This one hangs from the notch and watches your screen when you ask it to.

Most recorders are either a full editing suite or a bare button. Boncuk does the part in between:

- **You said a sentence wrong.** Select it and say it again, or throw it away. No editor needed.
- **You need your face and a picture on screen.** Drag them, resize them, snap them to a grid, and switch them on and off while recording.
- **The file is too big to send.** Shrink it and keep it looking the same.

## What it does

| | |
|---|---|
| **Screen** | Whole screen, one window or an area, at 30, 60 or 120 frames a second. Pause and resume. |
| **Sound** | Microphone and Mac sound, switched while recording. Noise removal in five steps, level set for YouTube or narration. |
| **Fix mistakes** | Record over, say again, cut, undo. The original take is never changed. |
| **Camera and picture** | Four camera shapes, resizing with a locked ratio, nine positions, grid and magnet. |
| **Player** | Video, sound and pictures. Double-click for full screen, speed, number keys to jump, on-device captions. |
| **Shrink** | Smaller files checked against the original before they are saved. |
| **Render** | Drop a video or a sound, say how small it should be, and choose the resolution, H.265 or H.264, frames and sound if you like. |
| **Private** | No account, no server, no tracking. Recordings stay on your Mac. |

The full list, with the exact behaviour of each one, is in [docs/features.md](docs/features.md).

## Screens

| Ready | Confirm | Recording |
|---|---|---|
| ![Screen tab](design/screens/light/screen.webp) | ![Confirm before recording](design/screens/light/confirm.webp) | ![Recording bar](design/screens/light/recording.webp) |
| **Fix a mistake** | **Library** | **Camera** |
| ![A selected part of a voice recording](design/screens/light/voice-select.webp) | ![Library](design/screens/light/library.webp) | ![Camera with grid](design/screens/light/camera.webp) |

![Player with the shrink options open](design/screens/light/player.webp)

Every screen, in light and dark, is in [design/screens](design/screens).

## Try the prototype

The prototype is one HTML file with no dependencies. It draws the interface and plays the sounds; it does not record anything.

```bash
git clone https://github.com/ramazandogna/boncuk.git
open boncuk/design/prototype/index.html
```

The browser keeps some ⌘ shortcuts for itself. In the prototype, use ⌃ instead of ⌘.

## Shortcuts

| Keys | Action |
|---|---|
| ⌘R · ⌘P | Start or stop · pause |
| ⌘M ⌘S ⌘K ⌘G | Microphone, Mac sound, camera, picture |
| ⌘J | Ten seconds back in a voice recording |
| ⌃⌥B · ⌃⌥R · ⌃⌥V | Open Boncuk · start or stop · clipboard, from any app |
| Space · ⌃⌘F | Play · full screen |

The keys can be changed in the settings.

## Built with

Rust and [Tauri 2](https://tauri.app) for the app, plain HTML, CSS and TypeScript for the panel, and macOS's own frameworks for capture, encoding and captions. The reasons are in [docs/architecture.md](docs/architecture.md). Windows comes after the Mac version is solid.

## Contributing

Code, translations, testing on Macs without a notch, and sharp opinions about the design are all welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md).

## Credits

Made by [Ramazan Doğan](https://ramazandogna.com). [MIT licence](LICENSE).
