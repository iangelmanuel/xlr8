# Changelog

All notable changes to this project are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.9.0] - 2026-12-01

### Added

- SPEC 08 — command blocks and built-in multiline input editor:
  - Configuration (`src/config/mod.rs`, `schemas/config.schema.json`): new `"blocks"` (`enabled: true`) and `"editor"` (`submit_on_enter: true`, `max_height_lines: 8`, clamped to `2..=32`) sections with hot reload, JSON Schema updates and unit tests.
  - Minimal single-line prompt in shell integration (`src/shell/integration.rs`, `assets/shell-integration/`): when `blocks.enabled` is `true`, xlr8 injects `XLR8_BLOCKS=1` (unset for child processes) so `xlr8.ps1`, `xlr8.bash`, `zsh/.zshrc` and `xlr8.fish` emit only `OSC 133;A`, `OSC 133;B` and `OSC 7` without multiline/redraw artifacts; setting `blocks.enabled: false` preserves the user's original prompt.
  - Zero-copy command blocks & virtual scroll (`src/blocks/mod.rs`, `src/blocks/render.rs`, `src/renderer/grid.rs`): `BlockViewport` with O(log N) binary-search visibility and `ProjectedRow` rendering directly from `alacritty_terminal`'s grid/scrollback (smooth O(visible rows) scrolling even on 100,000-line blocks without duplicating cells), pre-command banner block, per-block `git_branch` snapshot, sticky header on tall outputs, scrollback eviction banner (`"Output truncated (evicted from scrollback)"`), block selection (`prev_block` / `next_block`: `Ctrl+↑/↓` on Win/Linux, `Cmd+↑/↓` on macOS), and hover/selection header actions (copy command, copy output directly from `Term`, re-run, collapse/expand).
  - Built-in multiline input editor (`src/editor/mod.rs`, `src/editor/highlight.rs`, `src/editor/render.rs`): fixed bottom panel with xlr8's own compact prompt (profile icon, abbreviated `cwd`, git branch), multiline editing (`Enter` / `Shift+Enter`, auto-grow up to `max_height_lines` with internal scroll), word movement/deletion, `Home`/`End`, keyboard & mouse selection (drag, double/triple click), clipboard, undo/redo, session history navigation (`↑`/`↓` preserving draft), non-blocking lexical highlighting backed by a background `PATH` `CommandIndex` (`path-index` thread + per-shell builtins), bracketed-paste multiline submission, and the SPEC 09 `CompletionProvider` extension point (`NullCompletionProvider`, ghost text in `ui.text_muted`, `cursor_pixel_rect()`).
  - Per-tab `InputMode` state machine (`Editor`, `DirectCommand`, `DirectTui`, `Classic`) in `src/tabs.rs` and `src/app.rs`: dims the editor to `"Running · Ctrl+C"` with a quick Stop button while a command runs on the main screen, and hides the editor completely (100 % native grid + direct keyboard/mouse to PTY) in alt-screen, mouse mode or kitty keyboard protocol (`vim`, `htop`, Claude Code, Codex CLI).
  - Updated `docs/configuration.md`, `docs/shortcuts.md`, `docs/shell-integration.md`, `docs/ROADMAP.md` and `README.md`.

### Changed

- `ViewportInsets.bottom` dynamically includes the built-in input editor height in `Editor` and `DirectCommand` modes and drops back to statusbar-only height in `DirectTui` and `Classic` modes.
- Mouse selection (`pixel_to_block_cell`) and incremental search (`SearchState::update_visible_range`) now map seamlessly onto projected rows in blocks view.

## [0.8.0] - 2026-12-01

### Added

