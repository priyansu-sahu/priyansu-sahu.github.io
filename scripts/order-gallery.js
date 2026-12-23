#!/usr/bin/env node
// Lay the gallery out from _admin/order.txt, where the format is explained.
// Run via `npm run order`.
//
// This only moves photos: captions, places and descriptions stay in
// gallery/index.html. A photo that is not listed is never dropped. It goes to
// the top of the gallery and is named below, so you can give it a place.

const fs = require('fs');
const path = require('path');

const ROOT = path.join(__dirname, '..');
const PAGE = path.join(ROOT, 'gallery', 'index.html');
const ORDER = path.join(ROOT, '_admin', 'order.txt');
const SECTION = '<section class="gallery-full">\n';
const read = (file) => fs.readFileSync(file, 'utf8').replace(/\r\n/g, '\n');
const stop = (why) => { console.error(`order: ${why}. Nothing was written.`); process.exit(1); };

// ---- the photos on the page, by file name
const [head, rest] = read(PAGE).split(SECTION);
if (!rest) stop('gallery/index.html has no gallery section');
const body = rest.slice(0, rest.indexOf('</section>'));
const tail = rest.slice(body.length).trimStart();

const photos = new Map();
for (const [html] of body.matchAll(/<div class="gallery-item[\s\S]*?<div class="gallery-caption">[\s\S]*?<\/div>\s*<\/div>/g)) {
  const [, width, height] = html.match(/width="(\d+)" height="(\d+)"/);
  photos.set(html.match(/assets\/([\w-]+)\.jpg/)[1], { html, upright: +height > +width });
}
if (photos.size !== (body.match(/data-lightbox/g) || []).length) stop('some photos in gallery/index.html could not be read');

// ---- the rows and gaps in the order file
const lines = read(ORDER).split('\n').map((line) => line.replace(/(^|\s)#.*/, '').trim()).filter(Boolean);
const names = lines.filter((line) => !line.startsWith('---')).flatMap((line) => line.split(/\s+/));
const wrong = names.filter((name, i) => !photos.has(name) || names.indexOf(name) !== i);
if (wrong.length) stop(`not in the gallery, or listed twice: ${wrong.join(', ')}`);
const waiting = [...photos.keys()].filter((name) => !names.includes(name));

// ---- write them out
let count = 0;
function photo(name, alone) {
  const { html, upright } = photos.get(name);
  // the first three show before anyone scrolls, so they are fetched ahead of the rest
  const loading = count++ < 3 ? 'loading="eager" fetchpriority="high"' : 'loading="lazy"';
  // A photo that fills the column gets its larger file, where one exists, on screens that need
  // it. The widths in sizes are those of the column (.site-wrapper in style.css), so change both.
  const large = alone && !upright && fs.existsSync(path.join(ROOT, 'assets', `${name}-2560.webp`));
  const source = large
    ? `srcset="../assets/${name}.webp 1600w, ../assets/${name}-2560.webp 2560w" sizes="(min-width: 1360px) 1264px, (min-width: 1024px) calc(100vw - 96px), calc(100vw - 48px)"`
    : `srcset="../assets/${name}.webp"`;
  return html
    .replace(/class="gallery-item[^"]*"/, `class="gallery-item${upright ? ' gallery-item--portrait' : ''}"`)
    .replace(/<source srcset="[^"]*"(?: sizes="[^"]*")?/, `<source ${source}`)
    .replace(/loading="\w+"(?: fetchpriority="\w+")?/, loading)
    .split('\n').map((line, i, all) => ' '.repeat(i && i < all.length - 1 ? 12 : 10) + line.trim()).join('\n');
}
const row = (list, kind = '') => `        <div class="row${kind}">\n${list.map((name) => photo(name, list.length === 1 && !kind)).join('\n')}\n        </div>\n`;

let out = waiting.length ? row(waiting, ' row--loose') : '';
for (const line of lines) {
  if (line.startsWith('---')) {
    const [, href, words] = line.match(/^---\s*(\S*)\s*(.*)$/);
    out += href ? `        <p class="trip-gap"><a href="${href}">${words}</a></p>\n` : '        <hr class="trip-gap">\n';
    continue;
  }
  const list = line.split(/\s+/);
  out += row(list);
  if (list.some((name, i) => i && photos.get(name).upright && photos.get(list[i - 1]).upright)) console.log(`  two uprights side by side: ${line}`);
}
fs.writeFileSync(PAGE, `${head}${SECTION}${out}      ${tail}`);
console.log(`order: ${photos.size} photos in ${lines.filter((line) => !line.startsWith('---')).length} rows`);
if (waiting.length) console.log(`  waiting for a place in _admin/order.txt: ${waiting.join(', ')}`);
