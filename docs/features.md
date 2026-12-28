# Features

This is the agreed behaviour of version 1. If the code and this page disagree, one of them has a bug.

Marks: **1.0** ships in the first release. **Later** is agreed but not scheduled.

## The bead

- Hangs from the notch on a red cord. On a Mac without a notch, or by choice, it hangs left or right in the menu bar. **1.0**
- One click opens the panel, one click closes it. The app in front stays in front. **1.0**
- It answers the hand. The eye follows a pointer that comes near; under the pointer the glass lifts, the cursor becomes a hand and the trackpad taps once. **1.0**
- It moves when you pull it, and once in a long while a light breeze passes. The gaze and the breeze can be turned off. Otherwise nothing is drawn. **1.0**
- Three sizes. The place and the size are always in sight on their own page in the settings. **1.0**
- On the notch the cord is tied to a small lip, as if the notch held it. **1.0**
- It is happy when the pointer comes near: the eye grows wide and bright and the bead hops once. Never while recording. **1.0**
- Its icon is always in the menu bar, white or black like the others there. A click opens the panel. **1.0**
- A small button hides the bead. It shows as soon as the eye notices the pointer, and is easy to hit. The menu of the icon hangs the bead again. **1.0**
- The right button opens a menu on the bead and on the icon: open, clipboard, settings, move, sounds off or on, quit. Quitting finishes a recording first. **1.0**
- Before any recording it counts 3, 2, 1. The countdown can be 5 seconds or none, and Esc backs out. **1.0**
- While recording, the pupil turns red. Nothing else moves. **1.0**
- With the bead put away, the menu bar icon hangs it again and opens the panel. **1.0**
- A click anywhere else, or another app that comes to the front, closes the panel, the clipboard and the settings, unless something is being recorded or asked. The way to System Settings for a permission does not count, and neither does Finder while the Render tab waits for a file. **1.0**
- While another app fills the display, or two apps side by side, the bead fades to a little more than a third. Under the pointer, while the panel is open and while it counts down it is itself again. **1.0**

## First run

- The first page asks for the language. The Mac's own is already chosen, or English when Boncuk does not speak it. **1.0**
- One page says what Boncuk is: it records the screen, records the voice and remembers what you copy. Two more show how, and then the bead gets its place. **1.0**
- The second page has every permission: screen, microphone, camera, the Documents folder and notifications. One button asks for all of them, one after the other, the screen last because it needs a restart; the first start goes on where it was. Each also has its own button and shows whether it was given. People who skip it are asked when they need one. While macOS asks, the panel goes behind its windows. **1.0**
- The third page has opening sound and video, and starting with the computer, which is on from the start. People who come from an older version see this page once. **1.0**

## Screen recording

- Whole screen, one window or a dragged area, chosen in the confirm step. **1.0**
  - What will be recorded lights up and shows its name. A click takes the window under the pointer; a click on the desktop takes that whole display.
  - With an area, a drag chooses it and a plain click still works. With one display, the whole screen needs no click.
