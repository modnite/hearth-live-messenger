// Draws the Hearth butterfly icon and writes every file that shows it, in all three repositories.
//   node tools/app-icon/make.mjs [--web=../ember-web] [--server=../hearth-server]
// Needs Playwright (set HEARTH_CHROMIUM if it can't find a browser by itself). Change the drawing only here.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const option = (name) => process.argv.find((a) => a.startsWith(`--${name}=`))?.slice(name.length + 3);

// ---- the drawing, in the butterfly's own space: body upright at x = 0, right wing drawn, left one mirrored ----
// Behind it: Hearth's sky, the same two colours as the header in the apps (HearthPalette.kt, Sky2 and Sky3).
// In dark mode the sky turns dark, and the body light so that it still shows.
const SKY = { top: '#8FD0EE', low: '#E8F5FB' };
const NIGHT = { sky: { top: '#1E5677', low: '#15303F' }, body: { top: '#F2F8FC', low: '#A9C6DA' }, head: { top: '#FFFFFF', low: '#BCD4E4' } };
const BODY = { top: '#4E6C88', low: '#1A2733', y: [-35, 60] }, HEAD = { top: '#7C9BB8', low: '#2F4358', y: [-60, -36] };
const UPPER = 'M13,2 C17,-12 19,-30 19,-47 A45,45 0 1 1 64,-2 C46,-2 30,3 13,2Z';
const LOWER = 'M13,12 C28,13 42,9 54,9 A33,33 0 1 1 21,42 C21,30 19,20 13,12Z';
const TORSO = 'M0,-35 C7.5,-35 10.8,-23 10.4,-8 C9.8,14 5,60 0,60 C-5,60 -9.8,14 -10.4,-8 C-10.8,-23 -7.5,-35 0,-35Z';
const circle = (x, y, r) => `M${x - r},${y} A${r},${r} 0 1 1 ${x + r},${y} A${r},${r} 0 1 1 ${x - r},${y}Z`;
// a body and the head that just touches it: [body, head]
const THIN = [TORSO, circle(0, -48, 12)];
// for tiny sizes: a thicker body, bigger dots and a butterfly that fills more of the tile
const THICK = ['M0,-34.5 A8.5,8.5 0 0 1 8.5,-26 V54 A8.5,8.5 0 0 1 -8.5,54 V-26 A8.5,8.5 0 0 1 0,-34.5Z', circle(0, -48, 13)];
const WINGS = {
  purple: { path: UPPER, far: true, top: '#B07CFF', low: '#7A35E8', y: [-92, 2] },
  yellow: { path: LOWER, far: true, top: '#FFE04D', low: '#FFBE00', y: [9, 75] },
  green: { path: LOWER, far: false, top: '#6BDB5C', low: '#22B03C', y: [9, 75] },
  orange: { path: UPPER, far: false, top: '#FF9A4D', low: '#F4600C', y: [-92, 2] },
};
// Typing dots lie flat on the wing: [distance out from the body, height, size, opacity]. The purple wing points
// away from us, so its dots shrink towards the tip.
const DOTS = { purple: [[43, -46, 7.6, 0.9], [63, -52, 7, 1], [81, -43, 6.3, 0.75]] };
const BIG_DOTS = { purple: [[36, -45, 9.6, 1], [62, -53, 9.6, 1], [88, -45, 9.6, 1]] };
// Centred by eye: the wings differ in size, so this sits between the middle of the outline and the middle of the weight.
const PLACE = { x: 113, y: 136, turn: 20, scale: 0.96, far: [-0.86, 0.94] };   // in the 256 x 256 icon

// ---- svg ----
const stops = (name, w) => `<stop class="${name}-top" offset="0" stop-color="${w.top}"/><stop class="${name}-low" offset="1" stop-color="${w.low}"/>`;
const gradients = `<linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">${stops('sky', SKY)}</linearGradient>`
  + Object.entries({ ...WINGS, body: BODY, head: HEAD }).map(([name, w]) => `<linearGradient id="${name}" gradientUnits="userSpaceOnUse" x1="0" y1="${w.y[0]}" x2="0" y2="${w.y[1]}">${stops(name, w)}</linearGradient>`).join('');
