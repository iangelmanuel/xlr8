// Rasterizes the official tool logos of assets/brands/svg/ to PNG for
// scripts/brands.py, which packs them for the interface.
//
// Usage: node scripts/brands-render.mjs <out-dir> <px>
// Needs @resvg/resvg-js (`npm i --no-save @resvg/resvg-js` in scripts/).

import { readdirSync, readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const here = dirname(fileURLToPath(import.meta.url));
const require = createRequire(join(here, 'package.json'));
const { Resvg } = require('@resvg/resvg-js');

const src = join(here, '..', 'assets', 'brands', 'svg');
const [out, px] = [process.argv[2], Number(process.argv[3] || 128)];
mkdirSync(out, { recursive: true });

for (const file of readdirSync(src).filter((f) => f.endsWith('.svg'))) {
  let svg = readFileSync(join(src, file), 'utf8');
  // resvg reads neither CSS `mask-type` nor `color(display-p3 …)`: the
  // attribute form and the sRGB `fill` that precedes it in the style are
  // the same drawing.
  svg = svg
    .replace(/style="mask-type:\s*alpha;?"/g, 'mask-type="alpha"')
    .replace(/;?\s*fill:\s*color\(display-p3[^)]*\)/g, '');
  const probe = new Resvg(svg);
  const fit = probe.width >= probe.height
    ? { mode: 'width', value: px }
    : { mode: 'height', value: px };
  const png = new Resvg(svg, { fitTo: fit }).render().asPng();
  writeFileSync(join(out, file.replace(/\.svg$/, '.png')), png);
}
