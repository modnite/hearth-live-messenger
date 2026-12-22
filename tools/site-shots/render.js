// Turns art/*.svg into PNGs in the folder given: node render.js OUT
const { chromium } = require('playwright'), fs = require('fs'), path = require('path');
(async () => {
  const out = process.argv[2], dir = path.join(__dirname, 'art');
  fs.mkdirSync(out, { recursive: true });
  const b = await chromium.launch(), p = await b.newPage();
  for (const f of fs.readdirSync(dir).filter(f => f.endsWith('.svg'))) {
    const svg = fs.readFileSync(path.join(dir, f), 'utf8');
    const [, w, h] = svg.match(/width="(\d+)" height="(\d+)"/);
    await p.setViewportSize({ width: +w, height: +h });
    await p.setContent(`<style>*{margin:0}svg{display:block}</style>${svg}`);
    await p.screenshot({ path: path.join(out, f.replace('.svg', '.png')) });
    if (f === 'canoe.svg') await p.screenshot({ path: path.join(out, 'canoe.jpg'), type: 'jpeg', quality: 92 });
  }
  await b.close();
})();
