#!/usr/bin/env bash
# xlr8 drawing sample (SPEC 11): prints every range of built-in drawing
# characters, a box drawing joins table, a shade gradient, a Braille wave, a
# Powerline prompt and a synthetic logo made of blocks, sextants and octants.
# Everything should look continuous, without gaps between cells.
#
# Usage: bash scripts/drawing-sample.sh   (bash 3.2 or newer)
set -u

# UTF-8 bytes of code point $1 as `printf %b` escapes, appended to $OUT.
OUT=''
put() {
  local cp=$1 o
  if ((cp < 0x80)); then
    printf -v o '\\0%03o' "$cp"
  elif ((cp < 0x800)); then
    printf -v o '\\0%03o\\0%03o' $((0xC0 | cp >> 6)) $((0x80 | (cp & 0x3F)))
  elif ((cp < 0x10000)); then
    printf -v o '\\0%03o\\0%03o\\0%03o' $((0xE0 | cp >> 12)) \
      $((0x80 | (cp >> 6 & 0x3F))) $((0x80 | (cp & 0x3F)))
  else
    printf -v o '\\0%03o\\0%03o\\0%03o\\0%03o' $((0xF0 | cp >> 18)) \
      $((0x80 | (cp >> 12 & 0x3F))) $((0x80 | (cp >> 6 & 0x3F))) $((0x80 | (cp & 0x3F)))
  fi
  OUT+=$o
}
text() { OUT+=$1; }
sgr() { OUT+="\\033[$1m"; }
flush() {
  printf '%b\n' "$OUT"
  OUT=''
}
title() { printf '\n\033[1m%s\033[0m\n' "$1"; }

# --- Every range: 16 per row, spaced and then dense.
table() {
  local name=$1 first=$2 last=$3 cp i
  title "$name (U+$(printf %04X "$first")-U+$(printf %04X "$last"))"
  for ((cp = first; cp <= last; cp += 16)); do
    text "$(printf 'U+%05X  ' "$cp")"
    for ((i = cp; i < cp + 16 && i <= last; i++)); do
      put "$i"
      text ' '
    done
    for ((i = cp + 16; i > last + 1; i--)); do text '  '; done
    text '  '
    for ((i = cp; i < cp + 16 && i <= last; i++)); do put "$i"; done
    flush
  done
}

table 'Box drawing' 0x2500 0x257F
table 'Block elements' 0x2580 0x259F
table 'Sextants, smooth mosaics, eighths' 0x1FB00 0x1FB8B
table 'Octants' 0x1CD00 0x1CDE5
table 'Braille' 0x2800 0x28FF
table 'Powerline' 0xE0B0 0xE0BF

# --- Joins: neighbouring arms must meet pixel for pixel.
title 'Box drawing joins'
cat <<'EOF'
┌──┬──┐ ┏━━┳━━┓ ╔══╦══╗ ╭──┬──╮ ┍━━┯━━┑ ╓──╥──╖ ┌┄┄┬╌╌┐
│  │  │ ┃  ┃  ┃ ║  ║  ║ │  │  │ │  │  │ ║  ║  ║ ┆  ┊  ╎
├──┼──┤ ┣━━╋━━┫ ╠══╬══╣ ├──┼──┤ ┝━━┿━━┥ ╟──╫──╢ ├┈┈┼┉┉┤
│  │  │ ┃  ┃  ┃ ║  ║  ║ │  │  │ │  │  │ ║  ║  ║ ┇  ┋  ╏
└──┴──┘ ┗━━┻━━┛ ╚══╩══╝ ╰──┴──╯ ┕━━┷━━┙ ╙──╨──╜ └╍╍┴┅┅┘
╱╲╱╲╱╲ ╳╳╳╳╳╳ ╴╶╵╷╸╺╹╻ ╼╾╽╿ ┞┟┡┢┦┧┩┪ ┭┮┱┲┵┶┹┺ ╃╄╅╆╇╈╉╊
EOF

# --- Shades: uniform coverage, continuous between cells and rows.
title 'Shades'
for _ in 1 2 3; do
  text '  '
  for cp in 0x20 0x2591 0x2592 0x2593 0x2588 0x2593 0x2592 0x2591 0x20; do
    for _ in 1 2 3 4 5 6; do put "$cp"; done
  done
  flush
done
for _ in 1 2; do
  text '  '
  for ((i = 0; i < 48; i++)); do
    sgr "38;2;$((i * 5));$((80 + i * 3));$((255 - i * 5))"
    put 0x2592
  done
  sgr 0
  flush
done

# --- Braille wave: 60 cells x 4 rows (120 x 16 dots).
title 'Braille wave'
WAVE=(8 6 5 3 2 1 1 0 0 0 1 1 2 3 5 6 8 9 10 12 13 14 14 15 15 15 14 14 13 12 10 9)
DOT=(1 8 2 16 4 32 64 128) # (row, column) -> bit
CELLS=()
for ((i = 0; i < 240; i++)); do CELLS[i]=0; done
for ((x = 0; x < 120; x++)); do
  y=${WAVE[x % 32]}
  idx=$(((y / 4) * 60 + x / 2))
  CELLS[idx]=$((CELLS[idx] | DOT[(y % 4) * 2 + x % 2]))
