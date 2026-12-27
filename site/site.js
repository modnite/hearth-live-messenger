const $ = (s, el = document) => el.querySelector(s), $$ = (s, el = document) => [...el.querySelectorAll(s)];

// --- Downloads. The desktop and Android apps are released from the same repository under their own tags
// (desktop-v2.2.0, android-v1.21.0), so "latest release" is only ever one of them: each app's newest tag is
// looked up here. The links in the page work as they are if GitHub can't be reached.
const REPO = 'modnite/hearth-live-messenger';
const FILES = { windows: ['desktop', /Setup\.exe$/], appimage: ['desktop', /\.AppImage$/], arch: ['desktop', /\.pkg\.tar\.zst$/], apk: ['android', /\.apk$/] };
const number = v => v.split('.').reduce((n, p) => n * 1000 + Number(p), 0);

async function newest() {
  try {
    const kept = JSON.parse(sessionStorage.getItem('releases'));
    if (kept && Date.now() - kept.at < 600000) return kept.found;
  } catch {}
  const r = await fetch(`https://api.github.com/repos/${REPO}/releases?per_page=100`);
  if (!r.ok) throw Error(r.status);
  const found = {};
  for (const rel of await r.json()) {
    const [, app, version] = rel.tag_name.match(/^(desktop|android)-v(\d+\.\d+\.\d+)$/) || [];
    if (!app || rel.draft || rel.prerelease || !rel.assets.length) continue;
    if (!found[app] || number(version) > number(found[app].version)) found[app] = { version, files: rel.assets.map(a => a.browser_download_url) };
  }
  try { sessionStorage.setItem('releases', JSON.stringify({ at: Date.now(), found })); } catch {}
  return found;
}

function link(found) {
  for (const [key, [app, name]] of Object.entries(FILES)) {
    const url = found[app]?.files.find(f => name.test(f) && f.startsWith(`https://github.com/${REPO}/releases/download/`));
    if (url) $(`[data-file="${key}"]`).href = url;
  }
  for (const el of $$('[data-version]')) if (found[el.dataset.version]) el.textContent = found[el.dataset.version].version;
}

const ua = navigator.userAgent;
const mine = /Android/.test(ua) ? ['android', 'apk', 'Android', 'Android app, .apk']
  : /Windows/.test(ua) ? ['windows', 'windows', 'Windows', 'Installer, .exe']
  : /Linux|X11/.test(ua) ? ['linux', 'appimage', 'Linux', 'AppImage, x86-64'] : null;

function present() {
  if (!mine) return;
  $('#get').href = $(`[data-file="${mine[1]}"]`).href;
}
if (mine) {
  const row = $(`.row[data-os="${mine[0]}"]`);
  row.classList.add('mine');
  $('.tag', row).hidden = false;
  row.parentElement.prepend(row);
  $('#get').textContent = `Download for ${mine[2]}`;
  $('#get-detail').textContent = mine[3];
  $('#get-note').hidden = false;
  present();
}
newest().then(link).then(present).catch(() => {});

// --- Screenshots: tabs
const tabs = $$('[role=tab]');
function pick(tab, focus) {
  for (const t of tabs) {
    const on = t === tab;
    t.setAttribute('aria-selected', on);
    t.tabIndex = on ? 0 : -1;
    document.getElementById(t.getAttribute('aria-controls')).hidden = !on;
  }
  if (focus) tab.focus();
}
tabs.forEach((t, i) => {
  t.addEventListener('click', () => pick(t));
  t.addEventListener('keydown', e => {
    const to = { ArrowRight: i + 1, ArrowLeft: i - 1, Home: 0, End: tabs.length - 1 }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    pick(tabs[(to + tabs.length) % tabs.length], true);
  });
});

