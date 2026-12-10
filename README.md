<p align="center"><img src="assets/logo/xlr8-256.png" width="128" height="128" alt="xlr8 logo"></p>

# xlr8

> **accelerate**, shortened. A blazing fast, GPU-accelerated, all-in-one terminal written in Rust.

![version](https://img.shields.io/badge/version-0.22.0-blue) ![status](https://img.shields.io/badge/status-early%20development-orange) ![license](https://img.shields.io/badge/license-MIT-blue) ![platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20Linux%20%7C%20macOS-lightgrey)

## Goals

- **Speed first.** GPU rendering (`wgpu`), minimal keypress-to-pixel latency, zero CPU at rest. When a feature and performance conflict, performance wins.
- **Everything a terminal should do**, with a modern UI: command blocks, its own input editor, tabs and a sidebar, a search bar.
- **Built for daily dev and AI work.** Runs Claude Code, Codex CLI and any TUI natively. Shows git status, has a full Files explorer with colored language icons, a built-in multi-tab code editor and diff viewer, and a built-in browser for your localhost, docked or floating.
- **Fully customizable.** `config.json` for preferences, `theme.json` files for themes, both hot-reloaded and easy to share.
- **Cross-platform:** Windows (ConPTY), Linux and macOS.

## Status

`v0.22.0`: built-in editor diagnostics, external CLI linters, collapsible Problems tray, stdin/stdout document formatting and local word completion (`lint-worker`, JSON/JSONC/TOML/YAML + unclosed delimiters, Biome/ESLint/`tsc`/Ruff/`cargo check`, `rustfmt`/`biome`/`prettier`/`ruff format`/`gofmt`, `F8`, `Shift+Alt+F`, `Ctrl+Space`); performance, memory/VRAM and startup optimization pass plus instant
single-press `Tab` directory completion (`--bench perf`, lazy background
workers, zero-alloc `TextCache`, 2× faster editor scrolling, smaller release
binary); a built-in multi-tab code editor with local coding aids, atomic save,
the Vercel Docs Geist syntax palette in `xlr8 Dark` and `xlr8 Light`, and a full
Files explorer (create, rename, duplicate, trash/permanent delete, drag & drop)
with colored file and semantic-folder icons; terminals, files, diffs and the
tools panel in windows of their own (another monitor too, docked back by
dragging them onto xlr8), Settings in the terminals' place, a closer default
zoom and a round of fixes; a full Source Control panel (stage by file or hunk,
commit, branches, sync, stashes, merges and rebases, tags, remotes, a commit
graph, publishing to GitHub and AI commit messages through OpenRouter);
terminals side by side in a mosaic of rounded windows, organized in groups,
files and diffs in their own window, one tools panel with Source Control, Files
and the browser as tabs, reopening closed terminals with their output, and
session menus; a pure black, neutral grey interface with side panels you place
at the left or the right, the tools' real logos and a Stats view; a terminal
that remembers its tabs and their output, closes safely with `Ctrl+C`, previews
your local servers in its own browser panel (docked or floating) and notifies
you, with a file explorer, git diffs and «Open in editor», its own design system
and window decorations, a multi-session terminal with navigable command blocks,
a built-in multiline input editor (that steps aside for running commands and
TUIs) with history-based suggestions, `Tab` completion and usage statistics, a
settings center (every option, a theme gallery and editor, a keybinding editor,
a live `config.json` editor and export/import), horizontal tabs, a resizable
collapsible sidebar, configurable shortcuts, a fuzzy command palette, xlr8's own
GPU UI toolkit, live git status, shell integration, automatic/custom shell
profiles and its own box drawing, block, mosaic, Braille and Powerline
characters:

- **Editor diagnostics, CLI linters, formatting & word completion (v0.22):**
  instant in-process syntax validation (~200 ms debounce on a lazily spawned
  `lint-worker`) for JSON, JSONC, TOML, YAML and unclosed delimiters;
  auto-detected external CLI linters on save (`biome`, `eslint`, `tsc`, `ruff`,
  `cargo check`, preferring local `node_modules/.bin/` and `.venv`, plus custom
  `code_editor.linters` with `regex` parsing, 30 s timeout and automatic
  cancellation); wavy underlines, gutter severity markers, hover tooltips,
  clickable `✕ N  ⚠ M` status counter, `F8` / `Shift+F8` cyclic navigation, and
  a collapsible, resizable **Problems** tray (`Ctrl+Shift+M` / `Cmd+Shift+M`)
  with `All`/`Errors`/`Warnings` filters; stdin/stdout document formatting
  (`Shift+Alt+F` / `Shift+Option+F`, optional `code_editor.format_on_save`,
  single-step `Ctrl+Z` undo); and in-memory word completion (< 1 ms on 10,000
  lines, auto-triggered after ≥ 2 chars or `Ctrl+Space`, floating 8-row popup).
  See [`docs/editor.md`](docs/editor.md).

- **Performance, resource efficiency & instant `Tab` completion (v0.21):**
  single-press `cd <Tab>` on uncached directories (auto-resolves when
  `suggest-worker` finishes, directory-only filtering for
  `cd`/`pushd`/`rmdir`/`Set-Location`, live prefetch on `/` and `\`, priority
  worker queue), zero-allocation `TextCache` with 2,048-entry LRU eviction,
  O(1) code-viewer run builder (2× faster 10k-line scroll p99), lazy worker
  threads (`clipboard`, `scm-worker`, `settings-worker`, deferred `path-index`
  and `suggest-worker`), `GlyphAtlas` VRAM shrinking and lock-free block
  rendering, `schemars` moved to dev-dependencies, compact JSON history/stats,
  `XLB1`-compressed logo mark, and the new `xlr8 --bench perf` suite. See
  [`docs/PERFORMANCE.md`](docs/PERFORMANCE.md).

- **Code editor, Files CRUD, Vercel Docs syntax & colored icons (v0.20):**
  opening files creates internal tabs inside the group's editor window
  (`Ctrl+Tab` / `Ctrl+Shift+Tab`, `Ctrl+W`, middle-click, drag to reorder, `●`
  unsaved dot, restored in `session.json`). Full editing on a line-based buffer
  with auto-close pairs, auto-indent, `Tab`/`Shift+Tab`, `Ctrl+/` comments,
  matching brackets, `Alt+↑/↓` move & `Shift+Alt+↓` duplicate lines, Find &
  Replace (`Ctrl+H` / `Cmd+Option+F`, single and one-undo Replace All),
  incremental syntax re-highlighting, atomic `Ctrl+S` / `Ctrl+Shift+S` save
  preserving `LF`/`CRLF` and UTF-8 BOM, optional auto-save, non-blocking
  «Changed on disk» / «Deleted on disk» banners, dirty-close confirmation, and
  `Read-only` mode for files over 5 MB / 100,000 lines and Git Output. `xlr8
  Dark` and `xlr8 Light` use the Vercel Docs Geist syntax palette with three new
  optional `ui.syntax` tokens (`tag`, `property`, `operator`). The **Files**
  panel gains New File (including nested paths), New Folder, inline Rename
  (`F2`), Duplicate, Move to Trash (`Delete`), permanent delete
  (`Shift+Delete`), drag & drop moving with 500 ms hover auto-expand, and 53
  bundled colored `XLB1` file and semantic-folder icons with dark/light
  variants. Configured under `code_editor` in `config.json` and **Settings ›
  Files › Code Editor**. See [`docs/editor.md`](docs/editor.md).

- **Windows of their own (v0.19):** the picture-in-picture button in the
  header of a terminal, a file or diff window or the tools panel moves it to a
  separate system window; the same button, its close button or dropping it on
  the «Drop here to dock» zone of the main window brings it back.
- **Source Control (v0.18):** the tools panel's Source Control tab
  (`Ctrl+Shift+X`) manages the focused terminal's repository with the git
  command line (hooks, signing and credential helpers as in your terminal):
  stage, unstage and discard files or single hunks, commit from a wrapping
  message box (amend, undo, Commit & Push / Sync, smart commit; with nothing
  left to commit the button becomes «Sync Changes N↑»), a branch picker with fuzzy search,
  pull / push / fetch / sync with `↓N ↑M`, stashes, merges and rebases with a
  conflicts section, tags, remotes, and a commit graph with lanes, badges and
  per-commit diffs. Publish a repository to GitHub with `gh`, clone or
  initialize one. The `✦` button writes the commit message with the
  OpenRouter model you choose (the key lives in the OS keyring; secret-looking
  files are sent by name only). Every git command is logged in **Git
  Output**. The tools panel can now be dragged as wide as the window
  allows. See [`docs/source-control.md`](docs/source-control.md).
- **Mosaic and tools panel (v0.17):** every terminal shows at once, tiled
  automatically in rounded windows with a gap between them; click one to
  focus it, drag its header to move it, drag the gutters to resize, maximize
  it from its header. Terminals live in groups (`Ctrl+Shift+G` creates one;
  the Sessions panel lists them). Files and diffs open in their own window
  next to the terminal (one of each per group). Changes, Files and the browser are tabs of one side panel
  (`Ctrl+Shift+X`, `Ctrl+Shift+E`, `Ctrl+Shift+B`; `Ctrl+Alt+B` shows or hides
  it). `Ctrl+Alt+T` reopens the last closed terminal with its output; right
  click a session to rename, duplicate, restart, move or close it; the status
  line's folder opens the file manager and «Open with» lists your editors;
  `Ctrl+=`/`Ctrl+-` zoom the whole interface.
- **Visual redesign (v0.16):** xlr8 Dark is pure black (`#000000`) with
  neutral greys (no blue or warm tint), white text and the input in `#ffffff`,
  descriptions in a light grey; xlr8 Light is its exact counterpart. The top
  bar holds the navigation — **Sessions**, **Files**, **Changes**, **Stats**,
  **Browser**, **Settings** — and each of Sessions, Files and Changes is a
  side panel you can open together, side by side, and move to the left or the
  right (its header's button); widths and sides are saved with the session.
  The Sessions panel runs the full height of the window; the shell, folder and
  branch line floats under the terminal, without a bar. `+` always opens the
  menu of every terminal. Sessions, the status line, the profile menu and
  Stats show the tools' official logos in their own colors (Claude, Gemini,
  OpenAI, Codex, Copilot, Cursor, Node, Bun, pnpm, Python, Rust, Go, Docker,
  PowerShell…). **Stats** is a full view in the terminal's place with
  Overview, Commands, AI usage, Models and **Tasks** (prompts sent to the
  agents, against their tokens and cost), every value with details on hover.
  Hovered buttons turn blue. `Ctrl+V` pastes on Windows and Linux (and sends
  `^V` when the clipboard holds an image). A new logo, with app, web and
  social assets in [`assets/logo/`](assets/logo/).
- **Sessions, safe close, built-in browser & notifications (v0.15):** reopening
  xlr8 brings back the window, the sidebar and every tab — profile, folder,
  title, open file or diff and its output with colors, dimmed under a
  `Session restored` band, with its command blocks
  ([`docs/sessions.md`](docs/sessions.md)). Saved off the UI thread at most
  every 10 s, one file per tab, only the new lines converted; a crash loses
  at most 10 s. Closing the window or a tab stops what runs with `Ctrl+C`
  (twice, then kills at 1.5 s) instead of killing it, and the blocks it
  stopped say so when restored, with `Rerun`. A **built-in browser**
  (`Ctrl+Shift+B`) docks on the right of the terminal or floats over it:
  type a port (`3000`) or a URL, pick one of the local servers xlr8 detected
  in your tabs (`localhost`, `127.0.0.1`, `0.0.0.0`, `[::1]`), and get
  development helpers — reload when the server restarts, a console error
  badge, DevTools (`F12`), Mobile/Tablet viewports, zoom, `Ctrl+click` on a
  local URL to open it there. **Files** and **Changes** can float too. `OSC 9` / `OSC 777` and commands over 10 s notify on the
  desktop, flash the taskbar and mark the tab when you are not looking at
  it. A new Settings page, **Session**, holds it all.
- **Files, viewer & diff (v0.14):** the sidebar switches between Sessions,
  **Files** and **Changes** (`Ctrl+Shift+E` / `Cmd+Shift+E`). Files is a lazy
  tree of the tab's folder that respects `.gitignore`, with git badges, a
  fuzzy filter over up to 50,000 paths and a watcher that keeps it current;
  Changes lists what changed against `HEAD`, staged and unstaged, with
  `+N −M` (`Ctrl+Shift+G` / `Cmd+Shift+G`). Files open in place of the
  terminal in a read-only viewer with syntax highlighting (about 200
  grammars, colored by your theme), find, go to line and copy; changes open
  as a diff, inline or side by side (`Alt+V`), with changed words marked,
  folded context and hunk navigation (`F7`, `]`/`[`). `Ctrl+Shift+O` /
  `Cmd+Shift+O` opens the file at its line, or the folder, in VS Code,
  Cursor, Zed, Sublime Text, a JetBrains IDE, Neovim, Vim or Helix — detected
  for you, or your own command. A right click reveals any file in Explorer,
  Finder or your Linux file manager.

- **Design system & polish (v0.13):** one visual language for every surface
  — spacing, radii, three elevation levels, a type scale and motion tokens
  ([`docs/design.md`](docs/design.md)) — with shared components (buttons,
  chips, badges, keycaps, empty states, one scrollbar). xlr8 draws its own
  title bar on Windows and Linux (tabs in it, window buttons, drag, resize,
  Windows 11 snap layouts; `window.decorations: "native"` for the system one).
  Blocks have a one-row header with local time and a status badge, a red
  accent when they fail and floating actions; the input editor is a floating
  card with chips; overlays fade and rise in; smooth scrolling in pixels
  (`ui.smooth_scroll`) and an optional smooth cursor (`ui.smooth_cursor`);
  `ui.animations: "reduced" | "off"`. A welcome screen shows the main
  shortcuts on the first run. Nothing animates at rest.

  | Before (v0.12) | After (v0.13) |
  | -------------- | ------------- |
  | ![Before](docs/images/spec-12/before/window-dark-100.png) | ![After](docs/images/spec-12/after/window-dark-100.png) |

- **Gap-free TUI art:** box drawing, blocks, sextants, smooth mosaics,
  octants, Braille and Powerline characters are drawn in code at the exact
  size of the cell, so the logos of Claude Code, Gemini CLI and Codex CLI,
  btop graphs and Powerline prompts look continuous at any line height and
  scale (`font.builtin_box_drawing`, on by default). Text weight is corrected
  by its color, and the UI is aligned to physical pixels, so 1 px borders stay
  sharp at 125 % and 150 %. Try `scripts/drawing-sample.ps1` or
  `scripts/drawing-sample.sh`.

  | Before (font glyphs) | After (built-in) |
  | -------------------- | ---------------- |
  | ![Before](docs/images/spec-11/logos-before.png) | ![After](docs/images/spec-11/logos-after.png) |

  ![TUIs with built-in drawing characters](docs/images/spec-11/tuis-after.png)

- **Settings center (`Ctrl+,` / `Cmd+,`):** every `config.json` option with
  its own control and a `↺` reset, a font picker limited to installed
  monospace fonts, a profile editor, a keybinding editor that captures the
  combination you press and resolves conflicts, a theme gallery with live
  previews, a theme editor (hex and H/S/V), a `config.json` editor with
  highlighting and live validation, a search across everything, and
  export/import of all your settings with native file dialogs. Changes are
  written to `config.json` (only the key you changed, in your order) and
  applied at once.

  ![Settings](docs/screenshots/settings.png)
  ![Theme gallery](docs/screenshots/themes.png)
  ![config.json editor](docs/screenshots/config-json.png)
  ![Keybindings](docs/screenshots/keybindings.png)

- **Command blocks & virtual scroll:** each command in an integrated shell
  (`pwsh`, `powershell`, `bash`, `zsh`, `fish`) is grouped into a card with
  abbreviated `cwd`, git branch snapshot, timestamp, duration, semantic exit
  code badge, sticky header on tall outputs, scrollback eviction banner, block
  navigation (`Ctrl+↑/↓` / `Cmd+↑/↓`), and quick actions (copy command, copy
  output directly from `alacritty_terminal`, re-run, collapse/expand) — with
  zero cell duplication and O(log N) visibility even on 100,000-line blocks.
- **Built-in multiline input editor:** fixed bottom panel with compact prompt
  (profile icon, `cwd`, git branch), `Enter`/`Shift+Enter` multiline editing
  (configurable via `editor.submit_on_enter` and `editor.max_height_lines`),
  word movement/deletion, keyboard & mouse selection, clipboard, undo/redo,
  session history (`↑`/`↓` preserving draft), non-blocking lexical syntax
  highlighting (`CommandIndex` on a background thread), and bracketed-paste
  submission. Automatically dims to `"Running · Ctrl+C"` while a command runs
  and hides completely in TUIs (`vim`, `htop`, Claude Code, Codex CLI).
- **Smart history & completion:** a persistent history that only learns from
  commands that succeeded (exit code `0`; a leading space keeps a command
  private), ranked by frecency with a bonus for the current git project. Ghost
  text as you type (`→`/`End` accept, `Ctrl+→` one word), zsh-style `Tab`
  completion (history, `PATH` executables, files and folders, git subcommands
  and branches, `npm`/`pnpm`/`yarn`/`bun` scripts, `make` targets, `cargo`
  subcommands and aliases), `↑`/`↓` across the session and the history, and a
  fuzzy `Ctrl+R` search. All local: no AI, no network, and nothing touches the
  disk on the UI thread.
- **Stats:** a view in the terminal's place (top bar's Stats button) with
  commands run, success rate, durations, a year of activity, the most used
  programs (with their logos) and directories, the slowest commands and
  focused time per day; the tokens, estimated cost, active time and tasks of
  Claude Code, Codex CLI, Gemini CLI and OpenCode (per agent, model, hour and
  day), read from their local logs; every value shows its details on hover. History and statistics are JSON files
  (`history.json`, `stats.json`, `ai_usage.json`) written atomically in the
  background, exportable with `--export-settings`.
- **Sessions that say what runs:** each session shows the official logo of its
  tool or shell (Claude, Gemini, Codex, OpenCode, pnpm, Node, Bash, PowerShell…) and is
  titled by the running command (`Claude Code`, `pnpm dev`) or the shell, with
  its git branch underneath; a search field filters them.
- **Multi-session tabs & sidebar:** open multiple shell sessions in one window
  with non-blocking async spawning (`tab-spawn`) and active-`cwd` inheritance
  (`OSC 7`). Background tabs keep processing PTY output and shell marks without
  triggering grid redraws.
- **Unified top bar & layout modes:** `"both"` (default: tabs appear in the top
  bar when the sidebar is closed), `"tabs"` and `"sidebar"` configured in
  `config.json` (`layout`). Supports inline tab renaming (double-click / `F2`),
  background activity/exit dots, drag-and-drop reordering, middle-click close,
  overflow scroll and a `+` button that opens the menu of every profile.
- **Command palette (`Ctrl+Shift+P` / `Cmd+Shift+P`):** fuzzy search across
  actions (with live shortcut badges), open tabs, visible profiles and themes
  (switched live in memory).
- **Window chrome & UI toolkit:** custom `wgpu` SDF rounded rectangles, shadows,
  cached proportional/mono UI text, embedded Lucide icon subset, hover/tooltip
  states and hot-reloaded `theme` / `ui_scale` / `layout`; xlr8's own title bar
  on Windows and Linux, the transparent titlebar with the system buttons on
  macOS.
- **Status line & git:** under the terminal, the shell's logo and profile, a
  folder icon and the abbreviated `cwd` (`~` + full path tooltip), and live git status (branch or `@oid`, ahead/behind `↑N ↓M`,
  dirty marker, `+N −M` vs HEAD) cached and deduplicated per `cwd` on a
  background thread with zero polling.
- **Toasts:** stackable notifications in the bottom-right corner for config,
  theme and profile warnings/errors, with 5 s auto-dismiss (paused on hover)
  and manual close.
- 10,000 lines of scrollback (configurable) with an accelerated mouse wheel, smooth scrolling and a draggable scrollbar.
- Selection (drag, word, line, block, extend), clipboard, safe paste (bracketed paste,
  a warning before multi-line pastes) and OSC 52 copy.
- Mouse support for TUIs (`vim`, `htop`, `less`); hold Shift to select locally.
- A complete keyboard: modifiers on every key, the kitty keyboard protocol (Shift+Enter
  works in Claude Code and Codex CLI) and win32-input-mode on Windows.
- Clickable links (URLs and OSC 8) with Ctrl+click.
- Search in the output, window titles from the shell, visual bell and focus reporting.

Rendering:

- Glyph atlas and instanced passes; only the lines that change are redrawn, and an idle
  prompt uses no CPU.
- Truecolor, 256 and 16 colors; bold, italic, dim, inverse, hidden, strikethrough and
  five underline styles (with SGR 58 colors).
- Wide (CJK) characters, combining marks, font fallback (Nerd Font symbols if installed)
  and monochrome emoji.
- Block, beam and underline cursors (DECSCUSR), hollow when unfocused, blinking only
  when an app asks for it.
- Sharp text when moving between monitors with different scaling.
- Box drawing, block, mosaic, Braille and Powerline characters drawn in code,
  sized to the cell (`font.builtin_box_drawing`).
- `xlr8 --bench` measures throughput, frame times and the time to the first frame,
  `xlr8 --bench drawing` the same with drawing characters, `xlr8 --bench typing`
  the latency from a key to the frame that shows it and `xlr8 --bench files` the
  file tree, viewer and diff on a 50,000-file repository; results are in
  [`docs/PERFORMANCE.md`](docs/PERFORMANCE.md).

Configuration and profiles:

- `config.json` for font, padding, cursor, scrollback, theme, profiles, shortcuts and
  behavior (copy on select, paste warning, word separators, Option as Meta), applied
  as soon as you save it. A JSON Schema gives autocompletion and validation in your
  editor.
- Ten bundled themes (xlr8 Dark, Light, Mono and Mono Light, Catppuccin Mocha and Latte,
  Dracula, Nord, Gruvbox Dark, Tokyo Night) and your own in `themes/*.json`.
- Automatic shell profile detection (PowerShell, Windows PowerShell, Command Prompt,
  Git Bash and WSL distros on Windows; `bash`, `zsh`, `fish`, `nu` and `$SHELL` on
  Linux and macOS), custom/override/hidden profiles in `config.json`, `default_profile`,
  `xlr8 --profile <name>` and `xlr8 --list-profiles`.
- Non-invasive shell integration for pwsh, Windows PowerShell 5.1, bash (including
  Git Bash), zsh and fish (`OSC 133`, `OSC 633;E` with per-session nonce, `OSC 7`),
  tracking command text, exit codes, line ranges and working directory without
  touching your dotfiles.
- `xlr8 --export-settings <file>` and `xlr8 --import-settings <file>` move all your
  settings and themes as one file (also from the settings screen).

See [`docs/configuration.md`](docs/configuration.md),
[`docs/shortcuts.md`](docs/shortcuts.md),
[`docs/sessions.md`](docs/sessions.md),
[`docs/shell-integration.md`](docs/shell-integration.md) and
[`docs/themes.md`](docs/themes.md).

Set `XLR8_PRESENT_MODE` to `mailbox`, `fifo` or `immediate` to force a present mode.

### Shortcuts

| Action | Windows / Linux | macOS |
| ------ | --------------- | ----- |
| New terminal / with profile | Ctrl+Shift+T / Ctrl+Shift+N | Cmd+T / Cmd+Shift+N |
| Close terminal | Ctrl+Shift+W (or middle click) | Cmd+W (or middle click) |
| Reopen closed terminal | Ctrl+Alt+T | Cmd+Shift+T |
| New group | Ctrl+Shift+G | Cmd+Shift+G |
| Next / previous tab | Ctrl+Tab / Ctrl+Shift+Tab | Ctrl+Tab / Ctrl+Shift+Tab |
| Go to tab 1–9 | Ctrl+1 .. Ctrl+9 | Cmd+1 .. Cmd+9 |
| Rename tab | F2 (or double click) | Cmd+Shift+R (or double click) |
| Sessions panel / tools panel | Ctrl+B / Ctrl+Alt+B | Cmd+B / Cmd+Option+B |
| Changes / Files / Browser tab | Ctrl+Shift+X / Ctrl+Shift+E / Ctrl+Shift+B | Cmd+Shift+X / Cmd+Shift+E / Cmd+Shift+B |
| Open in the external editor | Ctrl+Shift+O | Cmd+Shift+O |
| Viewer: find / go to line / close | Ctrl+F / Ctrl+G / Esc | Cmd+F / Cmd+L / Esc |
| Diff: inline or side by side / next, previous hunk | Alt+V / F7, Shift+F7 | Option+V / F7, Shift+F7 |
| Zoom in / out / reset | Ctrl+= / Ctrl+- / Ctrl+0 | Cmd+= / Cmd+- / Cmd+0 |
| Clear the blocks view / remove the blocks | Ctrl+L / Ctrl+Shift+K | Ctrl+L / Cmd+K |
| Command palette | Ctrl+Shift+P | Cmd+Shift+P |
| Settings | Ctrl+, | Cmd+, |
| Previous / next block | Ctrl+↑ / Ctrl+↓ | Cmd+↑ / Cmd+↓ |
| Copy | Ctrl+Shift+C, or Ctrl+C with a selection | Cmd+C |
| Paste | Ctrl+V or Ctrl+Shift+V | Cmd+V |
| Copy selection / paste | Right click | Right click |
| Paste PRIMARY (Linux) | Middle click | — |
| Search | Ctrl+Shift+F | Cmd+F |
| Search: next older / newer match | Enter / Shift+Enter | Enter / Shift+Enter |
| Search: case / regex | Alt+C / Alt+R | Option+C / Option+R |
| Scroll a page / to top / to bottom | Shift+PgUp/PgDn, Shift+Home/End | same |
| Select word / line / block | Double click / triple click / Alt+drag | same |
| Extend selection | Shift+click | Shift+click |
| Open link | Ctrl+click | Cmd+click |
| Select while an app has the mouse | Shift+drag | Shift+drag |

These are the defaults; copy, paste, search and scroll can be changed or disabled in
`config.json` (see [keyboard shortcuts](docs/configuration.md#keyboard-shortcuts)). On
Linux without a clipboard manager, X11 loses what you copied when xlr8 closes.

The rest is built one spec at a time. See [`docs/ROADMAP.md`](docs/ROADMAP.md) for the
plan and [`CHANGELOG.md`](CHANGELOG.md) for what each version shipped.

## Stack

| Concern             | Crate                                                               |
| ------------------- | ------------------------------------------------------------------- |
| Window / input      | [`winit`](https://crates.io/crates/winit)                           |
| GPU rendering       | [`wgpu`](https://crates.io/crates/wgpu)                             |
| Fonts / shaping     | [`cosmic-text`](https://crates.io/crates/cosmic-text)               |
| Glyph rasterizing   | [`swash`](https://crates.io/crates/swash)                           |
| Glyph atlas packing | [`etagere`](https://crates.io/crates/etagere)                       |
| VT parser / grid    | [`alacritty_terminal`](https://crates.io/crates/alacritty_terminal) |
| PTY (ConPTY / Unix) | [`portable-pty`](https://crates.io/crates/portable-pty)             |
| Clipboard           | [`arboard`](https://crates.io/crates/arboard)                       |
| Opening links       | [`open`](https://crates.io/crates/open)                             |
| Config file watching | [`notify`](https://crates.io/crates/notify)                         |
| Config schemas      | [`schemars`](https://crates.io/crates/schemars)                     |
| File dialogs        | [`rfd`](https://crates.io/crates/rfd)                               |
| Config directories  | [`dirs`](https://crates.io/crates/dirs)                             |
| Mark scanning       | [`memchr`](https://crates.io/crates/memchr)                         |
| Built-in browser    | [`wry`](https://crates.io/crates/wry)                               |

## Build

Requires Rust 1.85+.

```sh
cargo run                        # debug, logs to the console (RUST_LOG=xlr8=debug for more)
cargo run --release              # optimized
xlr8 --list-profiles             # list detected and custom profiles, no window
xlr8 --profile "Git Bash"        # launch a specific profile
xlr8 --export-settings s.json    # write all settings to a file, no window
xlr8 --import-settings s.json    # import them (backups as .bak), no window
```

On Linux you need the usual windowing dev packages (`libxkbcommon-dev`, `libwayland-dev`, X11 libs)
and, for the built-in browser, WebKitGTK (`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`,
`libsoup-3.0-dev`). `cargo build --no-default-features` leaves the browser out
(the Browser button then opens the system browser).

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