- SPEC 07 — multi-session tabs, resizable sidebar, configurable shortcuts and fuzzy command palette:
  - Multi-session management (`src/tabs.rs`, `src/event.rs`, `src/session.rs`): `TabId`-tagged session events, `Tab` and `TabManager` (per-tab `TermSession`, search state, scrollbar, bell, OSC/custom titles, `cwd`, `git_status`, background activity indicator and `Profile`), and non-blocking `TermSession::spawn_async` on a dedicated `tab-spawn` thread. New tabs inherit the active tab's `cwd` (via `OSC 7`) unless the profile specifies an explicit `cwd`. Closing a tab kills its child process immediately; closing the last tab exits the window cleanly.
  - Unified top bar with horizontal tab strip (`src/ui/topbar.rs`): sidebar toggle button (`Icon::PanelLeft`), horizontal tabs with profile icon, title (`custom_title → osc_title → cwd → profile`), background activity/finished dot (`Running`, `Finished { ok }`), close `×` button, middle-click close, double-click / `F2` inline rename, horizontal drag-and-drop reorder, overflow wheel scrolling, and split `+` / `▾` new-tab button.
  - Resizable and collapsible left sidebar (`src/ui/sidebar.rs`): extensible `SidebarSection` contract (`Sessions` in SPEC 07), two-line vertical session rows (icon, title, abbreviated `cwd`, git branch + dirty marker, activity dot, `×`, middle-click, double-click rename, vertical drag-and-drop, scroll, split `+` / `▾`), right-edge resize handle (`160..=480` px logical, capped at 45 % of window width), and 150 ms animated collapse/expand (`AnimKey::SidebarWidth`) with deferred PTY resize once settled.
  - Layout modes in `config.json` (`layout: { mode, sidebar_width, sidebar_open }` with `"both"` default, `"tabs"`, and `"sidebar"`), JSON Schema updated (`schemas/config.schema.json`), hot-reloaded on save, with interactive toggles/resizes kept in memory.
  - Profile dropdown menu (`src/ui/profile_menu.rs`): lists visible SPEC 05 profiles with icon and name, anchored to `▾` / right-click on `+` or `new_tab_with_profile`, navigable with keyboard and mouse.
  - Expanded configurable shortcuts (`src/bindings.rs`): 28 actions with Windows/Linux and macOS defaults (`new_tab`, `new_tab_with_profile`, `close_tab`, `next_tab`, `prev_tab`, `select_tab_1`–`select_tab_9`, `rename_tab`, `toggle_sidebar`, `open_palette`, and reserved `toggle_files`, `open_browser`, `open_in_editor`), `Keymap::combo_label` formatting, conflict detection and unit tests.
  - Command palette (`src/ui/palette.rs`, `Ctrl+Shift+P` / `Cmd+Shift+P`): centered modal with `fuzzy_score` matching across actions (with current shortcut badge), open tabs, visible profiles, and themes (bundled + user `themes/*.json`, applied live in memory without modifying `config.json`).
  - Per-`cwd` caching and deduplication in `GitWorker` (`src/git.rs`), refreshing git branches for both active and background tabs on `cwd` change, command end (`OSC 133;D`) and window focus with zero polling.
  - `docs/shortcuts.md` and updated `docs/configuration.md`.

### Changed

- `ViewportInsets` now includes `left` for the sidebar, subtracted in `TermSize::from_pixels`, `GridLayout`, `Globals.origin[0]`, overlay bar, bell flash, scrollbar and `pixel_to_cell`.
- Background tabs keep reading PTY bytes and `OSC 133`/`7` marks on their own threads without triggering grid rebuilds or redraws on `PtyOutput`.

### Performance

- `xlr8 --bench` (with sidebar, unified top bar and status bar active, `115×37` grid, NVIDIA RTX 4050 Vulkan/Mailbox): `0.884 MB/s`, `frame_mean_ms = 1.22 ms`, `frame_p99_ms = 1.82 ms` — no regression against v0.7.0 and well within SPEC 02's 8 ms budget.
- No new runtime dependencies added.

## [0.7.0] - 2026-12-01

### Added

