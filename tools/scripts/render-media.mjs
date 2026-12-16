#!/usr/bin/env node
// Renders the README's screenshots and demo GIF from the real TUI on the test fixtures.
// Run from the workspace root (needs ImageMagick's `magick` for the GIF, and the JetBrains Mono font):
//
//   node tools/scripts/render-media.mjs
//
// 1. `crates/aigrep/tests/readme_media.rs` (an ignored test) drives the App and writes one SVG
//    per screenshot and per demo frame into a temp dir.
// 2. Each SVG is rasterised with resvg in JetBrains Mono, the font the committed images use.
// 3. The screenshots land in assets/images/screen-<name>.png and the frames become
//    assets/images/aigrep-demo.gif.

import { execFileSync } from 'node:child_process';
import {
    mkdtempSync,
    readFileSync,
    readdirSync,
    rmSync,
    writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { Resvg } from '@resvg/resvg-js';

const OUT = 'assets/images';

// resvg quietly falls back to another monospace font, which changes every image: stop instead.
let families = '';
try {
    families = execFileSync('fc-list', [':', 'family'], { encoding: 'utf8' });
} catch {
    // No fontconfig (macOS without it): resvg finds installed fonts on its own.
}
if (families && !families.includes('JetBrains Mono')) {
    console.error(
        'render-media: JetBrains Mono is not installed, and the images must use it. Install it ' +
            '(the devcontainer does) from https://github.com/JetBrains/JetBrainsMono/releases.',
    );
    process.exit(1);
}
const dir = mkdtempSync(path.join(tmpdir(), 'aigrep-media-'));

execFileSync(
    'cargo',
    ['test', '-q', '-p', 'aigrep', '--test', 'readme_media', '--', '--ignored'],
    { stdio: 'inherit', env: { ...process.env, AIGREP_MEDIA_DIR: dir } },
);

const raster = (file, scale = 1) => {
    const svg = readFileSync(file, 'utf8');
    return new Resvg(svg, {
        fitTo: { mode: 'zoom', value: scale },
        font: {
            loadSystemFonts: true,
            defaultFontFamily: 'DejaVu Sans Mono',
            monospaceFamily: 'DejaVu Sans Mono',
        },
    })
        .render()
        .asPng();
};

for (const file of readdirSync(dir).filter((f) => f.endsWith('.svg'))) {
    const name = file.replace(/\.svg$/, '');
    writeFileSync(
        path.join(OUT, `screen-${name}.png`),
        raster(path.join(dir, file)),
    );
}

const demo = path.join(dir, 'demo');
const args = [];
for (const line of readFileSync(path.join(demo, 'frames.txt'), 'utf8')
    .trim()
    .split('\n')) {
    const [svg, ms] = line.split(' ');
    const png = path.join(demo, svg.replace(/\.svg$/, '.png'));
    writeFileSync(png, raster(path.join(demo, svg)));
    args.push('-delay', String(Math.round(Number(ms) / 10)), png);
}
execFileSync(
    'magick',
    [
        ...args,
        '-loop',
        '0',
        '-layers',
        'OptimizePlus',
        path.join(OUT, 'aigrep-demo.gif'),
    ],
    { stdio: 'inherit' },
);

rmSync(dir, { recursive: true, force: true });
console.log(`✓ screenshots and demo GIF written to ${OUT}`);
