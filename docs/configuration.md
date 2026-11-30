# Configuration

xlr8 reads its preferences from `config.json` and its themes from `themes/*.json`.
Both are plain JSON files, applied as soon as you save them, and documented by a
JSON Schema so editors such as VS Code autocomplete and validate them.

## Where the files are

| OS      | Configuration (`config.json`, `themes/`, schemas) | Data (session, history, stats — future versions) |
| ------- | ------------------------------------------------- | ------------------------------------------------ |
| Windows | `%APPDATA%\xlr8`                                  | `%LOCALAPPDATA%\xlr8`                            |
| Linux   | `$XDG_CONFIG_HOME/xlr8`, or `~/.config/xlr8`      | `$XDG_DATA_HOME/xlr8`, or `~/.local/share/xlr8`  |
| macOS   | `$XDG_CONFIG_HOME/xlr8`, or `~/.config/xlr8`      | `~/Library/Application Support/xlr8`             |

On macOS the configuration lives in `~/.config/xlr8` (like Alacritty, WezTerm and
Ghostty) so it fits in your dotfiles; machine data follows Apple's convention.

On first start xlr8 creates the configuration directory, `themes/`,
`config.schema.json`, `theme.schema.json` and a minimal `config.json`:

```json
{
  "$schema": "./config.schema.json",
  "version": 1
}
```

Only the keys you add are stored, so every other value keeps the default of the
xlr8 version you run. The schemas are rewritten when a new version changes them.

## Example

```json
{
  "$schema": "./config.schema.json",
  "version": 1,
  "font": { "family": "JetBrains Mono", "size": 14, "line_height": 1.25 },
  "theme": "Catppuccin Mocha",
  "behavior": { "copy_on_select": true },
  "keybindings": {
    "open_search": "ctrl+f",
    "macos": { "open_search": "cmd+f" }
  }
}
```

## Keys

Every key is optional. Numbers outside their range are clamped to it.

| Key | Type | Default | Range / values | Effect |
| --- | --- | --- | --- | --- |
| `version` | integer | `1` | ≥ 1 | Format version of the file. |
| `font.family` | string or `null` | `null` | an installed family | `null`: Cascadia Mono or Consolas (Windows), Menlo (macOS), the system monospace font (Linux). A family that is not installed falls back to that list with a warning. |
| `font.size` | number | `15` | 6–72 | Font size in logical pixels (scaled with the display). |
| `font.line_height` | number | `1.2` | 1.0–2.0 | Row height as a multiple of the font size. |
| `font.weight` | integer | `400` | 100–900 | Weight of regular text. |
| `font.bold_weight` | integer | `700` | 100–900 | Weight of bold text. Fonts without that weight get synthetic bold. |
| `ui_scale` | number | `1.0` | 0.5–3.0 | Interface scale. Validated and stored; used from xlr8 0.7. |
| `padding` | number | `4` | 0–64 | Space between the window edge and the text, in logical pixels. |
| `cursor.shape` | string | `"block"` | `"block"`, `"beam"`, `"underline"` | Default cursor shape. Apps can still change it (DECSCUSR). |
| `cursor.blink` | boolean | `false` | | Default blinking. Blinking stops after 5 s without activity. |
| `scrollback_lines` | integer | `10000` | 0–100000 | Lines of history kept above the screen. Lowering it drops the oldest lines at once. |
| `theme` | string | `"xlr8 Dark"` | a theme `name` | Active theme, case-insensitive. An unknown name falls back to xlr8 Dark with a warning. See [themes](themes.md). |
| `default_profile` | string or `null` | `null` | | Shell profile to open. Validated and stored; used from xlr8 0.6. |
| `behavior.copy_on_select` | boolean | `false` | | Copy the selection to the clipboard when you release the mouse button (every OS; on Linux PRIMARY is set as always). |
| `behavior.paste_warn_multiline` | boolean | `true` | | Ask before pasting several lines into an app without bracketed paste. |
| `behavior.option_as_meta` | string | `"none"` | `"none"`, `"both"`, `"left"`, `"right"` | Which Option keys act as Alt/Meta. macOS only; ignored elsewhere. |
| `behavior.word_separators` | string | see below | any characters | Characters that end a word on double-click selection. `" "` selects `a/b.c` whole. |
| `keybindings` | object | `{}` | see below | Shortcut overrides. |

The default `word_separators` is Alacritty's set: comma, `│`, backtick, pipe, colon,
double and single quote, space, tab and the brackets `()[]{}<>`. In JSON:
`` ",│`|:\"' ()[]{}<>\t" ``.

