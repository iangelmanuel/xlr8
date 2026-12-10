<p align="center"><img src="assets/logo/xlr8-256.png" width="128" height="128" alt="xlr8 logo"></p>

<h1 align="center">xlr8</h1>

<p align="center">
  <strong>accelerate</strong>, shortened. A blazing fast, GPU-accelerated, all-in-one terminal emulator written in Rust.
</p>

<p align="center">
  <a href="https://github.com/iangelmanuel/xlr8/releases/tag/v1.0.0"><img src="https://img.shields.io/badge/version-1.0.0-blue" alt="Version 1.0.0"></a>
  <a href="https://github.com/iangelmanuel/xlr8/actions/workflows/ci.yml"><img src="https://github.com/iangelmanuel/xlr8/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT License"></a>
  <img src="https://img.shields.io/badge/platforms-Windows%20%7C%20Linux%20%7C%20macOS-lightgrey" alt="Platforms">
</p>

---

`xlr8` combines a high-throughput `wgpu` terminal with command blocks, a
built-in multiline input editor, mosaic workspaces, a file explorer and code
editor with diagnostics, Git source control, session persistence, a built-in
localhost browser, and usage/AI stats — all native, local-first, and
hot-reloaded from plain JSON.

## Showcase

<!-- Capture and place hero-mosaic.png, editor-diagnostics.png, source-control-browser.png, and demo.gif in assets/screenshots/ before tagging v1.0.0 -->

| TUI drawing & sharp text | Modern pure-black UI |
| --- | --- |
| ![TUIs with built-in drawing characters](docs/images/spec-11/tuis-after.png) | ![xlr8 workspace](docs/images/spec-12/after/window-dark-100.png) |

| Settings & Theme Gallery | Keybindings & `config.json` |
| --- | --- |
| ![Settings](docs/screenshots/settings.png) | ![Keybindings](docs/screenshots/keybindings.png) |

See [`assets/screenshots/`](assets/screenshots/README.md) for the `v1.0.0`
release capture checklist.

## Features

### Fast GPU Terminal & Rendering
- **`wgpu` GPU renderer:** instanced glyph atlas and SDF UI primitives, damaged-line redraws only, `p99 < 2 ms` under 100 MB PTY load, and zero redraws / ~0 % CPU at rest ([`docs/PERFORMANCE.md`](docs/PERFORMANCE.md)).
- **Complete VT & keyboard support:** truecolor, 256/16 colors, 5 underline styles (`SGR 58`), CJK/wide characters, combining marks, font fallback, kitty keyboard protocol, `win32-input-mode` on Windows, clickable URLs (`OSC 8`), and mouse support for TUIs (`vim`, `htop`, Claude Code, Codex CLI).
- **Gap-free TUI art:** box drawing, block, sextant, smooth mosaic, octant, Braille, and Powerline glyphs drawn procedurally at exact cell dimensions (`font.builtin_box_drawing`).

### Command Blocks, Input Editor & Smart Completion
- **Command blocks:** non-invasive shell integration (`pwsh`, Windows PowerShell 5.1, `bash`/Git Bash, `zsh`, `fish`) without touching your dotfiles — each command becomes a navigable block with `cwd`, git branch, duration, exit badge, sticky header, and quick actions ([`docs/shell-integration.md`](docs/shell-integration.md)).
- **Multiline input editor:** fixed bottom card with lexical syntax highlighting, undo/redo, selection, and automatic hand-off to running commands and full-screen TUIs.
- **Instant local completion & history:** frecency-ranked persistent history (exit code `0` only; leading space stays private), ghost text (`→`/`End`, `Ctrl+→`), single-press `Tab` completion (executables, directories, git branches, `npm`/`pnpm`/`yarn`/`bun` scripts, `make` targets, `cargo` subcommands), and fuzzy `Ctrl+R` search.

