# Versions

Boncuk uses [semantic versioning](https://semver.org): `major.minor.patch`.

- **Major** changes something you rely on. `1.0.0` will be the first version that we call finished.
- **Minor** adds something new. `0.1` to `0.2`.
- **Patch** only repairs. `0.1.0` to `0.1.1`.

Each version has a tag `v0.1.0` here on GitHub, and Boncuk shows its own version in Settings, About.

## 0.5.1 (29 December 2026)

- Clipboard: pictures of the screen that you take with the keys of your Mac show up in it too. macOS saves them as files, by default on the desktop, and may ask once whether Boncuk may look there
- Repaired on the Mac: the bead did not fade over a browser in full screen, or over two apps side by side
- The first start asks for every permission in one place, now also for pasting and for your pictures of the screen. If you have Boncuk already and one is missing, you see that page once
- When macOS does not let Boncuk paste yet, Enter only copies. Now a small message under the bead says so every time, and a click on it leads to the permission

## 0.5.0 (28 December 2026)

- Clipboard: Enter puts what you chose, text or picture, straight into the app where you were writing. On a Mac this needs one permission, called Accessibility; macOS asks at the first Enter, and until then your choice is copied as before
- Repaired on the Mac: the arrow keys did nothing in the clipboard, and keys with ⌘ did not reach the panel. After the panel or the clipboard closed, the app in front could stay without the keyboard until you clicked in it
- Whatever you open closes when you go on with something else: a click elsewhere, or another app that comes to the front, closes the panel, the clipboard and the settings. After a permission was refused they used to stay
- Updates never ask. Whoever does not want them by themselves can turn that off in Settings, About; then a line at the foot of the panel offers the new version, and stays until it is installed. A version that found Boncuk in use is installed soon after you close it, and not hours later
- While another app fills the display, the bead is only a faint sign of itself, so that you can read what is behind it. It comes back under the pointer
- Pictures: Boncuk can open them with a double click, as it does sound and video (Settings, Player). The arrows show the next one of the folder, + and - zoom, 0 fits
- The menu of the right button turns the sounds off and on
- Everything that can be pressed answers the pointer
- Settings no longer show the anonymous count. It goes on as before, and [the privacy page](https://boncuk.ramazandogna.com/privacy/) says what it is

## 0.4.1 (28 December 2026)

- Updates arrive sooner: Boncuk looks at every start and every four hours, not once a day
- Repaired: a voice take that was not finished kept updates away for as long as it was there. It stays as it is, and the update installs
- A window that was forgotten open holds an update back for a day at most, unless it is in front
- A notification says when a new version has to wait, and when Boncuk was updated

## 0.4.0 (28 December 2026)

- Repaired: with "Ask where to save" on, Boncuk could stop at "Preparing the recording" after a recording, and nothing could be clicked. No recording was lost by this. Windows for choosing a file no longer hold the app
- A queue: every recording and every render joins it the moment it ends or is asked for, the first one first. Each job can be stopped, taken out, or dragged to another place. The queue goes on after a restart
- When a screen recording ends, the panel makes way and a small message under the bead says that it is in the queue, and later that it is ready
- "Ask where to save" is now "Offer another place": a button on the finished recording instead of a window that opens by itself
- On a Mac the clipboard opens with ⌘⇧V. Whoever had chosen other keys keeps them. In some apps ⌘⇧V pastes without formatting; the keys can be changed in Settings, Shortcuts
- Sound of finished recordings is written with more bits on the Mac: 256 kbps in stereo, 160 in mono

## 0.3.0 (27 December 2026)

- First start: every permission on one page, with one button for all of them. Then opening sound and video with Boncuk, and starting with the computer, which is on unless you turn it off
- Updates install by themselves while nobody is using Boncuk. The switch for looking for updates is gone
- News comes as a notification, and waits under the panel until you have read it
- Boncuk is counted once a day, without your name: version, system and country. [Everyone sees the sums](https://boncuk.ramazandogna.com/stats/), and Settings, About leads to the [privacy page](https://boncuk.ramazandogna.com/privacy/)
- Windows: videos keep their full length. A still screen made them too short, or the recording could not be finished

## 0.2.0 (27 December 2026)

Boncuk for Windows 10 and 11, 64-bit, with the same bead, panel, player and files as on the Mac.

- Player: full screen works. A double click on the right or left jumps ten seconds, every further click ten more; a click plays or pauses. Volume, and the time under the pointer. The window opens as large as the video
- Settings, News: every announcement stays there to read, also without a network
- Settings, About: the way to the website, to these notes and to the page for reporting a problem

**Known limits on Windows**
- The installer is not signed yet, so Windows may stop the first start. Choose More info, then Run anyway
- There are no captions
- With the camera or a picture on, what covers a recorded window is recorded too
- The sound of the computer includes the small sounds of Boncuk, unless they are turned off
- The panes are solid instead of glass

## 0.1.0 (26 December 2026)

The first public version, for trying out and telling us what is wrong. For macOS 14 or later, on Apple silicon and Intel.

**Recording**
- Screen: the whole display, a window or an area, at 30, 60 or 120 frames a second, in full size, 1440p, 1080p or 720p
- Microphone and Mac sound on their own tracks, camera and a picture on top
- Voice: say one part again, record over, cut, undo. The original take never changes
- Pause, ten seconds back, and a recording that survives a crash

**Files**
- Render: drop a video or a sound and choose a size, or the resolution, H.265 or H.264, frames and sound
- Shrink: smaller copies that are compared with the original first
- Library and player with speed, full screen and captions made on the Mac (captions need macOS 26)
- Clipboard history for text, pictures and files

**The bead**
- Hangs from the notch or the menu bar, follows the pointer, turns red while it records
- Twelve languages. The first start asks for yours, with the Mac's language already chosen
- Looks for a new version once a day, and installs it only when you say so

**Known limits**
- The app is not registered with Apple yet, so macOS stops the first start. Allow it once in System Settings, Privacy & Security, Open Anyway
- Tried on one Mac with M2 Pro and macOS 27. The Intel half was only started there through Rosetta, never on a real Intel Mac
- It is for the Mac only
