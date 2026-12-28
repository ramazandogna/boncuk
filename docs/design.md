# Design

The source of truth is the app: `ui/src/style.css` and the pages next to it. The [screens](../design/screens) are pictures of those pages. The [prototype](../design/prototype/index.html) is the first drawing, from before the app, and is no longer kept up to date.

## Idea

A *nazar boncuğu* is a glass eye against the evil eye. It hangs in the place people value most. On a Mac, that is the notch. The eye is also the record button: the same rings, the same place, on every tab.

## Rules

1. **One main thing on each screen.** Everything else is quieter.
2. **Things appear where they are needed.** The camera's shapes sit under the camera. "Say it again" sits on the selected sound.
3. **Starting asks, stopping does not.**
4. **Say what will happen.** "Record over from here?" and not "Are you sure?".
5. **Nothing jumps.** The panel keeps its height between tabs. The eye keeps its place.
6. **Motion follows the hand.** The panel fades in 140 ms and moves 4 pixels. The bead answers the pointer and swings when pulled; a rare breeze is the only motion nobody asked for, and it can be turned off.

## Bead

Slightly uneven cobalt glass, white, light blue, black pupil. A hole at the top with a braided red cord through it. Not a teardrop, no lashes, no face. Files: [boncuk.svg](../design/icon/boncuk.svg), [boncuk-recording.svg](../design/icon/boncuk-recording.svg).

## Colour

| Name | Light | Dark | Use |
|---|---|---|---|
| Ink | `#0b1433` | `#eef2fc` | Text |
| Muted | `#4b5674` | `#a7b1cb` | Secondary text, shortcuts |
| Cobalt | `#1238b0` | `#2b56da` | Active controls |
| Sky | `#4aa9e4` | `#4aa9e4` | Iris |
| Red | `#c8342a` | `#ec6a5f` | Cord, recording, throwing away |

Red means recording or removing. It is never decoration.

## Measures

- Panel: 380 wide, 348 high on every tab, 18 padding, 28 corner radius. The tab strip and the settings button together are exactly as wide as the panel.
- Queue: a card of its own under the panel, one line when closed, open on the Render tab. The ring around the sign of a job is its progress. The sign is also the handle, for the pointer and the arrow keys.
- Message under the bead: a pill of one title and one line, 5 to 12 seconds, longer while the pointer is on it. It never takes the keys.
- A new version that waits for a yes: one line at the foot of the panel, under the coffee. The panel is 392 high then.
- Under the pointer, what can be pressed gets 15% of the blue, and what is blue already gets lighter. Rows get a rounded ground of their own.
- Record eye: 104. Toggles: 46 in four equal columns. Smallest target: 32.
- Text: the system font at 15 for controls, 14 for notes, 10 for shortcuts.

## Shortcuts

- With the panel open, shortcuts use ⌘. A single letter never does anything.
- Three work from every app: ⌃⌥B, ⌃⌥R and ⌘⇧V (Ctrl+Alt+V on Windows, where Ctrl+Shift+V pastes in a terminal). They can be changed, and so can the keys of the panel.
- The clipboard is a window of its own, 760 by 480, and the one place for typing. There every letter goes to the search. It hides while something is dragged out of it, so that what is under it can take it.
- Return presses the main button, Esc backs out, Space plays.
- The label on a button and the key that works come from the same value, so they cannot disagree.

## Sound

Nine sounds, all the same piece of glass at different pitches, 0.07 to 0.42 seconds. They are computed by [sounds.py](../design/tools/sounds.py): no samples and no licences to track. Opening rises, closing falls. Starting rises, stopping falls.

## Words

- Short, plain, polite. Turkish uses "siz".
- Verbs people use: say it again, throw away, shrink. Not re-take, delete region, transcode.
- Messages say what happened and offer the way back: "1.7 s thrown away. Undo".

## Changing the design

1. Edit the pages in `ui/src` and check them in light and dark.
2. Make the pictures again. This needs `playwright-core`, which is not part of the project; `PLAYWRIGHT` says where it is. With the folder of the website as an argument, its pictures are renewed too:

```bash
pnpm ui:build && PLAYWRIGHT=<folder> node design/tools/screens.mjs [website]
```

3. Commit the pages and the pictures together. Sounds are made with `python3 design/tools/sounds.py design/prototype/s`.
