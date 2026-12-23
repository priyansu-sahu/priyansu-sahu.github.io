#!/usr/bin/env node
// A 2560px file for photos that run the full width of the page, made from their
// 4000px one. Only screens sharp enough to show the difference fetch it.
//
//   npm run wide -- R0004551 R0001838     then `npm run order`, which adds the
//                                         file to the gallery wherever that
//                                         photo has a row to itself

const fs = require('fs');
const path = require('path');
const sharp = require('sharp');

const assets = path.join(__dirname, '..', 'assets');
const names = process.argv.slice(2);
if (!names.length) { console.error('Which photos? For example: npm run wide -- R0004551'); process.exit(1); }

(async () => {
  for (const name of names) {
    const out = path.join(assets, `${name}-2560.webp`);
    await sharp(path.join(assets, `${name}-lg.webp`)).resize({ width: 2560 }).webp({ quality: 82, effort: 6 }).toFile(out);
    console.log(`  assets/${name}-2560.webp  ${Math.round(fs.statSync(out).size / 1024)} KB`);
  }
})();