## Keyboard shortcuts

`keybindings` maps an action to a key combination. Only your changes are stored:
anything you leave out keeps its default. `null` disables a shortcut.

| Action | Windows / Linux default | macOS default |
| --- | --- | --- |
| `copy` | `ctrl+shift+c` | `cmd+c` |
| `paste` | `ctrl+shift+v` | `cmd+v` |
| `copy_or_interrupt` | `ctrl+c` (copies with a selection, else sends `^C`) | — |
| `open_search` | `ctrl+shift+f` | `cmd+f` |
| `scroll_page_up` | `shift+pageup` | `shift+pageup` |
| `scroll_page_down` | `shift+pagedown` | `shift+pagedown` |
| `scroll_top` | `shift+home` | `shift+home` |
| `scroll_bottom` | `shift+end` | `shift+end` |

Sections `windows`, `linux` and `macos` override the general map on their OS, so
one file works everywhere:

```json
"keybindings": {
  "open_search": "ctrl+f",
  "copy_or_interrupt": null,
  "macos": { "open_search": "cmd+f" }
}
```

**Combination syntax** (case-insensitive): modifiers joined with `+`, then one key.

- Modifiers: `ctrl`, `shift`, `alt` (alias `option`), `cmd` (alias `super`).
- Keys: `a`–`z`, `0`–`9`, `f1`–`f24`, `pageup`, `pagedown`, `home`, `end`, `insert`,
  `delete`, `up`, `down`, `left`, `right`, `enter`, `tab`, `escape`, `space`,
  `backspace`, `plus`, `minus`, and single punctuation characters (`,`, `.`, `/`…).

Rules:

- The modifiers must match exactly: `ctrl+c` does not fire with Ctrl+Alt+C, so AltGr
  (Ctrl+Alt) never triggers a Ctrl shortcut.
- The key is matched without modifiers, so shortcuts work on any keyboard layout. A
  character typed with Shift counts as its unshifted key: on a US layout `+` is
  Shift+`=`, so write `ctrl+shift+=` (not `ctrl+plus`) for Ctrl+Shift+=.
- An invalid combination or an unknown action is reported and the previous shortcut
  stays. If two actions get the same combination, the first in the table above keeps
  it and the other is reported.
- Scrolling shortcuts only act outside full-screen apps (`vim`, `less`), and Ctrl+C
  without a selection always reaches the shell.

## Hot reload

xlr8 watches the configuration directory and `themes/`. When you save:

- The file is read in the background and the result applies within ~100 ms, without
  restarting: font, padding, theme, cursor, scrollback, word separators, shortcuts
  and behavior.
- A field with the wrong type uses its default, a number out of range is clamped and
  an unknown key is ignored; the rest of the file still applies.
- A syntax error (JSON does not allow comments or trailing commas) rejects the whole
  file and the previous settings stay.
- Errors and warnings appear for 5 s in the bottom row
  (`config.json: <first warning> (+N more)`) and in the log. If the search bar or a
  paste warning is open, they only go to the log.
- Saving without effective changes costs nothing (no redraw).

Fonts installed while xlr8 is running need a restart to be found.

## Export and import

All settings (`config.json` and every theme in `themes/`) can be moved as one
`xlr8-settings.json`:

```powershell
xlr8 --export-settings C:\tmp\xlr8-settings.json
xlr8 --import-settings C:\tmp\xlr8-settings.json
```

```json
{ "format": 1, "app_version": "0.5.0", "config": { … }, "themes": [ { … } ] }
```

- **Export** writes your `config.json` as is (or `{ "version": 1 }` if you have none)
  and every valid theme. A `config.json` with a syntax error stops the export.
- **Import** checks the whole file first (JSON syntax, `format`, the config, a `name`
  in every theme). If anything is wrong it changes nothing. Otherwise it keeps your
  `config.json` as `config.json.bak`, writes each theme to `themes/<name>.json` and
  keeps any file it replaces (same path or same theme `name`) as `.bak`. Field
  warnings are printed but do not stop the import.
- If xlr8 is open, the imported settings apply at once.
- Both commands run without a window, print the result (stdout) or the error (stderr)
  and exit with code 0 or 1. They cannot be combined with each other or with
  `--bench`.

On Windows the release build is a GUI program: PowerShell does not wait for it, so
pipe it to see the output and the exit code in order:

```powershell
xlr8 --export-settings C:\tmp\s.json | Out-Default; $LASTEXITCODE
```

Launched without a console (from Explorer), the operation still runs and sets the
exit code, but there is nowhere to print.