### Workspaces, Sessions & Built-in Tools
- **Mosaic, groups & detachable windows:** tile terminals side by side in rounded windows, organize them into groups (`Ctrl+Shift+G`), pop any terminal, editor, diff, or tools panel out into its own OS window (multi-monitor friendly), and drag it back to dock.
- **Session persistence & safe close:** automatically restores windows, tabs, groups, open files/diffs, and colored scrollback snapshots off the UI thread; closes running processes gracefully with `Ctrl+C` ([`docs/sessions.md`](docs/sessions.md)).
- **Files explorer & multi-tab code editor:** lazy `.gitignore`-aware file tree with fuzzy 50k-file search, full CRUD (create, rename, duplicate, trash/delete, drag & drop), 53 colored file/folder icons, multi-tab editing with ~200 syntax grammars, Find & Replace, atomic save, instant local validation (JSON/JSONC/TOML/YAML), external CLI linters (`biome`, `eslint`, `tsc`, `ruff`, `cargo check`), collapsible Problems tray (`F8` / `Ctrl+Shift+M`), stdin/stdout formatting (`Shift+Alt+F`), and local word completion (`Ctrl+Space`) ([`docs/editor.md`](docs/editor.md)).
- **Source Control (`Ctrl+Shift+X`):** stage/unstage/discard by file or hunk, commit/amend/undo, branch picker, sync/pull/push/fetch, stashes, merge/rebase conflict view, tags, remotes, visual commit graph, GitHub publish via `gh`, and optional AI commit messages via OpenRouter with OS keyring storage ([`docs/source-control.md`](docs/source-control.md)).
- **Built-in localhost browser (`Ctrl+Shift+B`):** docked or floating webview (`WebView2` / `WKWebView` / `WebKitGTK`) that auto-detects local dev servers in your tabs, reloads on restart, and includes DevTools (`F12`), console error badge, and responsive viewports.
- **Stats & AI usage:** local command analytics plus token/cost/task tracking from local Claude Code, Codex CLI, Gemini CLI, and OpenCode logs — nothing leaves your machine.
- **Settings center & themes (`Ctrl+,`):** GUI for every `config.json` option, 10 bundled themes (including Vercel Docs Geist syntax in `xlr8 Dark`/`Light`), live theme editor, keybinding editor, `config.json` editor with schema validation, and single-file `--export-settings` / `--import-settings` ([`docs/configuration.md`](docs/configuration.md), [`docs/themes.md`](docs/themes.md)).

## Installation

