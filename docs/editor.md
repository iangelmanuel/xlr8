# Built-in Code Editor & Files Explorer

xlr8 includes a lightweight, GPU-rendered multi-tab code editor and a full-featured **Files** explorer (`Ctrl+Shift+E` / `Cmd+Shift+E`). All file reads, atomic writes, tree operations and OS trash deletions run off the UI thread on `fs-worker`, and incremental syntax highlighting runs on `highlight-worker`, keeping idle CPU at 0 %.

## Multi-tab editor

- Opening files from **Files** or **Source Control** adds tabs inside the group's editor window rather than spawning extra mosaic panes.
- Opening a file that is already open activates its existing tab instead of duplicating it.
- Duplicate filenames automatically include their immediate parent folder (for example, `auth/mod.rs` and `db/mod.rs`).
- Tabs display their language icon, filename, an unsaved indicator (`●` when dirty), and a close button (`×`).
- Switch tabs with `Ctrl+Tab` / `Ctrl+Shift+Tab`, reorder by dragging horizontally, scroll overflowing tab strips with the mouse wheel, and close tabs with `×`, middle-click, or `Ctrl+W` (`Cmd+W` on macOS).
- Open tabs and their scroll positions are persisted in `session.json` and restored on startup.

## Editing & local coding aids

- **Cursor & selection:** beam cursor, active-line highlight, mouse click/drag, `Shift+click`, double-click word, triple-click line, `Ctrl+←/→` (`Option+←/→` on macOS) word navigation, smart `Home` (toggles between first non-whitespace character and column 0), `Ctrl+Home`/`Ctrl+End`, and `PgUp`/`PgDn`.
- **Undo & redo:** `Ctrl+Z`, `Ctrl+Y` / `Ctrl+Shift+Z` (`Cmd+Z` / `Cmd+Shift+Z` on macOS) with 400 ms typing coalescing, 500-entry line-delta history, and exact clean-state tracking (undoing back to the saved state clears `●`).
- **Auto-close pairs:** automatically closes `()`, `[]`, `{}`, `""`, `''`, and `` `` `` (configurable via `code_editor.auto_close_brackets`), skips over an existing closing delimiter, deletes empty pairs together on `Backspace`, and wraps the active selection when typing an opening delimiter.
- **Auto-indent & indentation:** `Enter` preserves line indentation (increasing after `{`, `(`, `[`, `:` and splitting `{|}` cleanly across lines); `Tab` / `Shift+Tab` indent and unindent single lines or multi-line selections using `code_editor.tab_size` and `code_editor.insert_spaces`.
- **Comments:** `Ctrl+/` (`Cmd+/`) toggles language-appropriate line (`//`, `#`, `--`, `REM`) or block (`<!-- -->`, `/* */`) comments.
- **Line editing:** `Alt+↑` / `Alt+↓` move lines up or down; `Shift+Alt+↓` duplicates the active line or selected lines.
- **Matching brackets:** highlights matching `()`, `[]`, and `{}` pairs adjacent to the cursor.
- **Find & Replace:** `Ctrl+F` (`Cmd+F`) opens Find; `Ctrl+H` (`Cmd+Option+F`) or the chevron next to Find expands the Replace bar (`Enter` replaces the current match, `Ctrl+Alt+Enter` or `Replace All` replaces every match as a single undo step).
- **Status footer:** shows `Ln / Col` (plus selection count), indentation (`Spaces: N` / `Tabs: N`), line ending (`LF` / `CRLF`), encoding (`UTF-8` / `UTF-8 BOM`), and detected language.

## Saving, external changes & read-only files

- **`Ctrl+S` (`Cmd+S`)** saves the active tab atomically (writes to a temporary file in the same directory and renames it) on `fs-worker`, preserving original `LF`/`CRLF` line endings and UTF-8 BOM, and trimming trailing whitespace when `code_editor.trim_trailing_whitespace` is enabled.
- **`Ctrl+Shift+S` (`Cmd+Shift+S`)** saves all modified tabs across open editor windows.
- **Optional auto-save:** off by default (`code_editor.auto_save: false`) to avoid triggering unexpected hot-reloads while typing; configurable with `code_editor.auto_save_delay_ms` (`300..=10000` ms).
- **External changes:** if an unmodified file changes on disk, it reloads silently while preserving scroll position; if it has unsaved local edits, a non-blocking **Changed on disk** banner appears with `Reload` and `Keep Mine`. If deleted externally while dirty, a **Deleted on disk — Save to recreate** banner appears.
- **Unsaved confirmation:** closing a dirty tab, an editor pane with dirty tabs, or xlr8 itself asks `Save`, `Don't Save`, or `Cancel`.
- **Read-only mode:** files larger than 5 MB or 100,000 lines (opened without highlighting) and the **Git Output** window open read-only with a `Read-only` badge in the header.

## Files panel CRUD, drag & drop, and colored icons

- **Header actions:** New File, New Folder, Collapse All, and Refresh.
- **Inline editing:** creating a file (supporting nested paths like `src/utils/date.ts`), creating a folder, or renaming (`F2`, with stem preselected) shows an inline field inside the tree with a live file/folder icon preview. Newly created files open automatically in the editor.
- **Duplicate & delete:** context menu offers New File, New Folder, Rename (`F2`), Duplicate, Move to Trash (`Delete`), Delete Permanently (`Shift+Delete`), Copy Path, Copy Relative Path, Reveal, and Open in External Editor. Moving to trash uses the OS trash/Recycle Bin (falling back to permanent delete with confirmation if unavailable).
- **Drag & drop:** drag any file or folder onto another folder (or empty tree space for the root) to move it on disk. Hovering over a collapsed folder for ~500 ms expands it automatically; dropping a folder into itself or a descendant is blocked cleanly. Renaming or moving an open file updates its editor tab path without losing unsaved edits.
- **Colored file & semantic folder icons:** bundled multi-layer `XLB1` icon pack (`assets/file-icons/`) with dark and light theme variants for common languages, manifests, lockfiles, configs, and semantic folders (`src`, `components`, `tests`, `docs`, `assets`, `.git`, `node_modules`, `scripts`, `config`, etc.).

## Configuration

All editor options live under `code_editor` in `config.json` (and in **Settings › Files › Code Editor**). See [Configuration](configuration.md#keys) for the full key table.