done
for ((row = 0; row < 4; row++)); do
  text '  '
  sgr '38;2;80;200;255'
  for ((col = 0; col < 60; col++)); do put $((0x2800 + CELLS[row * 60 + col])); done
  sgr 0
  flush
done

# --- Powerline prompt.
title 'Powerline'
segment() { # bg fg text next_bg
  sgr "48;2;$1;38;2;$2"
  text " $3 "
  if [ -n "$4" ]; then sgr "48;2;$4;38;2;$1"; else sgr "49;38;2;$1"; fi
  put 0xE0B0
}
text '  '
segment '31;111;235' '255;255;255' 'xlr8' '46;160;67'
segment '46;160;67' '255;255;255' '~/dev/xlr8' '120;60;170'
segment '120;60;170' '255;255;255' 'main' ''
sgr 0
text '   '
sgr '38;2;31;111;235'
put 0xE0B6
sgr '48;2;31;111;235;38;2;255;255;255'
text ' pill '
sgr '49;38;2;31;111;235'
put 0xE0B4
sgr 0
text '   '
sgr '38;2;46;160;67'
put 0xE0BA
sgr '48;2;46;160;67;38;2;255;255;255'
text ' slant '
sgr '49;38;2;46;160;67'
put 0xE0BC
sgr 0
flush
text '  a '
put 0xE0B1
text ' b '
put 0xE0B1
text ' c   c '
put 0xE0B3
text ' b '
put 0xE0B3
text ' a   '
for cp in 0xE0B5 0xE0B7 0xE0B8 0xE0B9 0xE0BA 0xE0BB 0xE0BC 0xE0BD 0xE0BE 0xE0BF; do
  put "$cp"
  text ' '
done
flush

# --- Synthetic logo (xlr8's own art): one bitmap drawn with half blocks,
# sextants (2x3) and octants (2x4).
LOGO=(
  '........................'
  '..##....##....######....'
  '...##..##....##....##...'
  '....####.....##....##...'
  '.....##.......######....'
  '....####.....##....##...'
  '...##..##....##....##...'
  '..##....##....######....'
  '........................'
  '#######################.'
  '.######################.'
  '........................'
)
px() { [ "${LOGO[$1]:$2:1}" = '#' ]; }

# Octant patterns another character draws: pattern -> code point. The four
# single corner octants (U+1CEA0 block) are not built in: drawn blank.
OCT_SKIP=(0x00 0xFF 0x0F 0xF0 0x55 0xAA 0x05 0x0A 0x50 0xA0 0xA5 0x5A 0xF5 0x5F
  0xAF 0xFA 0x03 0xC0 0x3F 0xFC 0x14 0x28 0x01 0x02 0x40 0x80)
OCT_CHAR=(0x20 0x2588 0x2580 0x2584 0x258C 0x2590 0x2598 0x259D 0x2596 0x2597
  0x259A 0x259E 0x2599 0x259B 0x259C 0x259F 0x1FB82 0x2582 0x1FB85 0x2586
  0x1FBE6 0x1FBE7 0x20 0x20 0x20 0x20)

mosaic() { # rows per cell: 2, 3 or 4
  local rows=$1 y x r c m i below cp
  for ((y = 0; y < 12; y += rows)); do
    text '  '
    sgr '38;2;255;140;40'
    for ((x = 0; x < 24; x += 2)); do
      m=0
      for ((r = 0; r < rows; r++)); do
        for ((c = 0; c < 2; c++)); do
          if px $((y + r)) $((x + c)); then m=$((m | 1 << (r * 2 + c))); fi
        done
      done
      case $rows in
        2) # half blocks per column pair: left/right halves of each cell
          # are drawn as two cells for a 1:1 look.
          for ((c = 0; c < 2; c++)); do
            t=$(((m >> c) & 1)) b=$(((m >> (2 + c)) & 1))
            case "$t$b" in 00) put 0x20 ;; 10) put 0x2580 ;; 01) put 0x2584 ;; 11) put 0x2588 ;; esac
          done
          continue
          ;;
        3)
          case $m in
            0) cp=0x20 ;; 21) cp=0x258C ;; 42) cp=0x2590 ;; 63) cp=0x2588 ;;
            *) cp=$((0x1FB00 + m - 1 - (m > 21) - (m > 42))) ;;
          esac
          ;;
        4)
          cp=''
          below=0
          for ((i = 0; i < ${#OCT_SKIP[@]}; i++)); do
            ((OCT_SKIP[i] == m)) && cp=${OCT_CHAR[i]}
            ((OCT_SKIP[i] < m)) && below=$((below + 1))
          done
          [ -z "$cp" ] && cp=$((0x1CD00 + m - below))
          ;;
      esac
      put "$cp"
    done
    sgr 0
    flush
  done
}

title 'Logo: half blocks'
mosaic 2
title 'Logo: sextants'
mosaic 3
title 'Logo: octants'
mosaic 4