Download the latest release from [**GitHub Releases**](https://github.com/iangelmanuel/xlr8/releases/latest) and verify checksums against `SHA256SUMS.txt`.

### Windows (`x86_64`)

- **Installer (recommended):** download `xlr8-v1.0.0-windows-x86_64.msi` and run it. Installs to `Program Files\xlr8`, adds a Start Menu shortcut, optionally adds `xlr8` to `PATH`, and provides a clean uninstaller.
- **Portable:** download `xlr8-v1.0.0-windows-x86_64.zip`, extract anywhere, and run `xlr8.exe`.

### macOS (Apple Silicon & Intel — Universal)

1. Download `xlr8-v1.0.0-macos-universal.dmg`, open it, and drag **xlr8.app** into **Applications**.
2. **Unsigned app (Gatekeeper):** `v1.0.0` is not yet notarized with an Apple Developer ID. Before opening the first time, run:
   ```bash
   xattr -cr /Applications/xlr8.app
   ```
   Alternatively, right-click **xlr8.app** in `/Applications` → **Open** → **Open**. See [`docs/FAQ.md`](docs/FAQ.md) for details.

### Linux (`x86_64`)

Linux release binaries include the built-in browser panel, which requires `libwebkit2gtk-4.1-0` and `libgtk-3-0` at runtime.

- **Debian / Ubuntu (`.deb`):**
  ```bash
  sudo apt install ./xlr8_1.0.0_amd64.deb
  ```
- **AppImage:**
  ```bash
  chmod +x xlr8-v1.0.0-linux-x86_64.AppImage
  ./xlr8-v1.0.0-linux-x86_64.AppImage
  ```
- **Tarball (`.tar.gz`):**
  ```bash
  tar -xzf xlr8-v1.0.0-linux-x86_64.tar.gz
  ./xlr8-v1.0.0-linux-x86_64/xlr8
  ```

### Build from Source

Requires **Rust 1.85+** (MSRV `1.85`, edition `2024`).

On Debian/Ubuntu, install windowing and WebKitGTK dev headers first:
```bash
sudo apt-get update
sudo apt-get install -y \
  libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev \
  libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev
```

Then build and run:
```bash
cargo build --release
./target/release/xlr8
```

To build on Linux without WebKitGTK/GTK3 (the Browser button falls back to your system browser):
```bash
cargo build --release --no-default-features
```

Useful CLI flags:
```bash
xlr8 --list-profiles              # List detected and custom shell profiles
xlr8 --profile "Git Bash"         # Launch a specific profile
xlr8 --export-settings s.json     # Export config, themes, history & stats
xlr8 --import-settings s.json     # Import settings (backs up existing files)
xlr8 --bench perf                 # Run built-in performance profile
```

## Key Shortcuts

All shortcuts can be customized in **Settings › Keybindings** or `config.json`. See [`docs/shortcuts.md`](docs/shortcuts.md) for the complete reference.

| Action | Windows / Linux | macOS |
| --- | --- | --- |
| New terminal / with profile | `Ctrl+Shift+T` / `Ctrl+Shift+N` | `Cmd+T` / `Cmd+Shift+N` |
| Close terminal / reopen closed | `Ctrl+Shift+W` / `Ctrl+Alt+T` | `Cmd+W` / `Cmd+Shift+T` |
| New group | `Ctrl+Shift+G` | `Cmd+Shift+G` |
| Next / previous tab / tab 1–9 | `Ctrl+Tab` / `Ctrl+Shift+Tab` / `Ctrl+1..9` | `Ctrl+Tab` / `Ctrl+Shift+Tab` / `Cmd+1..9` |
| Sessions / Tools panel | `Ctrl+B` / `Ctrl+Alt+B` | `Cmd+B` / `Cmd+Option+B` |
| Source Control / Files / Browser | `Ctrl+Shift+X` / `Ctrl+Shift+E` / `Ctrl+Shift+B` | `Cmd+Shift+X` / `Cmd+Shift+E` / `Cmd+Shift+B` |
| Command Palette / Settings | `Ctrl+Shift+P` / `Ctrl+,` | `Cmd+Shift+P` / `Cmd+,` |
| Copy / Paste | `Ctrl+Shift+C` (or `Ctrl+C` w/ sel) / `Ctrl+V` | `Cmd+C` / `Cmd+V` |
| Terminal search / History search | `Ctrl+Shift+F` / `Ctrl+R` | `Cmd+F` / `Ctrl+R` |
| Previous / next command block | `Ctrl+↑` / `Ctrl+↓` | `Cmd+↑` / `Cmd+↓` |
| Editor: Save / Find & Replace / Go to line | `Ctrl+S` / `Ctrl+H` / `Ctrl+G` | `Cmd+S` / `Cmd+Option+F` / `Cmd+L` |
| Editor: Next problem / Problems tray | `F8` (`Shift+F8`) / `Ctrl+Shift+M` | `F8` (`Shift+F8`) / `Cmd+Shift+M` |
| Editor: Format / Word completion | `Shift+Alt+F` / `Ctrl+Space` | `Shift+Option+F` / `Ctrl+Space` |
| Diff: Inline vs side-by-side / Hunks | `Alt+V` / `F7`, `Shift+F7` | `Option+V` / `F7`, `Shift+F7` |
| Open in external editor | `Ctrl+Shift+O` | `Cmd+Shift+O` |
| Zoom in / out / reset | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | `Cmd+=` / `Cmd+-` / `Cmd+0` |

## Documentation

- [Configuration (`config.json` & Settings)](docs/configuration.md)
- [Themes (`theme.json` & Sharing)](docs/themes.md)
- [Keyboard Shortcuts](docs/shortcuts.md)
- [Shell Integration & Command Blocks](docs/shell-integration.md)
- [Built-in Code Editor & Files Explorer](docs/editor.md)
- [Source Control (Git & AI Commits)](docs/source-control.md)
- [Sessions, Safe Close & Built-in Browser](docs/sessions.md)
- [Design System](docs/design.md)
- [Performance & Benchmarks](docs/PERFORMANCE.md)
- [FAQ & Troubleshooting](docs/FAQ.md)
- [Roadmap](docs/ROADMAP.md) & [Changelog](CHANGELOG.md)

## Contributing & Community

- [Contributing Guide](CONTRIBUTING.md)
- [Code of Conduct](CODE_OF_CONDUCT.md)
- [Security Policy](SECURITY.md)
- [Third-Party Licenses](THIRD_PARTY_LICENSES.md)

## License

[MIT](LICENSE)
