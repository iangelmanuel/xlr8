# xlr8

> **accelerate**, shortened. A blazing fast, GPU-accelerated, all-in-one terminal written in Rust.

![version](https://img.shields.io/badge/version-0.2.0-blue) ![status](https://img.shields.io/badge/status-early%20development-orange) ![license](https://img.shields.io/badge/license-MIT-blue) ![platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20Linux%20%7C%20macOS-lightgrey)

## Goals

- **Speed first.** GPU rendering (`wgpu`), minimal keypress-to-pixel latency, zero CPU at rest. When a feature and performance conflict, performance wins.
- **Everything a terminal should do**, with a modern UI: command blocks, its own input editor, tabs and a sidebar, a search bar.
- **Built for daily dev and AI work.** Runs Claude Code, Codex CLI and any TUI natively. Shows git status, has a file explorer, a code and diff viewer, and opens your localhost in the browser with one click.
- **Fully customizable.** `config.json` for preferences, `theme.json` files for themes, both hot-reloaded and easy to share.
- **Cross-platform:** Windows (ConPTY), Linux and macOS.

## Status

`v0.2.0`: a single-tab terminal that runs your default shell (PowerShell 7 → Windows
PowerShell → cmd on Windows, `$SHELL` on Unix), with GPU text rendering, ANSI colors,
a block cursor, keyboard input and resize.

The rest is built one spec at a time. See [`docs/ROADMAP.md`](docs/ROADMAP.md) for the
plan and [`CHANGELOG.md`](CHANGELOG.md) for what each version shipped.

## Stack

| Concern             | Crate                                                               |
| ------------------- | ------------------------------------------------------------------- |
| Window / input      | [`winit`](https://crates.io/crates/winit)                           |
| GPU rendering       | [`wgpu`](https://crates.io/crates/wgpu)                             |
| Text rendering      | [`glyphon`](https://crates.io/crates/glyphon)                       |
| VT parser / grid    | [`alacritty_terminal`](https://crates.io/crates/alacritty_terminal) |
| PTY (ConPTY / Unix) | [`portable-pty`](https://crates.io/crates/portable-pty)             |

## Build

Requires Rust 1.85+.

```sh
cargo run              # debug, logs to the console (RUST_LOG=xlr8=debug for more)
cargo run --release    # optimized
```

On Linux you need the usual windowing dev packages (`libxkbcommon-dev`, `libwayland-dev`, X11 libs).

## Development workflow (spec-driven)

Every feature starts as a spec in [`specs/`](specs/), written with the Claude Code skills
vendored in `.claude/skills/` (based on [fernando-skills](https://github.com/Klerith/fernando-skills)).
The planned specs and the prompt used to write each one live in [`docs/SPEC_PLAN.md`](docs/SPEC_PLAN.md).

1. `/spec <prompt from SPEC_PLAN>` writes `specs/NN-slug.md` with status `Borrador`.
2. Review the spec and change its status to `Aprobado` by hand.
3. `/spec-impl NN` implements the plan step by step, directly on `main`.
4. The last step closes the spec as a release: acceptance criteria, version bump, `CHANGELOG.md`, docs, and status `Implementado`. Then tag `vX.Y.Z`.

Commits follow [Conventional Commits](https://www.conventionalcommits.org/).
Versions follow [SemVer](https://semver.org/): each spec is a minor release until `v1.0.0`.

## License

[MIT](LICENSE)