// Inside an <img> this follows the page's color-scheme, so the icon goes with the theme picked in the app.
const night = `@media (prefers-color-scheme: dark) { ${Object.entries(NIGHT).map(([name, w]) => `.${name}-top { stop-color: ${w.top} } .${name}-low { stop-color: ${w.low} }`).join(' ')} }`;
function art({ dots = DOTS, body = THIN, flat = null, grow = 1, shift = [0, 0], far = PLACE.far, over = '' } = {}) {
  const wing = (name) => {
    const w = WINGS[name];
    const spots = (dots[name] ?? []).map(([x, y, r, o]) => `<circle cx="${x}" cy="${y}" r="${r}" fill="#FFFFFF"${o < 1 ? ` opacity="${o}"` : ''}/>`).join('');
    const drawn = `<path d="${w.path}" fill="${flat ?? `url(#${name})`}"/>${spots}`;
    return w.far ? `<g transform="scale(${far.join(' ')})">${drawn}</g>` : drawn;
  };
  const at = (v) => +(128 + (v - 128) * grow).toFixed(2);
  return `<g transform="translate(${+(at(PLACE.x) + shift[0]).toFixed(2)} ${+(at(PLACE.y) + shift[1]).toFixed(2)}) rotate(${PLACE.turn}) scale(${+(PLACE.scale * grow).toFixed(3)})">
      ${Object.keys(WINGS).map(wing).join('\n      ')}
      <path d="${body[0]}" fill="${flat ?? 'url(#body)'}"/><path d="${body[1]}" fill="${flat ?? 'url(#head)'}"/>
    </g>${over}`;
}
const svg = (inner) => `<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">
  <!-- The Hearth butterfly. Made by tools/app-icon/make.mjs in hearth-live-messenger; change it there. -->
  <style>${night}</style>
  <defs>${gradients}</defs>
  ${inner}
</svg>
`;
const rounded = (options) => svg(`<rect id="tile" x="8" y="8" width="240" height="240" rx="54" fill="url(#sky)"/>
  <g id="art">
    ${art(options)}
  </g>`);
// In the smallest icons each dot gets exactly one pixel, with one between them. from and unit: where the picture
// starts and how big a pixel is (at 16 the tile fills the picture, 240 units; at 20 and 24 it has its margin, 256).
const pixelDots = (spots, from, unit) => spots.map(([x, y]) => `<circle cx="${from + (x + 0.5) * unit}" cy="${from + (y + 0.5) * unit}" r="${0.56 * unit}" fill="#FFFFFF"/>`).join('');
// At 16 pixels the wing is barely six wide, so there the purple side is drawn wider.
const TINY = { dots: {}, body: THICK, grow: 1.06, shift: [4.5, 1.5], far: [-1, 1], over: pixelDots([[2, 4], [4, 3], [6, 4]], 8, 15) };
const SMALL = { dots: BIG_DOTS, body: THICK, grow: 1.09, shift: [-1, -1] };
const SMALL_20 = { ...SMALL, dots: {}, over: pixelDots([[3, 5], [5, 4], [7, 5]], 0, 12.8) };
const SMALL_24 = { ...SMALL, dots: {}, over: pixelDots([[4, 6], [6, 5], [8, 6]], 0, 256 / 24) };
const full = rounded(), tiny = rounded(TINY).replace('viewBox="0 0 256 256"', 'viewBox="8 8 240 240"');
const SMALL_SIZES = { 16: tiny, 20: rounded(SMALL_20), 24: rounded(SMALL_24), 32: rounded(SMALL) };
const square = svg(`<rect width="256" height="256" fill="url(#sky)"/>\n  ${art()}`);
const framed = svg(`<rect width="256" height="256" rx="24" fill="#C4CACE"/><rect x="11" y="11" width="234" height="234" rx="14" fill="url(#sky)"/>
  <g transform="translate(128 128) scale(0.9) translate(-128 -128)">${art()}</g>`);

// ---- Android vectors ----
const argb = (hex, alpha = 1) => `#${Math.round(alpha * 255).toString(16).padStart(2, '0').toUpperCase()}${hex.slice(1)}`;
function vector(size, note, scale, { mono = false, dots = DOTS, body = THIN, torso = BODY, head = HEAD } = {}) {
  const at = (v) => +(size / 2 + (v - 128) * scale).toFixed(3);
  const shaded = (path, w) => `<path android:pathData="${path}">
                <aapt:attr name="android:fillColor">
                    <gradient android:type="linear" android:startX="0" android:startY="${w.y[0]}" android:endX="0" android:endY="${w.y[1]}" android:startColor="${argb(w.top)}" android:endColor="${argb(w.low)}" />
                </aapt:attr>
            </path>`;
  const wing = (name) => {
    const w = WINGS[name];
    const spots = dots[name] ?? [];
    // one colour: the dots are cut out of the wing
    if (mono) return `<path android:fillColor="#FFFFFFFF" android:fillType="evenOdd" android:pathData="${[w.path, ...spots.map(([x, y, r]) => circle(x, y, r))].join(' ')}" />`;
    return `${shaded(w.path, w)}${spots.map(([x, y, r, o]) => `\n            <path android:fillColor="${argb('#FFFFFF', o)}" android:pathData="${circle(x, y, r)}" />`).join('')}`;
  };
  const side = (far) => Object.keys(WINGS).filter((n) => WINGS[n].far === far).map(wing).join('\n            ');
  const s = +(PLACE.scale * scale).toFixed(4);
  return `<vector xmlns:android="http://schemas.android.com/apk/res/android"${mono ? '' : ' xmlns:aapt="http://schemas.android.com/aapt"'}
    android:width="${size}dp" android:height="${size}dp" android:viewportWidth="${size}" android:viewportHeight="${size}">
    <!-- ${note} Made by tools/app-icon/make.mjs; change it there. -->
    <group android:translateX="${at(PLACE.x)}" android:translateY="${at(PLACE.y)}" android:rotation="${PLACE.turn}" android:scaleX="${s}" android:scaleY="${s}">
        <group android:scaleX="${PLACE.far[0]}" android:scaleY="${PLACE.far[1]}">
            ${side(true)}
        </group>
        <group>
            ${side(false)}
        </group>
        ${mono ? `<path android:fillColor="#FFFFFFFF" android:pathData="${body.join(' ')}" />` : `${shaded(body[0], torso)}
        ${shaded(body[1], head)}`}
    </group>
</vector>
`;
}

const backdrop = (note, w) => `<shape xmlns:android="http://schemas.android.com/apk/res/android" android:shape="rectangle">
    <!-- ${note} Made by tools/app-icon/make.mjs; change it there. -->
    <gradient android:angle="270" android:startColor="${argb(w.top)}" android:endColor="${argb(w.low)}" />
</shape>
`;

// ---- writing ----
const put = (path, data) => { mkdirSync(dirname(path), { recursive: true }); writeFileSync(path, data); console.log(path); };
const here = (path) => join(root, path);
const drawables = 'hearth-android/app/src/main/res/drawable';
put(here(`${drawables}/ic_launcher_foreground.xml`), vector(108, 'The Hearth butterfly on the launcher (che\'s pick, Dec 25).', 0.3));
put(here(`${drawables}/ic_launcher_foreground_night.xml`), vector(108, 'The same butterfly for dark mode: its body is light.', 0.3, { torso: { ...BODY, ...NIGHT.body }, head: { ...HEAD, ...NIGHT.head } }));
put(here(`${drawables}/ic_launcher_background.xml`), backdrop('The sky behind the butterfly.', SKY));
put(here(`${drawables}/ic_launcher_background_night.xml`), backdrop('The sky behind the butterfly in dark mode.', NIGHT.sky));
put(here(`${drawables}/ic_launcher_monochrome.xml`), vector(108, 'The themed (single colour) launcher icon.', 0.3, { mono: true }));
put(here(`${drawables}/ic_stat_hearth.xml`), vector(24, 'The Hearth butterfly for the status bar.', 0.118, { mono: true, dots: BIG_DOTS, body: THICK }));
put(here('desktop/hearth-app/ui/icons/hearth.svg'), full);
put(here('site/assets/hearth.svg'), full);
put(here('site/assets/favicon.svg'), tiny);

const web = option('web') && resolve(option('web')), server = option('server') && resolve(option('server'));
if (web) {
  put(join(web, 'public/icon.svg'), full);
  put(join(web, 'public/favicon.svg'), tiny);
  put(join(web, 'public/icons/tile.svg'), framed);
}
if (server) {
  put(join(server, 'server/src/admin/hearth.svg'), full);
  put(join(server, 'server/src/admin/favicon.svg'), tiny);
}

const require = createRequire(web ? join(web, 'package.json') : import.meta.url);
const { chromium } = (() => { try { return require('playwright'); } catch { return require('@playwright/test'); } })();
const browser = await chromium.launch({ executablePath: process.env.HEARTH_CHROMIUM });
const page = await browser.newPage();
async function png(picture, size, dark = false) {
  await page.emulateMedia({ colorScheme: dark ? 'dark' : 'light' });
  await page.setViewportSize({ width: size, height: size });
  await page.setContent(`<style>body{margin:0}svg{display:block;width:${size}px;height:${size}px}</style>${picture}`);
  return page.screenshot({ omitBackground: true });
}
// One picture as Windows wants it inside an icon file: a bitmap, bottom row first, then an empty one-bit mask.
// Only the 256 one may be a PNG for every part of Windows to read it.
async function bitmap(picture, size) {
  const data = 'data:image/png;base64,' + picture.toString('base64');
  const rgba = await page.evaluate(async ([src, n]) => {
    const img = new Image(); img.src = src; await img.decode();
    const c = document.createElement('canvas'); c.width = c.height = n;
    const g = c.getContext('2d'); g.drawImage(img, 0, 0);
    return [...g.getImageData(0, 0, n, n).data];
  }, [data, size]);
  const head = Buffer.alloc(40), pixels = Buffer.alloc(size * size * 4), mask = Buffer.alloc(Math.ceil(size / 32) * 4 * size);
  head.writeUInt32LE(40, 0); head.writeInt32LE(size, 4); head.writeInt32LE(size * 2, 8);
  head.writeUInt16LE(1, 12); head.writeUInt16LE(32, 14); head.writeUInt32LE(pixels.length + mask.length, 20);
  for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) {
    const from = 4 * (y * size + x), to = 4 * ((size - 1 - y) * size + x);
    pixels[to] = rgba[from + 2]; pixels[to + 1] = rgba[from + 1]; pixels[to + 2] = rgba[from]; pixels[to + 3] = rgba[from + 3];
  }
  return Buffer.concat([head, pixels, mask]);
}
// Windows icon file: a header, one 16-byte entry per picture, then the pictures
function ico(pictures) {
  const head = Buffer.alloc(6 + 16 * pictures.length);
  head.writeUInt16LE(1, 2); head.writeUInt16LE(pictures.length, 4);
  let at = head.length;
  pictures.forEach(([size, data], i) => {
    const e = 6 + 16 * i;
    head[e] = head[e + 1] = size % 256;
    head.writeUInt16LE(1, e + 4); head.writeUInt16LE(32, e + 6);
    head.writeUInt32LE(data.length, e + 8); head.writeUInt32LE(at, e + 12);
    at += data.length;
  });
  return Buffer.concat([head, ...pictures.map(([, data]) => data)]);
}
const icons = [];
for (const size of [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]) icons.push([size, await png(SMALL_SIZES[size] ?? full, size)]);
const big = icons.at(-1)[1];
for (const icon of icons) if (icon[0] < 256) icon[1] = await bitmap(icon[1], icon[0]);
const windows = ico(icons);
for (const app of ['hearth-app/ui/icons', 'hearth-launch/ui', 'hearth-setup/ui']) {
  put(here(`desktop/${app}/hearth.ico`), windows);
  put(here(`desktop/${app}/hearth-256.png`), big);
}
// the app's own windows and tray go with the theme
const mine = 'desktop/hearth-app/ui/icons';
put(here(`${mine}/hearth.png`), await png(full, 64));
put(here(`${mine}/hearth-dark.png`), await png(full, 64, true));
put(here(`${mine}/hearth-256-dark.png`), await png(full, 256, true));
put(here(`${mine}/hearth-tile.png`), await png(square, 256));
put(here(`${mine}/hearth-tile-dark.png`), await png(square, 256, true));
// the installer and splash: the butterfly before and after its colours come in (hearth.slint adds the dots)
put(here('desktop/hearth-setup/ui/butterfly.png'), await png(svg(art({ dots: {} })), 256));
put(here('desktop/hearth-setup/ui/butterfly-empty.png'), await png(svg(art({ dots: {}, flat: '#FFFFFF' })), 256));
await browser.close();