- Resolution: full, 1440p, 1080p or 720p, in the confirm step and in the settings. It is the most that the short side may have, and a small area is never enlarged. **1.0**
- Starting always asks once
- 30, 60 or 120 frames a second. **1.0**
  - 120 is offered only on a 120 Hz display. On a 60 Hz display it would only duplicate frames.
  - At 120, video wider than 2560 pixels is scaled to 2560. See the measurements in [architecture.md](architecture.md#measurements).
- Pause and resume. The paused time is not in the video. **1.0**
- Microphone, Mac sound, camera and picture can be switched at any moment while recording. **1.0**
- Microphone and Mac sound are kept as separate tracks until the recording is finished, so noise removal never touches the Mac's sound. **1.0**
- The bead, the panel and the grid are never in the video. The camera and the picture always are. **1.0**
- If the app or the Mac stops suddenly, the recording up to the last few seconds opens normally. **1.0**
- A warning when the disk is close to full, and a clean stop before it is. **1.0**
- Highlighted clicks and shown keystrokes. **Later**

## Camera and picture

- Camera shapes: circle, square, portrait, wide. **1.0**
- Resize from any corner. The ratio is locked and the opposite corner stays still. **1.0**
- Nine-point placement, grid and magnet, arrow keys for 1 pixel, Shift and arrow for 10. **1.0**
- The picture can be replaced without losing its size and place. **1.0**

## Voice recording

- Choose the microphone and watch its level before starting. **1.0**
- Pause and go on with one key. **1.0**
- Go ten seconds back while speaking. At the end of the take those seconds are thrown away, in the middle they are recorded over. Speaking goes on after the countdown, and undo brings them back. **1.0**
- Tap a point and record: the old sound is replaced as you speak. **1.0**
- Select a part, then **say it again** (the new part may be longer or shorter) or **throw it away**. **1.0**
- Every change can be undone. The original take is never modified. **1.0**
- Noise removal: off, light, medium, strong, very strong. **1.0**
- Softer plosives (the wind in P and B). It reduces them; it cannot remove them all. **1.0**
- Level: YouTube (-14 LUFS), narration (-16 LUFS) or untouched. **1.0**

## Library

- Recordings go to `Documents/Boncuk/Voice` and `Documents/Boncuk/Screen Records`. Both folders can be changed. **1.0**
- A finished recording offers a button for choosing another place. Nothing opens by itself, and the file is already safe in its folder. The offer can be turned off. **1.0**
- Only Boncuk's own folders are cleaned up after a while. A recording that was put somewhere else stays. **1.0**
- Recordings, newest first. A file deleted in Finder disappears from the list. **1.0**
- A finished recording is copied, ready to paste, unless something else was copied since it ended. **1.0**
- One click in the library shows a recording in its folder. The player copies it again. **1.0**
- Keep for: always, 2, 5, 8, 12, 16 or 24 hours, 2 days, 1 week (default). After that it goes to the Trash, never straight to deletion. **1.0**
- Drop any supported file on the bead to open it. **1.0**

## Clipboard

- Keeps the text, pictures and files that you copy, newest first. Pictures are shown. **1.0**
- Off until it is turned on. macOS may then ask whether Boncuk may read what other apps copied. **1.0**
- What a password manager marks as secret is not kept. Everything stays on this Mac, as plain files in the app's folder. **1.0**
- Search by typing. Arrows choose, Return pastes into the app in front, ⌥1 to ⌥9 do the same directly, Space opens a picture, Delete removes. **1.0**
- On a Mac pasting needs the permission that macOS calls Accessibility. It is asked for at the first start, or at the first Return. Without it the choice is copied, and a small message under the bead says so every time and leads to the permission. **1.0**
- Pictures of the screen that the system takes come in too. Windows copies them by itself. A Mac saves them as files, so Boncuk watches the folder where macOS keeps them, usually the desktop; what was copied last stays on the clipboard. macOS may ask once whether Boncuk may look into that folder, and shows a small preview first: the file is there when that has gone. **1.0**
- Keeps 25, 50, 100 or 200. Older ones are deleted, not moved to the Trash. **1.0**
- It has a window of its own. ⌘⇧V on a Mac and Ctrl+Alt+V on Windows, which can be changed, opens it from any app in the middle of the display with the pointer, and closes it again. The tab in the panel only explains it. **1.0**
- The list is on the left and the chosen clip in full on the right. Left and right switch between all, text, pictures and files. **1.0**
- Everything can be dragged out: text into a text field, pictures and files into a folder or an editor. The window makes way while something is dragged. **1.0**

## Player and picture viewer

- Opens mp4, mov, m4a, mp3, wav and the picture formats macOS reads. mkv and webm are not supported. **1.0**
- A click plays or pauses. A double click in the middle, F or ⌃⌘F fills the screen, Esc leaves. A double click on the left or right third jumps ten seconds, and every further click ten more. Controls fade while playing. The video is never cropped. **1.0**
- The window opens as large as the video, as far as the display has room, and starts playing. **1.0**
- Speed from 0.5× to 2× with natural pitch. **1.0**
- Keys 1 to 9 jump to that tenth of the recording. Left and right move 5 seconds; with Shift, one frame. Up and down change the volume. J and L jump ten seconds, K plays, M mutes. **1.0**
- Remembers where you stopped. **1.0**
- Offers once to open every sound and video from now on, and once more for pictures. Never does it unasked. Finder can take it back. **1.0**
- Captions made on the device in Turkish, English and Japanese. Needs macOS 26; on older versions the button is not shown. **1.0**
- Pictures: pinch, scroll or buttons to zoom, drag to move, double-click for full screen. Left and right show the next picture of the folder, + and - zoom, 0 fits. macOS may ask once whether Boncuk may look into that folder; it is asked only when somebody wants the next picture. **1.0**
- Picture in picture and a preview frame on the timeline. **Later**

## Shrink

- Three choices, each with an estimated size: **looks the same**, **very close**, **for sharing**. **1.0**
- The first two keep the resolution, frame rate, colour and original sound. Only "for sharing" may scale down. **1.0**
- Quality is checked, not assumed. Samples are encoded and compared with the original, and quality is raised until the target is met. **1.0**
- If the result would not be meaningfully smaller, Boncuk says so and keeps the original. **1.0**
- The original file is never replaced. **1.0**

## Render

- A tab of its own, left of the clipboard. Drop a video or a sound on it, choose a file, or take one of the last two recordings. **1.0**
- Two ways to say how small: a quality (high, balanced, small) or a size that the copy stays below (100, 50, 25 or 10 MB). **1.0**
- Resolution, H.265 or H.264, frames and sound can be chosen by hand. On automatic, a small size lowers the frames and the resolution only as far as it has to. **1.0**
- Shows the expected size before anything is written, in red when it is larger than the file. A size that cannot be reached is refused at once. **1.0**
- Starting puts the copy into the queue, and the page is free for the next file. **1.0**
- The original file is never changed. **1.0**

## Queue

- A recording joins it the moment it ends, a render when it is asked for. The first one in is the first one out. **1.0**
- Every job can be stopped and started again, taken out, or moved to another place by dragging or with the arrow keys. A job that was stopped starts from its beginning. **1.0**
- Work goes on with the panel closed, waits while something is recorded, and leaves nothing behind when it is stopped. **1.0**
- A recording that is taken out before it was prepared goes to the Trash. **1.0**
- A small message under the bead says that a recording is in the queue, that it is ready, or that it did not work. It does not take the keys from the app in front. **1.0**
- What was left when Boncuk ended is taken up at the next start, in the same order. Quitting waits up to ten seconds for recordings. **1.0**

## Everywhere

- Everything that can be pressed shows the hand and a breath of blue. **1.0**

- Every tab has the same size. The mark slides to the new tab, and only the page moves. **1.0**
- Every tab leads to its own page in the settings. **1.0**
- The keys of the panel can be changed. One key never does two things. **1.0**
- Interface in twelve languages: Turkish, English, German, Spanish, French, Portuguese, Russian, Arabic (right to left), Hindi, Chinese, Japanese and Korean. Light and dark, usable with the keyboard and VoiceOver. **1.0**
- Respects Reduce Motion and Reduce Transparency. **1.0**
- Interface sounds: off, quiet (default), normal. None plays while recording. **1.0**
- Looks for an update at every start and every four hours, and installs it by itself while nobody is using Boncuk: nothing is recorded, the queue is empty, and the panel, the player and the settings are closed. After a day only a window in front still holds it back. A notification says when Boncuk was updated, and nothing is asked. It can be turned off; then a line at the foot of the panel offers the new version and cannot be closed. A download must carry the project's signature. **1.0**
- Announcements come from a file in this repository, once a day. A new one comes as a notification and waits under the panel until it is read or put away. It can be meant for one system, or only for versions below a certain one. They can be turned off. **1.0**
- Counts its people without knowing them. The sums are public on the site. It cannot be turned off. The privacy page says what is sent, and Settings, About leads there. Nothing is sent before the first start is done. **1.0**
- The Boncuk name sits quietly in the player, the viewer and settings. It is never put on your recordings. **1.0**

## Not planned

Timeline editing, effects, cloud storage, accounts, anything that follows a person.