- SPEC 06 — custom `wgpu` UI toolkit, window chrome and background git status:
  - Instanced UI primitives (`src/ui/primitives.rs`, `ui_rect.wgsl`, `ui_glyph.wgsl`) rendered in the same `wgpu` render pass: SDF rounded rectangles with per-corner radii, border, soft drop shadow and clip rect, plus free-positioned UI glyphs sharing the `GlyphAtlas`.
  - Cached single-line UI text shaping (`src/ui/text.rs`) on `cosmic-text` + `swash` (`Family::SansSerif`, user monospace, and icon font) with ellipsis truncation and scale invalidation.
  - Embedded Lucide icon font subset (`assets/icons/lucide-subset.ttf`, 7.6 KiB, 24 icons, ISC license documented in `assets/icons/LICENSE.md`).
  - Immediate-mode layout helpers (`Row`, `Column`, `Padding`, `Align`), hit-testing (`HitRegion`, `Hovered`/`Pressed`/`Disabled`), automatic cursor icon switching, 400 ms tooltips clamped to the viewport, and demand-driven animations (`next_frame_at() == None` at rest).
  - Top bar (`src/ui/topbar.rs`): displays `OSC 0/2 title → abbreviated cwd → active profile`, plus disabled placeholder buttons (Files, Browser, Settings) with tooltips; on macOS integrates with a transparent titlebar (`titlebar_transparent` + `fullsize_content_view`), reserving space for traffic lights and supporting window dragging.
  - Status bar (`src/ui/statusbar.rs`): active shell profile with icon, abbreviated cwd (`~` + middle-segment shortening + full-path tooltip), and right-aligned git status block (branch or `@short-oid` detached HEAD, ahead/behind `↑N ↓M`, dirty dot, and `+N −M` diff lines vs HEAD) hidden outside git repos.
  - Background `git-worker` thread (`src/git.rs`) running the `git` CLI (`git status --porcelain=v2 --branch` + `git diff --numstat HEAD`, fallback `--cached` on initial repos) with `GIT_OPTIONAL_LOCKS=0`, `CREATE_NO_WINDOW` on Windows, 150 ms debounce, generation-based cancellation, and 2 s timeout. Triggered on startup, command end (`OSC 133;D`), cwd change (`OSC 7`) and window focus — zero polling.
  - Stackable toast notifications (`src/ui/toast.rs`, up to 4 in the bottom-right corner above the status bar) with `Info`/`Warning`/`Error` styles, 5 s auto-dismiss paused on hover, manual `×` close and entrance fade.

### Changed

- Terminal viewport now subtracts `ViewportInsets { top, bottom }` for the top bar and status bar in `TermSize::from_pixels`, `GridLayout`, `Globals` (64-byte aligned), cursor, scrollbar, bell flash and pointer hit-testing.
- Hot-reloading `ui_scale` or `theme` in `config.json` now updates chrome heights, UI fonts, icons, colors, terminal grid size and PTY in place.
- Configuration, theme and unknown `--profile` warnings/errors are now shown as toast notifications instead of `Prompt::Notice` in the overlay row (the overlay row is now dedicated to search and multi-line paste confirmation).

### Performance

- `xlr8 --bench` (with full top bar + status bar chrome active, `112×31` grid): `frame_mean_ms = 2.04 ms`, `frame_p99_ms = 4.47 ms` — well within SPEC 02's 8 ms budget and a single 165 Hz refresh interval (6.06 ms). Details in `docs/PERFORMANCE.md`.
- No new runtime dependencies added (reuses `wgpu`, `cosmic-text`, `swash`, `etagere`, and the system `git` CLI).

## [0.6.0] - 2026-11-30

### Added

- SPEC 05 — shell integration and profiles:
  - Embedded integration scripts (`assets/shell-integration/`) for PowerShell 7 / Windows PowerShell 5.1 (`xlr8.ps1`), bash ≥ 3.2 and Git Bash (`xlr8.bash`), zsh (`zsh/.zshenv`, `.zprofile`, `.zshrc`, `.zlogin`) and fish (`xlr8.fish`), written atomically on demand to `<data_dir>/shell-integration/` without modifying user dotfiles.
  - Non-invasive injection per shell: `-NoLogo -NoExit -Command` for pwsh/powershell (`-Login` on Unix), `--rcfile … -i` with emulated login files (`XLR8_BASH_LOGIN=1`) on macOS/Git Bash and `pwd -W` on Git Bash, `ZDOTDIR` shim restoring the user's `ZDOTDIR` for zsh (`-l` on macOS), and `--init-command` for fish (`-l` on macOS). Wraps existing prompts (Starship, oh-my-posh, custom prompts) instead of replacing them.
  - `OSC 133` (prompt/input/output/end + exit code), `OSC 633;E` (VS Code-escaped command text verified by a per-session 128-bit hex `XLR8_NONCE` removed from child environments) and `OSC 7` (current working directory, filtered to local hostnames).
  - Zero-copy `MarkScanner` (`memchr`) and `LineTracker` on the `pty-reader` thread, feeding an in-memory `CommandLog` ring (up to 10,000 `CommandRecord`s per session) with state tracking (`Running`, `Succeeded`, `Failed`, `Interrupted`), deduplication and eviction detection, plus coalesced `UserEvent::CommandLogChanged` notifications and `TermSession::command_log()` / `cwd()`.
  - Classic mode for `cmd.exe`, WSL, `nu`, unknown shells, `"integration": "off"` and profiles with custom `args`, while keeping the mark parser active for shells that emit `OSC 133`/`7` natively.
  - Automatic profile detection per OS: `PowerShell`, `Windows PowerShell`, `Command Prompt`, `Git Bash` and `WSL: <distro>` (`wsl.exe -l -q`, UTF-16LE, 2 s timeout, excluding `docker-desktop*`, run asynchronously on a `profile-detect` thread) on Windows; `bash`, `zsh`, `fish`, `nu` and `$SHELL` on Linux and macOS.
  - Custom profiles in `config.json` → `profiles` (`name`, `command`, `args`, `env`, `cwd` with `~` expansion, `icon`, `integration`, `hidden`), merged case-insensitively with detected profiles, and active `default_profile` support with JSON Schema updated (`schemas/config.schema.json`).
  - CLI flags: `xlr8 --profile <name>` (with 5 s overlay notice on unknown profiles) and `xlr8 --list-profiles` (no window, `AttachConsole` on Windows).
  - Windowless `SessionNotifier` trait and live integration / PTY behavior tests (real shells, dotfile immutability, resize, Ctrl+C, exit, no orphan processes) across Windows, Linux and macOS CI (`XLR8_REQUIRE_SHELLS`).
  - `docs/shell-integration.md` and the profiles section in `docs/configuration.md`.

