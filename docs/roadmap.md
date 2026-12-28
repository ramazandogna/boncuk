# Roadmap

Each step ends with something that works on a real Mac. A box is ticked only after it has been used, not only compiled.

## 0. Design
- [x] Prototype with every screen, light and dark
- [x] Icon and interface sounds
- [x] Feature list, architecture, measurements

## 1. Prove the hard part
- [x] Record the screen without our panel but with the camera window
- [x] Record the microphone and the Mac's sound as separate tracks
- [x] Stop the app by force while recording and open what was saved

## 2. Bead and panel
- [x] Project skeleton
- [ ] Checks on every pull request (written in `.github/workflows/check.yml`, not run on GitHub yet)
- [x] Bead on the notch, left and right
- [ ] Bead on Macs without a notch
- [x] Panel that does not take focus from the front app
- [x] Settings, first-run story
- [ ] Global shortcuts (they register, and a taken one is refused; nobody has pressed them yet)

## 3. Voice
- [x] Record, stop, listen
- [x] Record over, say again, throw away, undo
- [ ] Noise removal, softer plosives, level (tested with made-up sound, not judged by ear on a real voice)

## 4. Screen
- [x] Whole screen, window, area
- [x] Resolution: full, 1440p, 1080p, 720p
- [x] 30, 60 and 120 frames, pause
- [ ] Camera and picture: shapes, resize, grid, magnet (the picture shows; the rest is written but not tried)

## 5. Library and player
- [x] Library, retention, clipboard
- [x] Player with speed and keys; picture viewer
- [x] Full screen on the Mac: our own, because the one of macOS did not work for a window without a title bar. Tried in the real app with a video and a picture, there and back, and with another app in front. Clicks were sent by a script
- [ ] Full screen and the clicks of the player on Windows (written, not tried)
- [x] Captions (tried with synthetic Turkish, English and Japanese speech)

## 6. Shrink
- [x] Video with checked quality, sound, pictures
- [x] Render tab: size, resolution, codec, frames, sound (files were dropped by the trial driver, not yet by hand from Finder)

- [x] Queue for recordings and renders: stop, take out, drag, go on after a restart (tried on the Mac; on Windows it is written, and only its tests run)

## 7. Feel, keys and clipboard
A box is ticked where the running app was driven and looked at. The rest has unit tests, and its pages were tried in a headless browser.
- [ ] Gaze, hover, breeze, three sizes, menu bar icon
- [ ] A click somewhere else closes the panel and the settings
- [ ] Permissions during setup (the pages show, and what was given is seen; the button that asks for all was not pressed on a Mac that knows none of them)
- [ ] One picker for display, window and area, with several displays
- [ ] Countdown on the bead
- [x] Ten seconds back, go on, stop with the mouse while speaking
- [ ] Keys that can be changed
- [x] Clipboard with text, pictures and files
- [ ] Choosing another place and other folders (the window opens and holds nothing up; a choice was not made by hand)
- [ ] Panel behind the questions of macOS
- [ ] Menu of the right button (it opens; its choices were not tried by hand)

## 8. Release
- [x] Twelve languages (every page was looked at for labels that do not fit; no native speaker has read them)
- [ ] VoiceOver, Reduce Motion (written, not tried)
- [x] Announcements in the panel (from a server on the same Mac)
- [ ] Announcements as notifications (written; macOS had them refused on the Mac where it was tried)
- [x] Counting, with the server part in PHP 8.3, 30 at once
- [x] Updates by itself while nobody uses Boncuk
- [x] Updates (from a server on the same Mac, and from GitHub)
- [ ] Boncuk as the player that opens sound and video (written; it changes the Mac's settings, so it was not tried)
- [x] One app for Apple silicon and Intel (the Intel half recorded a whole screen through Rosetta; no real Intel Mac was tried)
- [x] The first start asks for the language
- [x] Close with a click elsewhere, step back from a full display, a switch for updates
- [ ] Pictures of the screen in the clipboard (works on the Mac with a marked file; the step for Windows has not run yet)
- [x] Pasting with Return
- [ ] Every permission at the first start (the page was tried on the Mac, "Allow all" was not)
- [ ] A certificate from Apple, so that macOS does not stop the first start
- [ ] Homebrew

## After 1.0
- [ ] Windows (records, finishes and survives a cut-off on GitHub's Windows machine; no real PC was tried yet). Captions are missing there
- [ ] Highlighted clicks and keystrokes
- [ ] Picture in picture, timeline previews
