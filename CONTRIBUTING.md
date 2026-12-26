# Contributing

Thank you for looking. You can write in English or Turkish.

## Where help is useful now

Version 0.1 is out, and people are trying it for the first time. The open boxes in the [roadmap](docs/roadmap.md) say what has not been tried or built. Also useful:

- Testing on Macs without a notch and on Intel Macs
- Reviewing the English and Turkish words
- Experience with ScreenCaptureKit or VideoToolbox

## Before a large change

Open an issue and describe what you want to do. [docs/features.md](docs/features.md) lists what is agreed and what is not planned. Small fixes need no issue.

## Pull requests

- One change in each pull request.
- Say what you tried and on which Mac and macOS version.
- For anything visible, add a picture in light and dark.
- Behaviour that changes also changes in `docs/`.
- A new dependency needs a reason and a licence compatible with MIT.

## Build and run

You need macOS 26 or later with the Command Line Tools (`xcode-select --install`), [Rust](https://rustup.rs), Node 22 or later and pnpm.

```bash
pnpm install
pnpm dev                  # the app, with the pages reloading as you edit
pnpm build                # Boncuk.app and a disk image in target/release/bundle
cargo test --workspace    # everything that needs no permission
```

On Windows you need Visual Studio's C++ build tools, then the same commands. `cargo test -p boncuk-win -- --test-threads=1` records the real screen and uses the real clipboard. From a Mac, `cargo check -p boncuk-win --target x86_64-pc-windows-msvc` finds what does not compile.

A build that is not signed with an Apple certificate counts as a new app for macOS each time, so it asks for its permissions again. `scripts/trial.sh` avoids that: it builds under one fixed test identity, keeps its settings and recordings in `target/trial-app`, and can press buttons and take pictures of Boncuk's own windows.

```bash
scripts/trial.sh build && scripts/trial.sh start
scripts/trial.sh do toggle windows
scripts/trial.sh look /tmp/panel.png
scripts/trial.sh stop
```

## Code

- The rules in [docs/architecture.md](docs/architecture.md#rules) matter more than style.
- Code and comments are in English. Comments explain why.
- Recording must never lose data. If a change could, it needs a test.
- Do not copy code from other recorders unless the licence allows it and you say so.

## Design

The app itself is the source of truth. How to change its look is in [docs/design.md](docs/design.md#changing-the-design).

By contributing you agree that your work is released under the [MIT licence](LICENSE).
