# xlr8 drawing sample (SPEC 11): prints every range of built-in drawing
# characters, a box drawing joins table, a shade gradient, a Braille wave, a
# Powerline prompt and a synthetic logo made of blocks, sextants and octants.
# Everything should look continuous, without gaps between cells.
#
# Usage: pwsh scripts/drawing-sample.ps1   (or Windows PowerShell 5.1)
# Same output as scripts/drawing-sample.sh.

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$e = [char]27
$sb = New-Object System.Text.StringBuilder

function Put([int]$cp) { [void]$sb.Append([char]::ConvertFromUtf32($cp)) }
function Text([string]$s) { [void]$sb.Append($s) }
function Sgr([string]$p) { [void]$sb.Append("$e[$($p)m") }
function Flush {
    [void]$sb.Append("`n")
    [Console]::Out.Write($sb.ToString())
    [void]$sb.Clear()
}
function Title([string]$s) { [Console]::Out.Write("`n$e[1m$s$e[0m`n") }

# --- Every range: 16 per row, spaced and then dense.
function Table([string]$name, [int]$first, [int]$last) {
    Title ('{0} (U+{1:X4}-U+{2:X4})' -f $name, $first, $last)
    for ($cp = $first; $cp -le $last; $cp += 16) {
        Text ('U+{0:X5}  ' -f $cp)
        for ($i = $cp; $i -lt $cp + 16 -and $i -le $last; $i++) { Put $i; Text ' ' }
        for ($i = $cp + 16; $i -gt $last + 1; $i--) { Text '  ' }
        Text '  '
        for ($i = $cp; $i -lt $cp + 16 -and $i -le $last; $i++) { Put $i }
        Flush
    }
}

Table 'Box drawing' 0x2500 0x257F
Table 'Block elements' 0x2580 0x259F
Table 'Sextants, smooth mosaics, eighths' 0x1FB00 0x1FB8B
Table 'Octants' 0x1CD00 0x1CDE5
Table 'Braille' 0x2800 0x28FF
Table 'Powerline' 0xE0B0 0xE0BF

# --- Joins: neighbouring arms must meet pixel for pixel. Each line is a
# list of code points so the file stays ASCII.
Title 'Box drawing joins'
$joins = @(
    '250C 2500 2500 252C 2500 2500 2510 20 250F 2501 2501 2533 2501 2501 2513 20 2554 2550 2550 2566 2550 2550 2557 20 256D 2500 2500 252C 2500 2500 256E 20 250D 2501 2501 252F 2501 2501 2511 20 2553 2500 2500 2565 2500 2500 2556 20 250C 2504 2504 252C 254C 254C 2510',
    '2502 20 20 2502 20 20 2502 20 2503 20 20 2503 20 20 2503 20 2551 20 20 2551 20 20 2551 20 2502 20 20 2502 20 20 2502 20 2502 20 20 2502 20 20 2502 20 2551 20 20 2551 20 20 2551 20 2506 20 20 250A 20 20 254E',
    '251C 2500 2500 253C 2500 2500 2524 20 2523 2501 2501 254B 2501 2501 252B 20 2560 2550 2550 256C 2550 2550 2563 20 251C 2500 2500 253C 2500 2500 2524 20 251D 2501 2501 253F 2501 2501 2525 20 255F 2500 2500 256B 2500 2500 2562 20 251C 2508 2508 253C 2509 2509 2524',
    '2502 20 20 2502 20 20 2502 20 2503 20 20 2503 20 20 2503 20 2551 20 20 2551 20 20 2551 20 2502 20 20 2502 20 20 2502 20 2502 20 20 2502 20 20 2502 20 2551 20 20 2551 20 20 2551 20 2507 20 20 250B 20 20 254F',
    '2514 2500 2500 2534 2500 2500 2518 20 2517 2501 2501 253B 2501 2501 251B 20 255A 2550 2550 2569 2550 2550 255D 20 2570 2500 2500 2534 2500 2500 256F 20 2515 2501 2501 2537 2501 2501 2519 20 2559 2500 2500 2568 2500 2500 255C 20 2514 254D 254D 2534 2505 2505 2518',
    '2571 2572 2571 2572 2571 2572 20 2573 2573 2573 2573 2573 2573 20 2574 2576 2575 2577 2578 257A 2579 257B 20 257C 257E 257D 257F 20 251E 251F 2521 2522 2526 2527 2529 252A 20 252D 252E 2531 2532 2535 2536 2539 253A 20 2543 2544 2545 2546 2547 2548 2549 254A'
)
foreach ($line in $joins) {
    foreach ($hex in $line.Split(' ')) { Put ([Convert]::ToInt32($hex, 16)) }
    Flush
}

# --- Shades: uniform coverage, continuous between cells and rows.
Title 'Shades'
for ($n = 0; $n -lt 3; $n++) {
    Text '  '
    foreach ($cp in 0x20, 0x2591, 0x2592, 0x2593, 0x2588, 0x2593, 0x2592, 0x2591, 0x20) {
        for ($k = 0; $k -lt 6; $k++) { Put $cp }
    }
    Flush
}
for ($n = 0; $n -lt 2; $n++) {
    Text '  '
    for ($i = 0; $i -lt 48; $i++) {
        Sgr ('38;2;{0};{1};{2}' -f ($i * 5), (80 + $i * 3), (255 - $i * 5))
        Put 0x2592
    }
    Sgr 0
    Flush
}