### Changed

- `src/shell.rs` is now the `src/shell/` module (`detect`, `integration`, `marks`, `profiles`, `record`, `tracker`).
- Default working directory for profiles without an explicit `cwd` is now the user's home directory instead of inheriting xlr8's process working directory.
- Dependencies: `memchr`, and `libc` on Unix (already in the dependency tree via `portable-pty`).

### Performance

- `xlr8 --bench` shows no regression against v0.5.0: mean 0.808 MB/s vs 0.804 MB/s (100.5 %) and mean frame p99 1.72 ms vs 1.70 ms (101.6 %).
- Shell integration overhead is well within the < 5 ms per prompt budget on Windows: +1.8–2.2 ms on PowerShell 7.7, +1.2–2.7 ms on Windows PowerShell 5.1, and +1.9–2.0 ms on Git Bash (zero forks on the bash prompt path). Details in `docs/PERFORMANCE.md`.
- Startup resolves only the launched profile via `PATH`/`stat` without waiting for `wsl.exe`.

## [0.5.0] - 2026-11-30

### Added

- SPEC 04 — JSON configuration and themes:
  - `config.json` in `%APPDATA%\xlr8` (Windows) or `$XDG_CONFIG_HOME/xlr8` / `~/.config/xlr8` (Linux and macOS): font family, size, line height and weights, padding, cursor shape and blink, scrollback lines, theme, copy on select, multi-line paste warning, Option as Meta (macOS), word separators and keyboard shortcuts. `ui_scale` and `default_profile` are validated and stored for later versions.
  - Tolerant parsing: strict JSON syntax, but a field with the wrong type uses its default, numbers out of range are clamped and unknown keys are ignored, each with a warning. Versioned format (`"version": 1`) with a migration chain; files from a newer xlr8 still load.
  - Themes in `themes/*.json`, found by `name` (case-insensitive); a user theme replaces a bundled one with the same name. Missing colors come from xlr8 Dark or xlr8 Light, depending on `variant`. Tokens for the 16 ANSI colors, foreground, background, cursor, selection, search matches and interface colors.
  - Ten bundled themes: xlr8 Dark (default, the previous palette), xlr8 Light, xlr8 Mono, xlr8 Mono Light, Catppuccin Mocha, Catppuccin Latte, Dracula, Nord, Gruvbox Dark and Tokyo Night. Third-party licenses are in `assets/themes/LICENSES.md`.
  - JSON Schemas (`config.schema.json`, `theme.schema.json`) written to the config directory, so editors autocomplete and validate the files offline; repo copies in `schemas/` are checked by a test.
  - First run, on a background thread: creates the config directory, `themes/`, the schemas and a minimal `config.json` (`$schema` and `version` only).
  - Hot reload: a watcher thread re-reads `config.json` and the themes after each save (25 ms debounce) and the window applies only what changed: font and padding (new metrics, terminal and PTY resize), theme, cursor, scrollback, word separators, shortcuts and behavior. A syntax error keeps the previous settings.
  - Configuration warnings and errors show for 5 s in the overlay row (`config.json: <warning> (+N more)`) and in the log.
  - Configurable shortcuts: `keybindings` overrides the defaults per action (`"open_search": "ctrl+f"`), with `windows`, `linux` and `macos` sections and `null` to disable one. Exact modifier matching on the unmodified key, so AltGr never triggers a Ctrl shortcut.
  - `xlr8 --export-settings <path>` and `xlr8 --import-settings <path>`: all settings in one `xlr8-settings.json`. Import validates the whole file before writing, keeps replaced files as `.bak` and writes atomically. Both run without a window and exit with 0 or 1 (on Windows they attach to the parent console).
  - `docs/configuration.md` and `docs/themes.md`.

