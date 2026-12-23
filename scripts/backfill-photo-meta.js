#!/usr/bin/env node
// Bake two facts about each photo into its style attribute:
//   --ar    width over height, so the stylesheet can lay rows out uncropped
//   --tone  its average colour, shown while the photo loads
// Safe to run again: earlier values are replaced. Run via `npm run photo-meta`.
// The admin tool uses styleFor() for each photo it adds.

const fs = require('fs');
const path = require('path');
const sharp = require('sharp');

const ROOT = path.join(__dirname, '..');
const FILES = ['gallery/index.html', 'index.html', '404.html'];

async function styleFor(file) {
  const { width, height } = await sharp(file).metadata();
  const { channels } = await sharp(file).stats();
  const tone = channels.slice(0, 3).map((c) => Math.round(c.mean).toString(16).padStart(2, '0')).join('');
  return `--ar:${(width / height).toFixed(4)};--tone:#${tone}`;
}

async function processFile(rel) {
  const full = path.join(ROOT, rel);
  let html = fs.readFileSync(full, 'utf8');
  let count = 0, updated = 0;
  for (const [tag, el, attrs] of [...html.matchAll(/<(div|figure)([^>]*class="gallery-item[^"]*"[^>]*)>/g)]) {
    const after = html.slice(html.indexOf(tag), html.indexOf(tag) + 900);
    const name = (after.match(/src="[^"]*assets\/([\w-]+)\.jpg"/) || [])[1];
    const file = name && path.join(ROOT, 'assets', name + '.jpg');
    if (!file || !fs.existsSync(file)) { console.log('  (skip, no jpg)', name || tag.slice(0, 80)); continue; }
    count++;
    const next = `<${el}${attrs.replace(/ style="[^"]*"/, '')} style="${await styleFor(file)}">`;
    if (next !== tag) { html = html.replace(tag, next); updated++; }
  }
  fs.writeFileSync(full, html);
  console.log(`${rel}: ${count} photos, ${updated} updated`);
}

module.exports = { styleFor };
if (require.main === module) {
  (async () => { for (const f of FILES) await processFile(f); })().catch((e) => { console.error(e); process.exit(1); });
}