# --- Braille wave: 60 cells x 4 rows (120 x 16 dots).
Title 'Braille wave'
$wave = 8, 6, 5, 3, 2, 1, 1, 0, 0, 0, 1, 1, 2, 3, 5, 6, 8, 9, 10, 12, 13, 14, 14, 15, 15, 15, 14, 14, 13, 12, 10, 9
$dot = 1, 8, 2, 16, 4, 32, 64, 128 # (row, column) -> bit
$cells = New-Object int[] 240
for ($x = 0; $x -lt 120; $x++) {
    $y = $wave[$x % 32]
    $idx = [math]::Floor($y / 4) * 60 + [math]::Floor($x / 2)
    $cells[$idx] = $cells[$idx] -bor $dot[($y % 4) * 2 + $x % 2]
}
for ($row = 0; $row -lt 4; $row++) {
    Text '  '
    Sgr '38;2;80;200;255'
    for ($col = 0; $col -lt 60; $col++) { Put (0x2800 + $cells[$row * 60 + $col]) }
    Sgr 0
    Flush
}

# --- Powerline prompt.
Title 'Powerline'
function Segment([string]$bg, [string]$fg, [string]$label, [string]$next) {
    Sgr "48;2;$bg;38;2;$fg"
    Text " $label "
    if ($next) { Sgr "48;2;$next;38;2;$bg" } else { Sgr "49;38;2;$bg" }
    Put 0xE0B0
}
Text '  '
Segment '31;111;235' '255;255;255' 'xlr8' '46;160;67'
Segment '46;160;67' '255;255;255' '~/dev/xlr8' '120;60;170'
Segment '120;60;170' '255;255;255' 'main' ''
Sgr 0
Text '   '
Sgr '38;2;31;111;235'; Put 0xE0B6
Sgr '48;2;31;111;235;38;2;255;255;255'; Text ' pill '
Sgr '49;38;2;31;111;235'; Put 0xE0B4
Sgr 0
Text '   '
Sgr '38;2;46;160;67'; Put 0xE0BA
Sgr '48;2;46;160;67;38;2;255;255;255'; Text ' slant '
Sgr '49;38;2;46;160;67'; Put 0xE0BC
Sgr 0
Flush
Text '  a '; Put 0xE0B1; Text ' b '; Put 0xE0B1; Text ' c   c '
Put 0xE0B3; Text ' b '; Put 0xE0B3; Text ' a   '
foreach ($cp in 0xE0B5, 0xE0B7, 0xE0B8, 0xE0B9, 0xE0BA, 0xE0BB, 0xE0BC, 0xE0BD, 0xE0BE, 0xE0BF) {
    Put $cp; Text ' '
}
Flush

# --- Synthetic logo (xlr8's own art): one bitmap drawn with half blocks,
# sextants (2x3) and octants (2x4).
$logo = @(
    '........................',
    '..##....##....######....',
    '...##..##....##....##...',
    '....####.....##....##...',
    '.....##.......######....',
    '....####.....##....##...',
    '...##..##....##....##...',
    '..##....##....######....',
    '........................',
    '#######################.',
    '.######################.',
    '........................'
)
function Px([int]$y, [int]$x) { return $logo[$y][$x] -eq '#' }

# Octant patterns another character draws: pattern -> code point. The four
# single corner octants (U+1CEA0 block) are not built in: drawn blank.
$octSkip = 0x00, 0xFF, 0x0F, 0xF0, 0x55, 0xAA, 0x05, 0x0A, 0x50, 0xA0, 0xA5, 0x5A, 0xF5, 0x5F,
0xAF, 0xFA, 0x03, 0xC0, 0x3F, 0xFC, 0x14, 0x28, 0x01, 0x02, 0x40, 0x80
$octChar = 0x20, 0x2588, 0x2580, 0x2584, 0x258C, 0x2590, 0x2598, 0x259D, 0x2596, 0x2597,
0x259A, 0x259E, 0x2599, 0x259B, 0x259C, 0x259F, 0x1FB82, 0x2582, 0x1FB85, 0x2586,
0x1FBE6, 0x1FBE7, 0x20, 0x20, 0x20, 0x20

function Mosaic([int]$rows) {
    for ($y = 0; $y -lt 12; $y += $rows) {
        Text '  '
        Sgr '38;2;255;140;40'
        for ($x = 0; $x -lt 24; $x += 2) {
            $m = 0
            for ($r = 0; $r -lt $rows; $r++) {
                for ($c = 0; $c -lt 2; $c++) {
                    if (Px ($y + $r) ($x + $c)) { $m = $m -bor (1 -shl ($r * 2 + $c)) }
                }
            }
            if ($rows -eq 2) {
                # Half blocks: each column of the pair is its own cell.
                for ($c = 0; $c -lt 2; $c++) {
                    $t = ($m -shr $c) -band 1
                    $b = ($m -shr (2 + $c)) -band 1
                    Put (@(0x20, 0x2580, 0x2584, 0x2588)[$t + 2 * $b])
                }
                continue
            }
            if ($rows -eq 3) {
                switch ($m) {
                    0 { $cp = 0x20 }
                    21 { $cp = 0x258C }
                    42 { $cp = 0x2590 }
                    63 { $cp = 0x2588 }
                    default { $cp = 0x1FB00 + $m - 1 - [int]($m -gt 21) - [int]($m -gt 42) }
                }
            } else {
                $i = [array]::IndexOf($octSkip, $m)
                if ($i -ge 0) {
                    $cp = $octChar[$i]
                } else {
                    $below = @($octSkip | Where-Object { $_ -lt $m }).Count
                    $cp = 0x1CD00 + $m - $below
                }
            }
            Put $cp
        }
        Sgr 0
        Flush
    }
}

Title 'Logo: half blocks'
Mosaic 2
Title 'Logo: sextants'
Mosaic 3
Title 'Logo: octants'
Mosaic 4
