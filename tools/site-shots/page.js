// The README's top picture and the link preview: the windows at the top of the website, with the app icon of the day.
// node page.js SITE OUT  →  OUT/preview.png and OUT/og.png
const { chromium } = require('playwright'), path = require('path');
(async () => {
  const [site, out] = process.argv.slice(2).map(p => path.resolve(p));
  const b = await chromium.launch();
  const draw = async (name, height, scale, css) => {
    const p = await b.newPage({ viewport: { width: 1200, height }, deviceScaleFactor: scale, colorScheme: 'light' });
    await p.route(/^https?:/, r => r.abort());
    await p.goto('file://' + path.join(site, 'index.html'));
    await p.addStyleTag({ content: `.nav,.intro,.hero .pill,.get-note,main,footer,.skip{display:none!important}
      html,body{overflow:hidden}.sky{height:${height}px;border:0}.hero{padding:0}.stage{margin-top:0}${css}` });
    await p.evaluate(() => Promise.all([document.fonts.ready, ...[...document.querySelectorAll('.stage img')].map(i => i.decode())]));
    await p.screenshot({ path: path.join(out, name + '.png') });
    await p.close();
  };
  await draw('preview', 756, 1.6, 'h1{display:none}.stage{margin-top:36px}');
  await draw('og', 630, 1, 'h1{padding-top:46px}.stage{margin-top:35px}');
  await b.close();
})();