### Changed

- The palette is built from the active theme. The overlay row, scrollbar and bell are derived from theme tokens; the bell now flashes the foreground color (`#c9d1d9` in xlr8 Dark) at 10 % instead of white.
- Colors set by applications with OSC 4, 10 and 11 now apply over the theme.
- Font, padding, cursor style, scrollback size and word separators come from `config.json` instead of constants.
- Window shortcuts go through a `Keymap` (one hash lookup per key press) instead of a fixed table.
- Dependencies: `schemars`, `notify` and `dirs`; `Win32_Foundation` and `Win32_System_Console` features of `windows-sys`.

### Performance

- Loading the configuration at startup takes about 0.5 ms without a config directory (budget 5 ms); on Windows the home directory is only looked up when `%APPDATA%` or `%LOCALAPPDATA%` is missing, which saves ~4 ms.
- Hot reload applies 31–43 ms after the file is saved (budget 100 ms). Files are read and parsed on the watcher thread; a save without effective changes costs no frame.
- `xlr8 --bench`: 0.81 MB/s and 1.74 ms frame p99, no regression against v0.4.0. Details in `docs/PERFORMANCE.md`.

## [0.4.0] - 2026-11-30

### Added

- SPEC 03 — complete terminal interaction:
  - Scrollback of 10,000 lines: mouse wheel (3 lines per notch, up to ×4 for fast bursts; touchpads scroll by pixels), Shift+PgUp/PgDn/Home/End, and a thin scrollbar indicator that hides 1 s after the last scroll. Typing returns to the bottom. In full-screen apps without mouse mode the wheel sends arrow keys (`less` scrolls).
  - Selection: drag, double click (word), triple click (line), Alt+drag (block) and Shift+click (extend), highlighted in `#264f78`. Any key sent to the shell clears it.
  - Clipboard on its own thread (`arboard`): Ctrl+Shift+C / Ctrl+Shift+V (Cmd+C / Cmd+V on macOS); Ctrl+C copies when there is a selection and interrupts otherwise; right click copies a selection or pastes. Linux: selecting copies to PRIMARY and middle click pastes it.
  - Paste: line breaks become `\r`; bracketed paste wraps the text and strips `ESC` and `^C` from it; without bracketed paste, a multi-line paste asks first (`Paste N lines? Enter: paste · Esc: cancel`). Pastes over 64 KiB are written from a background thread.
  - OSC 52 copy (write-only; clipboard reads are ignored).
  - Mouse reporting for TUIs: modes 1000/1002/1003 with the normal, UTF-8 (1005) and SGR (1006) encodings, wheel (vertical and horizontal) and modifiers. Shift forces local selection and scrolling.
  - Full keyboard: xterm modifiers on arrows, Home/End, Insert/Delete, PgUp/PgDn and F1–F12; Shift+Tab, Ctrl+Space, Ctrl+Backspace, Alt+Backspace, Ctrl+symbols, Alt as Meta (Option composes text on macOS), application keypad.
  - kitty keyboard protocol with all five flags when an app enables it (Shift+Enter → `CSI 13;2u`).
  - win32-input-mode on Windows when ConPTY asks for it (`CSI ?9001h`): every key and modifier goes as a Windows key event, like Windows Terminal.
  - Focus reporting (mode 1004).
  - Links: URLs and OSC 8 hyperlinks are underlined while Ctrl (Cmd) is held over them and open with Ctrl+click (Cmd+click). Only `http`, `https`, `mailto` and `file` open.
  - Search in the output with Ctrl+Shift+F (Cmd+F): incremental, newest to oldest over the scrollback, Enter / Shift+Enter to move with wrap-around, Alt+C for case and Alt+R for regex, matches highlighted, invalid regex in red, `No matches`.
  - Window title from OSC 0/2 (`xlr8` when empty or reset).
  - Visual bell: a 100 ms flash.
  - Text pointer over the grid, hand pointer over an active link.
  - Overlay row over the last line of the window, used by the search bar and the paste warning.

