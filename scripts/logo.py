"""Builds the xlr8 logo assets in assets/logo/ from xlr8-source.png.

Run from the repository root: `python scripts/logo.py` (needs Pillow).

- xlr8.png: 1024 px master, the rounded tile cut out of the black
  background (transparent corners, no outer glow), with a small margin.
- xlr8-<size>.png: 16 to 512 px.
- xlr8.ico (Windows executable, embedded by build.rs) and xlr8.icns (macOS).
- xlr8-64.rgba: 64 px straight RGBA, the window icon (no PNG decoder at
  runtime).
- xlr8-mark.bin: 256 px, 64-color palette, an index and an alpha per pixel;
  the interface draws it as color layers (src/ui/logo.rs).
"""

import struct
from PIL import Image, ImageDraw

DIR = 'assets/logo'
# The tile in xlr8-source.png (1254 px): bounds and corner radius.
X0, Y0, X1, Y1, RADIUS = 170, 175, 1084, 1053, 217
SIDE, TILE_W = 1024, 984
MARK_SIDE, MARK_COLORS = 256, 64


def master():
    im = Image.open(f'{DIR}/xlr8-source.png').convert('RGB')
    s = 4
    w, h = im.size
    mask = Image.new('L', (w * s, h * s), 0)
    ImageDraw.Draw(mask).rounded_rectangle(
        (X0 * s, Y0 * s, X1 * s, Y1 * s), radius=RADIUS * s, fill=255)
    rgba = im.convert('RGBA')
    rgba.putalpha(mask.resize((w, h), Image.LANCZOS))
    tile = rgba.crop((X0, Y0, X1 + 1, Y1 + 1))
    tile = tile.resize((TILE_W, round(tile.height * TILE_W / tile.width)), Image.LANCZOS)
    out = Image.new('RGBA', (SIDE, SIDE), (0, 0, 0, 0))
    out.paste(tile, ((SIDE - tile.width) // 2, (SIDE - tile.height) // 2), tile)
    return out


def mark(image):
    im = image.resize((MARK_SIDE, MARK_SIDE), Image.LANCZOS)
    q = im.convert('RGB').quantize(
        colors=MARK_COLORS, method=Image.Quantize.MAXCOVERAGE, kmeans=8,
        dither=Image.Dither.NONE)
    palette = bytes(q.getpalette()[:MARK_COLORS * 3])
    return (b'XLR8' + struct.pack('<HB', MARK_SIDE, MARK_COLORS) + palette
            + q.tobytes() + im.getchannel('A').tobytes())


def main():
    m = master()
    m.save(f'{DIR}/xlr8.png', optimize=True)
    for size in (16, 24, 32, 48, 64, 128, 256, 512):
        m.resize((size, size), Image.LANCZOS).save(f'{DIR}/xlr8-{size}.png', optimize=True)
    m.save(f'{DIR}/xlr8.ico', sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])
    m.save(f'{DIR}/xlr8.icns')
    with open(f'{DIR}/xlr8-64.rgba', 'wb') as f:
        f.write(m.resize((64, 64), Image.LANCZOS).tobytes())
    with open(f'{DIR}/xlr8-mark.bin', 'wb') as f:
        f.write(mark(m))


if __name__ == '__main__':
    main()
