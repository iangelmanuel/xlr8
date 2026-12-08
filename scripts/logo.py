"""Builds every xlr8 logo asset from the pixel grid of the mark.

Run from the repository root: `python scripts/logo.py` (needs Pillow).

The mark is a pixel-art `>_` prompt: a blue chevron of 6 x 9 cells and a
light underscore, traced cell by cell from `assets/logo/xlr8-source.png`
(the original artwork, 1254 px). Everything is drawn from that grid, so
every size is sharp and the colors are the artwork's.

assets/logo/
- xlr8.svg, xlr8-mark.svg: the app icon (black rounded tile) and the bare
  mark, as vectors.
- xlr8.png: 1024 px master of the app icon; xlr8-<size>.png: 16 to 512 px.
- xlr8.ico (Windows executable, embedded by build.rs) and xlr8.icns (macOS).
- xlr8-64.rgba: 64 px straight RGBA, the window icon (no PNG decoder at
  runtime).
- xlr8-mark.bin: 256 px, 64-color palette, an index and an alpha per pixel;
  the interface draws it as color layers (src/ui/logo.rs).

assets/logo/web/: favicon.ico, favicon-16.png, favicon-32.png,
apple-touch-icon.png (180), icon-192.png, icon-512.png and
icon-maskable-512.png (mark inside the 80 % safe zone).

assets/logo/social/: og-image.png (1200 x 630), github-preview.png
(1280 x 640), x-header.png (1500 x 500), avatar.png (400, full bleed for
circular crops) and avatar-1024.png.
"""

import os
import struct
from PIL import Image, ImageDraw, ImageFont

DIR = 'assets/logo'
BLUE = (0x51, 0x9A, 0xFD)
LIGHT = (0xE0, 0xE0, 0xE3)
BLACK = (0, 0, 0)
WHITE = (0xFF, 0xFF, 0xFF)
MUTED = (0xA3, 0xA3, 0xA3)

# The chevron, row by row (6 columns, 9 rows of cells).
CHEVRON = [
    '##....',
    '###...',
    '.###..',
    '..###.',
    '...###',
    '..###.',
    '.###..',
    '###...',
    '##....',
]
# The underscore in cells: x, y, width, height.
UNDERSCORE = (6.75, 7.0, 5.25, 1.125)
# The mark's box in cells.
MARK_W, MARK_H = 12.0, 9.0

SIDE = 1024
# The tile inside the 1024 master and its corner radius.
TILE, TILE_RADIUS = 984, 220
# Width of the mark on the tile.
MARK_ON_TILE = 0.60
SS = 4  # Supersampling of every raster.
MARK_SIDE, MARK_COLORS = 256, 64


def mark_rects(x, y, u):
    """The mark's rectangles at cell size `u` with its box at `x, y`."""
    rects = []
    for row, line in enumerate(CHEVRON):
        col = 0
        while col < len(line):
            if line[col] != '#':
                col += 1
                continue
            start = col
            while col < len(line) and line[col] == '#':
                col += 1
            rects.append((BLUE, x + start * u, y + row * u, (col - start) * u, u))
    ux, uy, uw, uh = UNDERSCORE
    rects.append((LIGHT, x + ux * u, y + uy * u, uw * u, uh * u))
    return rects


def draw_mark(draw, cx, cy, width):
    """Draws the mark `width` px wide, its box centered on `cx, cy`."""
    u = width / MARK_W
    x = cx - MARK_W * u / 2
    y = cy - MARK_H * u / 2
    for color, rx, ry, rw, rh in mark_rects(x, y, u):
        draw.rectangle((rx, ry, rx + rw - 1, ry + rh - 1), fill=color + (255,))


def canvas(w, h, fill):
    return Image.new('RGBA', (w * SS, h * SS), fill)


def down(im, w, h):
    return im.resize((w, h), Image.LANCZOS)


