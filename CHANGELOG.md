# Changelog

All notable changes to this project are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0] - 2026-11-29

### Added

- SPEC 01 — single-tab MVP terminal:
  - `wgpu` renderer with `#0d1117` background and `glyphon` monospace text at 15 px.
  - Default shell in a PTY via `portable-pty`: `pwsh.exe` > `powershell.exe` > `cmd.exe` on Windows, `$SHELL` > `/bin/sh` on Unix.
  - VT emulation with `alacritty_terminal`; visible grid with ANSI 16 foreground colors and a block cursor.
  - Keyboard input: printable text, Enter, Backspace, Tab, Esc, arrows, Home/End, Ctrl+letter.
  - Window resize updates the terminal grid and the PTY.
  - Closing the window kills the shell; exiting the shell closes the window.

## [0.1.0] - 2026-11-29

### Added

- Project bootstrap: Cargo package, MIT license, README, CI (Windows + Linux).
- Empty `winit` window titled `xlr8`.
- Spec-driven workflow: `/spec` and `/spec-impl` skills in `.claude/skills/`, `specs/` folder.
- `specs/01-mvp-terminal-una-pestana.md` (Borrador) and `docs/ROADMAP.md`.

[Unreleased]: https://github.com/iangelmanuel/xlr8/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/iangelmanuel/xlr8/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/iangelmanuel/xlr8/releases/tag/v0.1.0
