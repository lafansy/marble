# Changelog

All notable changes to **Marble** are documented here.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.0] - 2026-11-28

First public release.

### Added
- Native desktop music player in **Rust** on **egui/eframe**.
- Music library: recursive folder scan, `lofty` tag reading, cover art, search, songs/albums, drag-and-drop, shuffle/repeat.
- Playback: `Symphonia` decoding + `cpal` output, custom windowed-sinc resampler, crossfade, seek, speed, volume/mute.
- Karaoke: `.lrc` sidecar + embedded synchronized lyrics, enhanced-LRC word timing, per-word/per-line sweep, audio-aligned word timing, fullscreen immersive mode.
- Visualizer: FFT analysis, multiple styles, adaptive logic, animated cover background, reduced-motion.
- Sound: EQ presets + bass/mid/treble/surround/dynamics/soft/crossfade, custom DSP.
- UI: light/dark/auto themes, accent from cover art, settings, global hotkeys, persisted state (`%APPDATA%/Marble`).
- Windows target (dark titlebar); portable structure for macOS / Linux / Android.

### Quality
- `cargo check` warning-free; `cargo clippy --all-targets -- -D warnings` passes.
- Only `unsafe` is a scoped Windows DWM call.
- **MIT** licensed; `Cargo.lock` committed; GitHub-ready `.gitignore` / `.gitattributes` / `rust-toolchain.toml`.

[1.0.0]: https://github.com/REPLACE_OWNER/REPLACE_REPO/releases/tag/v1.0.0
