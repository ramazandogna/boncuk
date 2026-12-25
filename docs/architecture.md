# Architecture

Status: planned. Nothing here is implemented yet. The [measurements](#measurements) are real.

## Choices

| Job | Choice | Why |
|---|---|---|
| App shell | Rust, Tauri 2 | Small app, one language for the core, the same panel on Windows later |
| Bead | AppKit layer through `objc2` | Always visible, so it must cost nothing at rest. The web view loads only when the panel opens |
| Panel | HTML, CSS, TypeScript, no framework | A few small views; the prototype already is this |
| Screen and Mac sound | ScreenCaptureKit | Apple's supported way; can leave our own windows out of the picture |
| Microphone | `cpal` | macOS and Windows |
| Video encoding | VideoToolbox through AVFoundation | Hardware speed, no bundled encoder |
| Noise removal | `nnnoiseless` | Pure Rust, offline. The five steps are mix ratios between raw and cleaned sound |
| Loudness | `ebur128` and a limiter | The standard measurement |
| Captions | macOS Speech | On the device, no model to download with the app |
| Updates | Tauri updater | Signed with the project's own key |

**No ffmpeg.** It would add tens of megabytes and licence questions for formats Boncuk does not need. The price is no mkv or webm.

## Shape

```mermaid
flowchart LR
  Bead[Bead, AppKit] --> Core
  Panel[Panel, web view] <-->|commands and events| Core[Core, Rust]
  Core --> Capture[Capture: screen, sound, mic]
  Core --> Overlay[Camera and picture windows]
  Overlay -. seen by .-> Capture
  Capture --> Disk[(Recording on disk)]
  Core --> Take[Take: list of parts]
  Take --> Disk
  Disk --> Export[Export: noise, level, shrink]
```

Planned folders:

```
crates/core/       recording state, takes, retention, settings. No platform code, fully tested
crates/mac/        ScreenCaptureKit, AVFoundation, AppKit
src-tauri/         app shell: windows, shortcuts, updates
ui/                panel, player, settings
design/            prototype, screens, icon, sounds
```

## Rules

1. **The original is never changed.** A take is a list of parts pointing into raw audio. Record over, cut and undo only change the list. Filters run on export.
2. **Write to disk as you go.** Video is written in fragments, audio in chunks. A crash loses seconds, not the recording.
3. **One state machine.** `idle → confirming → recording ⇄ paused → finishing → idle`. The panel, the bead and the shortcuts all read it. No view keeps its own copy.
4. **Our windows stay out.** The capture filter excludes the app and lists the camera and picture windows as exceptions.
5. **The start sound ends before the microphone opens.**
6. **Nothing runs at rest.** No timers, no render loop, no polling. Target: 0% CPU with the panel closed.
7. **The network is used for two things:** the daily update check and the announcements file.
8. **Deleting means the Trash.**

## Shrink, step by step

1. Read the resolution, frame rate, colour and bit rate.
2. Encode short samples from the busiest parts of the video at a starting quality.
3. Compare each sample with the original (SSIM). Target: 0.995 for "looks the same", 0.99 for "very close".
4. Raise the quality until the worst sample passes, then encode the whole file. Sound is copied, not encoded again.
5. If the result is not at least 10% smaller, keep the original and say so.

## Measurements

Taken on 25 December 2026 on an M2 Pro, macOS 27.2.

**HEVC encoding speed** at 120 frames a second, including decoding the test file:

| Size | Frames a second | Enough for 120? |
|---|---|---|
| 3456 × 2234 | 91 | No |
| 2560 × 1654 | 150 | Yes |

This is why 120 is limited to 2560 pixels wide. The limit should be tested again on each chip.

**Shrinking** a 12-second synthetic screen recording, 2360 × 1520, 12.0 MB:

| Level | Size | SSIM | Time |
|---|---|---|---|
| Quality 65 | 3.9 MB | 0.996 | 6.4 s |
| Quality 50 | 2.4 MB | 0.992 | 6.4 s |
| Scaled to 75%, 30 frames | 0.9 MB | 0.988 | 2.1 s |

One synthetic clip is not proof for every video. Real recordings with a camera will shrink less. Software x265 gave 3.0 MB at 0.994, about the same trade, so the hardware encoder is good enough.

**Also checked:** notch size, the macOS glass view, the ⌃⌥B and ⌃⌥R global shortcuts, and Turkish, English and Japanese in the list of supported dictation languages.

## Open risks

| Risk | What we do |
|---|---|
| The capture filter with exceptions compiles but has not been run | First task on the roadmap. If it fails, the camera and picture are drawn into the video instead |
| Without an Apple Developer ID, macOS may forget the screen recording permission after each update | Sign releases before the first public version |
| The official Homebrew cask list does not accept apps that fail Gatekeeper | Same answer: signed and notarised releases |
| Caption accuracy in Turkish is not measured | Test with real recordings before promising it |
