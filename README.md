# xlr8

> **accelerate**, shortened. A blazing fast, GPU-accelerated terminal emulator written in Rust.

![status](https://img.shields.io/badge/status-early%20development-orange) ![license](https://img.shields.io/badge/license-MIT-blue)

## Goals

- **Speed first:** GPU rendering (`wgpu`), minimal latency from keypress to pixel.
- **Tabs** with keyboard shortcuts.
- **Multiple shell profiles:** PowerShell, cmd, bash / Git Bash, WSL, zsh…
- **Cross-platform:** Windows first (ConPTY), Linux and macOS next.

## Status

`v0.1.0` is the project bootstrap: it opens an empty window. The terminal itself is
built incrementally, one spec at a time. See [`docs/ROADMAP.md`](docs/ROADMAP.md).

## Stack

| Concern            | Crate                                                   |
| ------------------ | ------------------------------------------------------- |
| Window / input     | [`winit`](https://crates.io/crates/winit)               |
| GPU rendering      | [`wgpu`](https://crates.io/crates/wgpu)                 |
| Text rendering     | [`glyphon`](https://crates.io/crates/glyphon)           |
| VT parser / grid   | [`alacritty_terminal`](https://crates.io/crates/alacritty_terminal) |
| PTY (ConPTY / Unix)| [`portable-pty`](https://crates.io/crates/portable-pty) |

## Build

Requires Rust 1.85+.

```sh
cargo run            # debug
cargo build --release
```

On Linux you need the usual windowing dev packages (`libxkbcommon-dev`, `libwayland-dev`, X11 libs).

## Development workflow (spec-driven)

Every feature starts as a spec in [`specs/`](specs/), using the
[fernando-skills](https://github.com/Klerith/fernando-skills) for Claude Code
(vendored in `.claude/skills/`).

1. `/spec <feature description>` → writes `specs/NN-slug.md` with status `Borrador`.
2. Review the spec and change its status to `Aprobado` by hand.
3. `/spec-impl NN` → creates branch `spec-NN-slug` and implements the plan step by step.
4. Verify acceptance criteria, set status to `Implementado`, open a PR to `main`.

Commits follow [Conventional Commits](https://www.conventionalcommits.org/).
Versions follow [SemVer](https://semver.org/); changes are logged in [`CHANGELOG.md`](CHANGELOG.md).

## License

[MIT](LICENSE)