def tile_icon(side=SIDE):
    """The app icon: a black rounded tile with the mark, transparent corners."""
    im = canvas(side, side, (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    s = side * SS / SIDE
    inset = (SIDE - TILE) / 2 * s
    d.rounded_rectangle(
        (inset, inset, side * SS - inset - 1, side * SS - inset - 1),
        radius=TILE_RADIUS * s, fill=BLACK + (255,))
    draw_mark(d, side * SS / 2, side * SS / 2, TILE * s * MARK_ON_TILE)
    return down(im, side, side)


def square(side, mark_fraction, bg=BLACK):
    """Full-bleed square (avatars, apple-touch, maskable)."""
    im = canvas(side, side, bg + (255,))
    draw_mark(ImageDraw.Draw(im), side * SS / 2, side * SS / 2, side * SS * mark_fraction)
    return down(im, side, side)


def font(size, bold=True):
    """Cascadia Mono when installed (SemiBold), else Pillow's default."""
    for path in ('C:/Windows/Fonts/CascadiaMono.ttf',
                 '/usr/share/fonts/truetype/cascadia-code/CascadiaMono.ttf'):
        if os.path.exists(path):
            f = ImageFont.truetype(path, size)
            try:
                f.set_variation_by_name('SemiBold' if bold else 'Regular')
            except (OSError, ValueError):
                pass
            return f
    return ImageFont.load_default(size)


def banner(w, h, mark_w, title_px, tagline):
    """Black banner: the mark, `xlr8` and a tagline, centered as a group."""
    im = canvas(w, h, BLACK + (255,))
    d = ImageDraw.Draw(im)
    title_font = font(title_px * SS)
    tag_font = font(round(title_px * 0.32) * SS, bold=False)
    mw = mark_w * SS
    mh = mw * MARK_H / MARK_W
    gap = mark_w * 0.28 * SS
    title_box = d.textbbox((0, 0), 'xlr8', font=title_font)
    tw = title_box[2] - title_box[0]
    th = title_box[3] - title_box[1]
    group_w = mw + gap + tw
    x0 = (w * SS - group_w) / 2
    cy = h * SS / 2 - (tag_font.size * 0.9 if tagline else 0)
    draw_mark(d, x0 + mw / 2, cy, mw)
    d.text((x0 + mw + gap - title_box[0], cy - th / 2 - title_box[1]), 'xlr8',
           font=title_font, fill=WHITE + (255,))
    if tagline:
        tag_box = d.textbbox((0, 0), tagline, font=tag_font)
        d.text(((w * SS - (tag_box[2] - tag_box[0])) / 2 - tag_box[0],
                cy + mh / 2 + tag_font.size * 0.9),
               tagline, font=tag_font, fill=MUTED + (255,))
    return down(im, w, h).convert('RGB')


def svg_rects(x, y, u):
    out = []
    for color, rx, ry, rw, rh in mark_rects(x, y, u):
        hexc = '#%02X%02X%02X' % color
        out.append(f'  <rect x="{rx:g}" y="{ry:g}" width="{rw:g}" height="{rh:g}" fill="{hexc}"/>')
    return '\n'.join(out)


def write_svgs():
    # The bare mark, one unit per cell.
    with open(f'{DIR}/xlr8-mark.svg', 'w', newline='\n') as f:
        f.write('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 9" '
                'shape-rendering="crispEdges">\n<title>xlr8</title>\n'
                + svg_rects(0, 0, 1) + '\n</svg>\n')
    u = TILE * MARK_ON_TILE / MARK_W
    x = SIDE / 2 - MARK_W * u / 2
    y = SIDE / 2 - MARK_H * u / 2
    inset = (SIDE - TILE) / 2
    with open(f'{DIR}/xlr8.svg', 'w', newline='\n') as f:
        f.write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {SIDE} {SIDE}">\n'
                '<title>xlr8</title>\n'
                f'  <rect x="{inset:g}" y="{inset:g}" width="{TILE}" height="{TILE}" '
                f'rx="{TILE_RADIUS}" fill="#000000"/>\n'
                + svg_rects(x, y, u) + '\n</svg>\n')


def mark_bin(image):
    im = image.resize((MARK_SIDE, MARK_SIDE), Image.LANCZOS)
    q = im.convert('RGB').quantize(
        colors=MARK_COLORS, method=Image.Quantize.MAXCOVERAGE, kmeans=8,
        dither=Image.Dither.NONE)
    palette = bytes(q.getpalette()[:MARK_COLORS * 3])
    palette += bytes(MARK_COLORS * 3 - len(palette))
    return (b'XLR8' + struct.pack('<HB', MARK_SIDE, MARK_COLORS) + palette
            + q.tobytes() + im.getchannel('A').tobytes())


def main():
    os.makedirs(f'{DIR}/web', exist_ok=True)
    os.makedirs(f'{DIR}/social', exist_ok=True)
    write_svgs()
    m = tile_icon()
    m.save(f'{DIR}/xlr8.png', optimize=True)
    for size in (16, 24, 32, 48, 64, 128, 256, 512):
        # Small sizes are drawn at their size, not scaled down from 1024.
        tile_icon(size).save(f'{DIR}/xlr8-{size}.png', optimize=True)
    m.save(f'{DIR}/xlr8.ico', sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])
    m.save(f'{DIR}/xlr8.icns')
    with open(f'{DIR}/xlr8-64.rgba', 'wb') as f:
        f.write(tile_icon(64).tobytes())
    with open(f'{DIR}/xlr8-mark.bin', 'wb') as f:
        f.write(mark_bin(m))

    # Web.
    m.save(f'{DIR}/web/favicon.ico', sizes=[(16, 16), (32, 32), (48, 48)])
    tile_icon(16).save(f'{DIR}/web/favicon-16.png', optimize=True)
    tile_icon(32).save(f'{DIR}/web/favicon-32.png', optimize=True)
    square(180, 0.62).convert('RGB').save(f'{DIR}/web/apple-touch-icon.png', optimize=True)
    tile_icon(192).save(f'{DIR}/web/icon-192.png', optimize=True)
    tile_icon(512).save(f'{DIR}/web/icon-512.png', optimize=True)
    square(512, 0.48).convert('RGB').save(f'{DIR}/web/icon-maskable-512.png', optimize=True)

    # Social.
    tagline = 'GPU-accelerated terminal'
    banner(1200, 630, 300, 168, tagline).save(f'{DIR}/social/og-image.png', optimize=True)
    banner(1280, 640, 310, 172, tagline).save(f'{DIR}/social/github-preview.png', optimize=True)
    banner(1500, 500, 220, 124, None).save(f'{DIR}/social/x-header.png', optimize=True)
    square(400, 0.56).convert('RGB').save(f'{DIR}/social/avatar.png', optimize=True)
    square(1024, 0.56).convert('RGB').save(f'{DIR}/social/avatar-1024.png', optimize=True)


if __name__ == '__main__':
    main()
