# Sens Finder

[![CI](https://github.com/Satcomx00-x00/sens-finder/actions/workflows/ci.yml/badge.svg)](https://github.com/Satcomx00-x00/sens-finder/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Satcomx00-x00/sens-finder)](https://github.com/Satcomx00-x00/sens-finder/releases/latest)

Find the mouse sensitivity you aim best with. Free, open source, Windows 10/11.

*Trouvez la sensibilité avec laquelle vous visez le mieux. Gratuit, libre, Windows.*

## Download

Get the installer or the portable zip from the [latest release](https://github.com/Satcomx00-x00/sens-finder/releases/latest).
The binaries are not code-signed, so Windows SmartScreen may warn you ("More info" then "Run anyway").
Each release ships a `SHA256SUMS.txt` to check your download.

## What it does

- **Blind aim test** (flicks and tracking) with raw mouse input; you never see which sensitivity you are playing.
- **Learning search**: a Gaussian process, guided by a model of your crosshair trajectories (first movement vs. corrections).
- **Game import**: reads aim settings from installed games (Arma 3, Arma Reforger, DayZ, War Thunder, Battlefield 6,
  ROB RUN, CS2, Apex Legends, Valorant, Black Ops II).
- **One-click apply** for ROB RUN, Arma 3 and CS2, with a backup and undo.
- **Crosshair editor** with share codes, light and dark themes, history, data export and import.
- **Languages**: English, 中文, हिन्दी, Español, العربية, Français.

## Shortcuts

`Ctrl+K` command palette · `Ctrl+1`…`Ctrl+7` pages · `Ctrl+N` new session · `Ctrl+B` collapse menu · `Ctrl+,` settings · `F5` rescan games

## Quick start

1. Check the DPI shown on the left and pick your target game.
2. Press **Start a session** and play until it stops by itself (a few minutes). Two or three sessions give a reliable result.
3. If your game needs it, measure one full turn with the **F7** key, then apply the recommended setting.

## Limits, honestly

- Some game formats were written from documentation and not checked on a real install; the app flags them.
- Writing into game files, and counting mouse movement in the background for the F7 measure, have **not been validated with
  anti-cheat software**. Close the game before applying a setting, and skip F7 if you are unsure about a game's rules.
- Arabic text is rendered correctly but the layout is not mirrored right-to-left.
- Translations other than English and French have not been reviewed by native speakers. Corrections are welcome.

## Privacy

Your measurements never leave your PC; the only network connection is the update check, which you can turn off. See [PRIVACY.md](PRIVACY.md).

## Build from source

Install [Rust](https://rustup.rs) and the Visual Studio C++ build tools, then:

```
cargo test --release
cargo build --release
```

The exact toolchain is pinned in `rust-toolchain.toml`. See [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

[MIT](LICENSE). Third-party components: [THIRD_PARTY.md](THIRD_PARTY.md).
Sens Finder is not affiliated with any game or publisher; game names belong to their owners.