### Changed

- `src/input.rs` is now `src/input/` with separate xterm, kitty, win32 and mouse encoders that do not depend on platform event types.
- Window shortcuts are defined in `src/bindings.rs`.
- Dependencies: `arboard` (without image support), `open`, and `windows-sys` on Windows.

### Performance

- Scrollback, selection, links and search add no idle cost: links are only detected with Ctrl/Cmd held, search highlights are only computed while the search bar is open, and the scrollbar and bell end with a single redraw.
- Changing the selection, the hovered link or the search highlights rebuilds only the affected rows.
- Search finds a match at the top of a full 10,000-line scrollback in about 17 ms on the reference machine. The 100 MB bench shows no regression against v0.3.0 (see `docs/PERFORMANCE.md`).

## [0.3.0] - 2026-11-30

### Added

- SPEC 02 — high-performance GPU render engine:
  - Own cell renderer in `src/renderer/`: a glyph atlas plus three instanced passes (backgrounds, glyphs, decorations) over fixed per-cell slots.
  - Fonts with `cosmic-text` (fontdb + per-character fallback) rasterized with `swash`: Cascadia Mono → Consolas on Windows, Menlo on macOS, fontconfig `monospace` on Linux, at 15 px with whole-pixel cell metrics.
  - Bold, italic and bold-italic with the real face, or synthetic embolden/skew when the font lacks it.
  - Full color: ANSI 16 (GitHub Dark), the 256-color table and truecolor, for foreground and background.
  - Attributes: dim, inverse, hidden, strikethrough and five underline styles (single, double, curly, dotted, dashed) with their own color (SGR 58).
  - Wide characters span two cells; combining marks are drawn with their base character; emoji draw as monochrome glyphs in the text color.
  - Cursor shapes from DECSCUSR (block, beam, underline), a hollow block when the window loses focus, and blinking only when the app asks for it (530 ms, stops after 5 s idle).
  - Moving the window between monitors with different scaling updates the font size, metrics, grid and PTY.
  - 4 px inner padding.
  - `XLR8_PRESENT_MODE=mailbox|fifo|immediate` forces a present mode.
  - `xlr8 --bench`: dumps a deterministic 100 MB file through the real PTY and writes `xlr8-bench-<unix_secs>.json` (throughput, frame mean/p99/max).
  - `docs/PERFORMANCE.md`: methodology, reference machine and results against Windows Terminal.
  - CI runs on macOS too.

### Changed

- Text is drawn in a non-sRGB surface, so it blends in gamma space like native rasterizers.
- Present mode is Mailbox when available, else Fifo, with a frame latency of 1.
- The terminal shell command is passed to `TermSession::spawn` instead of being fixed inside it.

### Removed

- `glyphon` dependency and the per-row text buffers.

### Performance

- Only the lines the terminal reports as damaged are rebuilt and uploaded; PTY output that changes nothing visible draws no frame, and an idle prompt draws none at all.
- At most one frame per monitor refresh interval.
- Glyph atlas grows by copying (1024² up to 8192²) instead of rasterizing again.
- On the reference machine, frame p99 is under 4.2 ms during a 100 MB dump, and throughput is within 1.1× of Windows Terminal on average (ConPTY is the bottleneck).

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

[Unreleased]: https://github.com/iangelmanuel/xlr8/compare/v0.9.0...HEAD
[0.9.0]: https://github.com/iangelmanuel/xlr8/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/iangelmanuel/xlr8/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/iangelmanuel/xlr8/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/iangelmanuel/xlr8/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/iangelmanuel/xlr8/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/iangelmanuel/xlr8/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/iangelmanuel/xlr8/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/iangelmanuel/xlr8/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/iangelmanuel/xlr8/releases/tag/v0.1.0
