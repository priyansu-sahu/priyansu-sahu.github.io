#!/usr/bin/env node
// Link previews: one photo, whole, on the page's own background. 1200x630 is
// the shape every app shows, so nothing is cropped on the way. Run via `npm run og`
// after changing a name below; "home" is also the preview for every page
// without one of its own.

const path = require('path');
const sharp = require('sharp');

const PREVIEWS = {
  home: 'R0001320',           // the first photo on the home page
  gallery: 'R0003093',        // the first photo in the gallery
  'solo-travels': 'R0003119',
};
const BACKGROUND = '#eeeae2'; // --color-bg in style.css
const assets = path.join(__dirname, '..', 'assets');

(async () => {
  for (const [page, photo] of Object.entries(PREVIEWS)) {
    const out = path.join(assets, `og-${page}.jpg`);
    await sharp(path.join(assets, `${photo}-lg.webp`))
      .resize(1200, 630, { fit: 'contain', background: BACKGROUND })
      .jpeg({ quality: 86, mozjpeg: true })
      .toFile(out);
    console.log(`  assets/og-${page}.jpg from ${photo}`);
  }
})();