// --- Themes: the same rule the apps use (hue turned from Hearth blue, saturation scaled), on this page too
const ACCENTS = { blue: '#2f86b5', royal: '#2f66e8', teal: '#0fa08f', green: '#22b03c', amber: '#ffbe00', orange: '#f4600c', red: '#e0352f', pink: '#e0407f', violet: '#7a35e8', graphite: '#566b7e' };
const TINTED = ['soft', 'section', 'caption', 'sky', 'sky3', 'bar1', 'bar2', 'accent', 'line', 'chip', 'wall', 'on', 'ontext', 'link', 'button', 'surface'];
const root = document.documentElement, look = { mode: 'light', accent: 'blue' };

function hsl(hex) {
  if (hex.length === 4) hex = '#' + [...hex.slice(1)].map(c => c + c).join('');
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255);
  const max = Math.max(r, g, b), min = Math.min(r, g, b), d = max - min, l = (max + min) / 2;
  const h = !d ? 0 : max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h * 60, d ? d / (1 - Math.abs(2 * l - 1)) : 0, l];
}

const rgb = (h, s, l) => [0, 8, 4].map(n => { const k = (n + h / 30) % 12; return l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1)); });

// as asBrightAs in HearthPalette.kt: a turned colour comes closer to the brightness of the blue it replaces
function asBright(c, like) {
  const y = v => .2126 * v[0] ** 2 + .7152 * v[1] ** 2 + .0722 * v[2] ** 2;
  const have = y(c), want = y([1, 3, 5].map(i => parseInt(like.slice(i, i + 2), 16) / 255));
  if (have <= 0 || have >= 1) return c;
  const up = .6 * (want - have) / (1 - have);
  return c.map(v => Math.sqrt(have < want ? v * v + (1 - v * v) * up : v * v * Math.cbrt(want / have)));
}

function show() {
  root.dataset.theme = look.mode;
  for (const n of TINTED) root.style.removeProperty('--' + n);
  if (look.accent !== 'blue') {
    const [h, s] = hsl(ACCENTS[look.accent]), turn = h - 199, scale = Math.min(1.2, Math.max(.2, s / .55)) * (h >= 50 && h <= 170 ? .7 : 1);
    const css = getComputedStyle(root);
    const turned = TINTED.map(n => css.getPropertyValue('--' + n).trim()).map((was, i) => [TINTED[i], was, hsl(was)]);
    for (const [n, was, [ch, cs, cl]] of turned) {
      // white words sit on the button, so light hues (amber, green) get a darker one
      const l = n === 'button' ? Math.min(cl, h > 30 && h < 190 ? .27 : .42) : cl;
      if (cs <= .06) continue;
      const c = rgb((ch + turn + 360) % 360, Math.min(1, cs * scale), l);
      root.style.setProperty('--' + n, `rgb(${(n === 'button' ? c : asBright(c, was)).map(v => Math.round(v * 255)).join(' ')})`);
    }
  }
  $('meta[name=theme-color]').content = getComputedStyle(root).getPropertyValue('--sky').trim();
  for (const img of $$('[data-look]')) img.src = `shots/${img.dataset.look}-${look.mode}-${look.accent}.webp`;
  for (const b of $$('[data-mode]')) b.setAttribute('aria-pressed', b.dataset.mode === look.mode);
  for (const b of $$('[data-accent]')) b.setAttribute('aria-pressed', b.dataset.accent === look.accent);
}

for (const [name, colour] of Object.entries(ACCENTS)) {
  const b = document.createElement('button');
  b.dataset.accent = name;
  b.style.background = colour;
  b.title = name[0].toUpperCase() + name.slice(1);
  b.setAttribute('aria-label', b.title);
  $('.swatches').append(b);
}
for (const b of $$('[data-mode], [data-accent]')) b.addEventListener('click', () => {
  if (b.dataset.mode) look.mode = b.dataset.mode; else look.accent = b.dataset.accent;
  show();
});
if (matchMedia('(prefers-color-scheme: dark)').matches) look.mode = 'dark';
show();
