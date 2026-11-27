# Marble

A cross-platform desktop music player written in **Rust** with **[egui](https://github.com/emilk/egui) / eframe**.
It is a from-scratch rewrite of a Python player (`FlatPlayer`), keeping the same visuals and behaviour.

- Audio: [Symphonia](https://github.com/pdeljanov/Symphonia) decoding + [cpal](https://github.com/RustAudio/cpal) output, custom resampler/DSP, gapless-style crossfade, EQ presets, visualizer.
- Library: reads tags via [lofty](https://github.com/Serial-ATA/lofty-rs), covers, `.lrc` / embedded karaoke lyrics, fuzzy karaoke word timing.
- UI: music library (songs/albums), Now Playing, fullscreen karaoke/immersive mode, light/dark theme, global hotkeys.
- Settings are persisted to `%APPDATA%/Marble/state.json` (`~/.../Marble` on other platforms).

> Currently targets **Windows**; structured to be portable to macOS / Linux / Android later.

## Build

Requires a recent stable Rust toolchain (edition 2024). A toolchain is vendored in `.rust/`
(`rust-toolchain.toml` pins `channel = "stable"`).

```powershell
# Windows / PowerShell
$p = (Get-Location).Path
$env:CARGO_HOME  = "$p\.rust\cargo"
$env:RUSTUP_HOME = "$p\.rust\rustup"
$env:PATH        = "$p\.rust\cargo\bin;$env:PATH"

cargo build --release
```

```sh
# macOS / Linux (with a system Rust toolchain on PATH)
cargo build --release
```

Output binary: `target/release/Marble` (`Marble.exe` on Windows).

If `cargo` is already on `PATH` and you don't need the vendored toolchain, just `cargo build --release`.

## Checks

```sh
cargo check
cargo clippy --all-targets -- -D warnings
cargo test
```

Currently `cargo check` is warning-free and `cargo clippy --all-targets -- -D warnings` passes.

## Layout

```
src/
  main.rs          # eframe entrypoint
  app.rs           # Marble app: state, layout, karaoke, visualizer, settings, hotkeys
  library.rs       # tag reading, covers, text decoding, cover art processing
  lyrics.rs        # LRC / enhanced-LRC parsing, word timing
  theme.rs         # palettes, fonts, metrics
  util.rs          # color / animation / shape helpers
  audio/
    engine.rs      # cpal output + Symphonia decode thread + crossfade + FX
    analysis.rs    # FFT analysis for the visualizer
    fx.rs          # DSP chain
    resample.rs    # windowed-sinc resampler
```

The Rust build is self-contained.

## Publishing

This repo is prepared for GitHub: `.gitignore`, `.gitattributes`, `rust-toolchain.toml` are provided,
`Cargo.lock` is committed, and an **MIT `LICENSE`** is included (`license = "MIT"` in `Cargo.toml`).
`target/`, `.rust/`, `.venv/`, `__pycache__/`, IDE and OS files are ignored.

```sh
git init
git add .
git commit -m "Initial commit"
git remote add origin <repo-url>
git push -u origin main
```

## Authors

- **lafansy** ([@lafansy](https://github.com/lafansy)) — Rust implementation.
- **Salomatin297** ([@salomatin297](https://github.com/salomatin297)) — Python implementation.

## Project History

This project started as a Python-based music player and was later rewritten in Rust as a native desktop application. The Python version and the Rust version are developed in parallel and share the same idea: a lightweight, fast and clean local music player.

- Python version: [`@salomatin297`](https://github.com/salomatin297)
- Rust version: [`@lafansy`](https://github.com/lafansy)

Licensed under **MIT** — see [`LICENSE`](LICENSE).
