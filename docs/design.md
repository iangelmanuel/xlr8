# Design system

xlr8's interface is drawn by its own GPU toolkit. Since v0.13.0 (SPEC 12) every
surface takes its measures from `src/ui/design.rs`, its motion from `src/ui/anim.rs`,
its colors from the theme's resolved `ui` tokens (`resolve_ui`, see [themes](themes.md))
and its parts from the shared components of `src/ui/widgets.rs`. A surface never picks
its own sizes or colors: a grep in the SPEC 12 spec checks it.

All measures are in logical pixels; `Design::px` (and `Painter::s`, which rounds)
multiplies them by `ui_scale` × the window's scale factor.

## Spacing

Base 4: `SPACE = [0, 2, 4, 8, 12, 16, 24, 32]`. Gaps, paddings and margins are steps of
it: 8 between a chip and the next, 12 around a block, 16 inside a toast, 24 in a dialog.

## Radii and borders

| Token | Value | Use |
| --- | --- | --- |
| `RADIUS_SM` | 4 | keycaps, badges, small hover pills |
| `RADIUS_MD` | 6 | buttons, fields, list rows, tabs |
| `RADIUS_LG` | 10 | blocks, the input editor, popups, menus, dialogs |
| `radius_pill(h)` | `h / 2` | chips, switches, the direct-mode strip |
| `BORDER_HAIRLINE` | 1 | borders and separators (never thinner than one physical pixel) |
| `FOCUS_RING` | 2 | keyboard focus ring, in `focus` |

## States

Over any surface, `foreground` at a fixed opacity: hover 6 %, pressed 10 %, selected
14 % (`StateAlpha`). Selected list rows and blocks use `accent_soft`; disabled text is
`foreground` at 38 %. A focus ring appears only when focus came from the keyboard
(`Ctrl+F` in settings), never on a click; the input editor shows it while it has the
keyboard.

## Elevation

| Level | Surface | Border | Shadow | Scrim | Used by |
| --- | --- | --- | --- | --- | --- |
| 0 | grid background | — | — | — | the terminal |
| 1 | `surface` | hairline, as a separator | — | — | title bar, sidebar, status bar, blocks, settings |
| 2 | `surface_elevated` | hairline | short: 12 blur, 4 down, 28 % | — | input editor, popups, menus, tooltips, toasts, block actions |
| 3 | `surface_overlay` | hairline | long: 32 blur, 12 down, 40 % | `scrim` at 50 % | palette, statistics, welcome |

Shadows use the `shadow` token. Shadows and the scrim are drawn by the SDF rectangle
pipeline already used for every UI rect: no extra render pass.

## Type

The system sans font (`UiFont::Sans`), weights from `fontdb` (the closest available when
the system font lacks one). Line heights are multiples of 4.

| Style | Size | Weight | Line | Use |
| --- | --- | --- | --- | --- |
| `HEADING` | 20 | Semibold | 28 | page titles of full-window screens |
| `TITLE` | 15 | Semibold | 20 | titles of panels and dialogs |
| `BODY` | 13 | Regular | 20 | rows, options, content (`BODY_MEDIUM`, `BODY_STRONG`) |
| `LABEL` | 12 | Medium | 16 | tabs, buttons, block headers (`LABEL_STRONG`) |
| `CAPTION` | 11 | Regular | 16 | metadata, shortcuts, status bar (`CAPTION_MONO`) |
| `MONO` | 13 | Regular | 20 | commands, paths, values (`UiFont::Mono`) |

## Icons

Lucide, in three optical sizes: `ICON_SM` 12 (chips, captions, tabs), `ICON_MD` 16
(buttons, rows), `ICON_LG` 32 (empty states, welcome).

## Chrome heights

Title bar 40, status bar 24, list row 32, compact row (popups, menus) 28, button 28,
text field 32. Other component measures (tab widths, dialog widths, the resize border,
the scrollbar…) are named constants at the end of `design.rs`.

## Motion

| Token | Duration | Use |
| --- | --- | --- |
| `FAST` | 90 ms | hover, press, overlay exits, smooth scroll |
| `BASE` | 160 ms | popups and dialogs appearing, tabs reordering |
| `SLOW` | 240 ms | panels, the sliding tab indicator |
| `CURSOR` | 80 ms | smooth cursor |

Entrances ease out (`ease_out_cubic`), exits ease in, moves ease in and out. Overlays
appear with a fade and a 4 px rise and leave with a fade. `ui.animations`:

- `"on"`: everything above.
- `"reduced"`: only fades, at most 90 ms; no movement, no smooth scroll or cursor.
- `"off"`: everything instant.

Nothing animates at rest: there is no spinner and no looping animation; a copied check
mark goes back with one scheduled wakeup.

## Components

All in `src/ui/widgets.rs`:

- **Buttons**: primary (`accent`, text in `on_accent`), secondary (raised with a
  hairline), ghost, danger (`error`), and the square icon button.
- **Chip**: a pill with an optional 12 px icon and a `CAPTION` label (cwd, branch, last
  command status).
- **Badge**: status in its tone's color over a 14 % tint of it (`✓`, `✗ 2`).
- **Keycap** / **keycaps**: one key, or a whole `Ctrl+Shift+P` shortcut.
- **Switch**, **text field** (with the edit caret and select-all) and **focus ring**.
- **List row**: `accent_soft` when selected, the hover/press overlay otherwise.
- **Tooltip**: level 2, `CAPTION`, fading in.
- **Empty state**: a 32 px icon, a title and a hint; no images.
- **Scrollbar**: one for the grid, the blocks, the palette, the popups, the settings and
  the statistics (`src/ui/scrollbars.rs`): 4 px at rest, 8 px hovered, the thumb drags,
  a press on the track moves one page, and it hides 1 s after the last scroll.

Screenshots of every surface before and after SPEC 12, in both xlr8 themes and at
scales 1.0 and 1.5, are in [`docs/images/spec-12/`](images/spec-12/).
