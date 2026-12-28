# Architecture

Status: being built, in the order of the [roadmap](roadmap.md). The hard part is [proven](#proven-by-experiment).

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
| Updates | Tauri updater | Signed with the project's own key. The archive holds an app with the same signing requirement, so permissions stay |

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

Folders:

```
crates/core/       recording state, takes, retention, settings. No platform code, fully tested
crates/mac/        ScreenCaptureKit, AVFoundation, AppKit
crates/win/        Windows.Graphics.Capture, Media Foundation, layered windows
src-tauri/         app shell: windows, shortcuts, what happens when
ui/                panel, player, settings
design/            prototype, screens, icon, sounds
scripts/           trying the real app without a person at the mouse
```


## Windows

Status: `.github/workflows/windows.yml` runs it on GitHub's Windows machine. There the installed app records and finishes a video, and all tests pass (27 December 2026). **No real PC was tried yet.**

`crates/win` has the names and functions of `crates/mac`, so `src-tauri` is one app for both: `main.rs` calls the right one `boncuk_host`. What both share is in `crates/core`: the physics of the cord, the session on disk, the choices of a render, the microphone.

| Job | On Windows | What is different |
|---|---|---|
| Bead, camera, tools | Layered windows, drawn by `resvg` | Drawn by the processor, and only when something moves |
| Panel | WebView2 | No glass that follows round corners, so the panes are nearly solid |
| Screen | Windows.Graphics.Capture of a display or a window | With the camera or the picture on, a recorded window is what is on the screen in its place, and what covers it is recorded too |
| Our windows stay out | `WDA_EXCLUDEFROMCAPTURE`, checked again every second | Needs Windows 10 version 2004. While recording, other recorders do not see Boncuk either |
| Computer sound | WASAPI loopback through `cpal` | Boncuk's own sounds are not left out |
| Encoding | Media Foundation, H.264 | H.265 only for renders, and only where the graphics chip writes it. AAC at 96, 128 or 192 kbps |
| Raw file | `picture.mp4` in fragments | The same promise as the `.mov` on the Mac: a crash costs only the last fragment |
| Small pictures | JPEG | Windows cannot write HEIC everywhere |
| Captions | None | Windows has no speech recognition that we can count on offline |
| Default player | Opens Settings | Only the person can choose it |
| Mark on our files | A second NTFS stream | Lost on a FAT disk, and then the file is never cleaned up |
| Installer | NSIS, for one person, no administrator | Not signed by a certificate, so SmartScreen warns |

## Rules

1. **The original is never changed.** A take is a list of parts pointing into raw audio. Record over, cut and undo only change the list. Filters run on export.
2. **Write to disk as you go.** Video is written in fragments, audio in chunks. A crash loses seconds, not the recording.
3. **One state machine.** `idle → confirming → starting → recording ⇄ paused → finishing → idle`. The panel, the bead and the shortcuts all read it. No view keeps its own copy.
4. **Our windows stay out.** The capture filter excludes the app and lists the camera and picture windows as exceptions. A window opened later is out until the filter is updated, so a mistake hides a window and never leaks one.
5. **The start sound ends before the microphone opens.**
6. **Nothing runs at rest.** No render loop, and no polling with two exceptions that people can turn off. Target: 0% CPU with the panel closed.
   - The breeze is one timer that fires after 50 to 180 seconds, with a wide tolerance. It draws for a moment and stops.
   - The clipboard history looks at the change count once a second, because macOS tells nobody when something is copied. It is off by default. Measured on the same Mac over 30 seconds: 0.0075% of one core.
   - New pictures of the screen are told by macOS (FSEvents on one folder). Spotlight knows them too, but on this Mac it had not seen a new file after two minutes.
   - The gaze is not a timer. It reacts to pointer events, and costs nothing while the pointer rests.
7. **The network is used for three things:** the update, the announcements file and one mark a day for counting (`src-tauri/src/count.rs`). The mark has the version, the system, the country and the days since the last one. The days let the site tell a new person and a new month without giving anyone a number. On the Mac the country comes from the time zone, because many people keep the region of another country.
   - Which app is in front comes from the system as well: `NSWorkspace` on the Mac, `SetWinEventHook` for the window in front on Windows. Nothing asks for it.
8. **Deleting means the Trash.** Clips of the clipboard history are the exception: they are deleted.
9. **A drag starts in the page and belongs to macOS.** WebKit cannot drag files out, so the page asks and `crates/mac/src/drag.rs` starts the session. When the button was let go in between, macOS gives no session although its header promises one; that case is allowed for.
10. **A start can be taken back.** Choosing on the screen and the countdown happen in `starting`. Each start has a number, so a countdown that was cancelled cannot start a newer recording.

11. **A window that takes clicks must not outlive its reason.** The shade of the picker says that it wants clicks, because macOS gives a click on a clear place to the app below, and the area that is drawn is a clear place. So the shade leaves the screen when the picker is dropped, not only when it is answered.

One private call is used: `CGSSetConnectionProperty`, so that the cursor can change over the bead while another app is in front. It is looked up when it runs. If macOS drops it, only the cursor stays as it was.

## Proven by experiment

Run on 25 December 2026 on the same Mac, built-in display, 3456 × 2234 at 60 frames, with [capture-proof](../experiments/capture-proof). The files were read back with AVFoundation, checking the colour at the place of each window.

| Question | What was done | Result |
|---|---|---|
| Panel out, camera in | `excludingApplications` with `exceptingWindows`, one recording with the filter and one without | With it the panel is never in the picture and the camera always is. Without it both are |
| Windows opened while recording | A second panel and the picture window at 4 s, `updateContentFilter` at 5 s | The panel stays out. The picture appears after the update |
| Separate sound | A 1 kHz tone from another process, microphone through `cpal` | Two tracks. When nothing plays the Mac's track is digital silence while the microphone still has the room |
| Crash | `kill -9` about 9 s into a recording, twice | Both files open and decode completely. At most the last second is lost |

What this taught us:

- Set the capture colour space to sRGB. The default is the display's own space, which the file then labels as BT.709, and every colour shifts.
- An ad-hoc signature with an explicit requirement on the bundle identifier keeps the permissions after a rebuild. This is for local builds only.
- Not tried yet: a crash while the screen is completely still, and other Macs.

## The app, tried as a whole

Run on 25 December 2026 on the same Mac with `scripts/trial.sh`. It presses the real buttons in the real app, but it is not a hand on a mouse.

| What | Result |
|---|---|
| Record with a pause of 1.5 s | The pause is not in the length. 3456 × 2234, decodes to the end, copied as a file, raw session in the Trash |
| Whole screen, window, area; 30, 60 and 120 | All made a file that opens. 120 is written at 2560 × 1654 |
| `kill -9` while recording the screen and while speaking | Both came back at the next start. The screen recording lost less than a second |
| Focus | The app in front stays in front when Boncuk starts, when the panel opens and while it records |
| At rest, panel closed | 0 s of CPU time in over 15 s |

What this taught us:

- Tauri tells windows apart by their address. A window made in the moment another one closes can get the same address and is thrown away in its place, so we wait 60 ms before making one.
- Ask AVFoundation for little-endian samples. An AIFF file otherwise keeps its own order and turns into noise.
- Ask ScreenCaptureKit for all windows, not only those on the screen. With the bead put away Boncuk shows nothing when a recording starts, and an app that shows nothing is missing from the short list, so it cannot be left out of the picture.
- Commands of the pages run on threads that drive the network. Waiting for the network there is a panic, so looking for an update has a thread of its own.
- A view under a web view hears of every arrow and every ⌘ key first, through `performKeyEquivalent`. When it says that it took them, the page never gets them. Trying the pages with keys made in JavaScript does not show this; `trial.sh do "key 125 down"` sends real ones through the window.
- When a window of ours closes, macOS gives the keys to another window of ours that can have them. The bead must refuse them, or the app in front stays without a keyboard.
- macOS asks again, from time to time, whether an app may record the screen without the system's own window picker. That question is not ours and cannot be turned off.

Run on 26 December 2026, the same way:

| What | Result |
|---|---|
| An area drawn with the mouse | Before, the click went to the app below and nothing could be drawn. Now 640 × 360 points give a file of 1280 × 720 |
| The same area of 1600 × 900 points at full, 1080p | 2560 × 1440, 1920 × 1080. A smaller area at 720p is 1280 × 720 |
| Start with the bead put away | Records. The menu bar icon hangs the bead again and opens the panel |
| At rest, panel open | 0.0 to 0.2% CPU |

Run on 28 December 2026, for 0.5.0:

| What | Mac | GitHub's Windows machine, with real keys and clicks |
|---|---|---|
| Arrows in the clipboard | Move the choice. Before, none reached the page | Move the choice |
| Return pastes into the field of another app | Not tried: it needs the permission for Accessibility | The chosen text was in the field |
| Another app comes to the front | Panel, clipboard and settings close | |
| A click on another app | Not tried by hand | Panel and clipboard close |
| The keys after closing | Back in the field of the other app, and they stay there | Back in the field |
| Another app fills the display | The bead fades, and is itself again afterwards | The same |

Run on 28 December 2026 on the Mac, after 0.5.0, with a development build:

| What | Result |
|---|---|
| Brave in full screen, which has windows of its own for its bars | The bead is at 0.38, also when Boncuk starts there. 0.5.0 looked for one window that fills the display and stayed at 1 |
| Two apps side by side | Only the arithmetic was tested, not a real display |
| A file with the mark of a picture of the screen | First in the list after a quarter of a second. A picture without the mark, a video and a file in a folder inside are left alone |
| A picture taken with the keys of macOS | Saved on the desktop and in the clipboard history |
| Alt+Print on GitHub's Windows machine | First in the list |
| 31 recordings in the library, 12 jobs in the render queue | Each list scrolls within the panel, and the last row can be reached |
| Return with the permission | A long text was in the field of another app. A picture was not tried in an app that takes pictures |
| The page with every permission | Opens once by itself when something is missing. The folder for pictures of the screen was allowed there; "Allow all" was not tried |
| Return without the permission | Copied, and the message under the bead says so. It does not take the keys |

**Update from GitHub**, 0.4.1 to 0.5.0, with copies of the released app: three of four starts updated in 4 to 5 seconds. The first one, about a minute after the release, found nothing in 51 seconds; its next start updated.

**Update, from a server on the same Mac**, 0.1.0 to 0.1.1, with test builds:

| What | Result |
|---|---|
| An archive with one byte too many | Refused. The app stays as it was and says so |
| Update pressed while recording | Nothing happens to the recording |
| A good archive | Installed and opened again as 0.1.1. Screen and microphone are still allowed |

**Update by itself**, the same way, 0.2.0 to a test build that calls itself 0.9.0: with the panel closed it was installed and running 7 seconds after the start. With a page open it stayed 0.2.0 and waited.

Not tried: an update from a real release on GitHub, and the update by itself on Windows.

## Shrink, step by step

1. Read the resolution, frame rate, colour and bit rate.
2. Encode short samples from the busiest parts of the video at a starting quality.
3. Compare each sample with the original (SSIM). Target: 0.995 for "looks the same", 0.99 for "very close".
4. Raise the quality until the worst sample passes, then encode the whole file. Sound is copied, not encoded again.
5. If the result is not at least 10% smaller, keep the original and say so.

## Render, step by step

1. The person chooses a goal, and leaves the rest open or fixes it.
2. For a size, the bits a second follow from the length. What was left open becomes the first of these that has enough bits for each pixel: full, 1440 or 1080 lines, then 30 frames, then 720 lines.
3. Five separate seconds are encoded with the quality to estimate the size. When a very good copy is already below the size, quality decides and the space stays unused.
4. The whole file is encoded with that quality, or with that average rate. The chip keeps an average only roughly, so a copy above the size is written again with less, at most four times.
5. AAC sound is copied, unless a rate was chosen or the size is so small that the picture needs the room.
6. HDR stays HDR in H.265. H.264 has only eight bits, so its copy gets ordinary BT.709 colours, which macOS converts.

The draft lies in Boncuk's own data folder.

## The queue

`crates/core/src/queue.rs` holds the list and its rules, `src-tauri/src/queue.rs` the one thread that works through it.

- Stopping a screen recording only closes its raw files. The phase is `idle` again at once, and the folder waits as a job. A voice take is moved to `queue/`, so the desk is free for the next one.
- `queue.json` keeps the order. It is written at every change, not for progress. A recording is found by its folder even without the list.
- The thread sleeps on a condition variable. It wakes for a new job, for a change in the list and when a recording ends. Nothing polls.
- Every step tells its progress and gets back whether to go on. "No" removes the draft and leaves the raw files.
- **No window of the system may be modal.** `runModal` holds the main thread, and every page waits for that thread. This froze 0.3.0 and older after a recording: the window that asked where to save could be on another desktop. On a Mac the windows now answer through a block, on Windows each has a thread of its own.

Tried on 28 December 2026 in the real app on macOS 27.2: five renders of a 4K file, moved with the mouse, stopped, taken out, a recording in between, and closed and opened again in the middle. With the window for choosing a place open, the page got its answer in 92 ms. Recordings of a few seconds were ready 0.1 to 0.2 seconds after they ended.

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

**Rendering a file like one from a phone**: 20 GB, 47 minutes 40 seconds, 3840 × 2160 held upright, 60 frames, HDR in ten-bit HEVC (26 December 2026). Made of one noisy synthetic clip, repeated:

| Choice | Result |
|---|---|
| Balanced, 1080p, 30 frames, H.265 | 2.03 GB in 7 min 10 s, with 137 MB of memory. Upright, HDR, sound to the end |
| Small, full size, 60 frames, H.265 | Stopped after 18 minutes at about a third. The full size takes about as long as the video lasts |

Short files of the same kind, one with an uneven frame rate and one without sound, came out right too. No file from a real phone was tried.

**Rendering** a synthetic screen recording of one minute, 3456 × 2234, 60 frames, ProRes 422 HQ, 11.7 GB (26 December 2026). It scrolls coloured text beside a round camera picture full of noise:

| Choice | Result | Size | Time |
|---|---|---|---|
| 10 MB, H.265 | 1670 × 1080, 30 frames | 9.6 MB | 17 s |
| 10 MB, H.264 | 1114 × 720, 30 frames | 8.8 MB | 17 s |
| 10 MB, H.265, full size and 60 frames by hand | 3456 × 2234, 60 frames | 9.8 MB | not noted |
| 25 MB, H.265 | 1670 × 1080, 60 frames | 23.4 MB | 20 s |
| Balanced, H.265 | 3456 × 2234, 60 frames | 80 MB | 45 s |
| High, H.265 | 3456 × 2234, 60 frames | 311 MB | 60 s |

Text in the 10 MB copy was compared with the original by eye on one frame, and was as easy to read. The source is this large because ProRes hardly compresses. A recording of Boncuk is H.265 from the start, so it cannot shrink a thousand times again.

The estimate for "balanced" was 86 MB once and 103 MB another time.

**Also checked:** notch size, the macOS glass view, the ⌃⌥B and ⌃⌥R global shortcuts, and Turkish, English and Japanese in the list of supported dictation languages.

## Open risks

| Risk | What we do |
|---|---|
| Without an Apple Developer ID, macOS may forget the screen recording permission after each update | Sign releases before the first public version |
| The official Homebrew cask list does not accept apps that fail Gatekeeper | Same answer: signed and notarised releases |
| Estimated sizes are too high for clips of a few seconds (1.3 MB said, 0.8 MB made) | Measure on long recordings before changing the formula |
| Caption accuracy in Turkish is not measured | Test with real recordings before promising it |
