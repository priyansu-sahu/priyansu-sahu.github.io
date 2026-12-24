#!/usr/bin/env node
// Copy the shared HTML into every page. Whatever sits between
//   <!-- @partial:NAME -->  and  <!-- @end -->
// is replaced with _partials/NAME.html. Pages are found by those markers, so a
// new post needs no registering. Run via `npm run sync`.
//
// In the header, the link to a page's own section is marked as current. A line
// with data-only="tools" is kept only on pages in that section, and one with
// data-except="index.html" everywhere but on the home page (404.html likewise).

const fs = require('fs');
const path = require('path');

const ROOT = path.join(__dirname, '..');
const PARTIALS = path.join(ROOT, '_partials');
const read = (file) => fs.readFileSync(file, 'utf8').replace(/\r\n/g, '\n');

const partials = {};
for (const file of fs.readdirSync(PARTIALS)) {
  if (file.endsWith('.html')) partials[file.slice(0, -5)] = read(path.join(PARTIALS, file)).trimEnd();
}

function pages(dir) {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const full = path.join(dir, e.name);
    if (e.isDirectory()) return /^(\.|_partials$|node_modules$)/.test(e.name) ? [] : pages(full);
    return e.name.endsWith('.html') && read(full).includes('<!-- @partial:') ? [full] : [];
  });
}

function render(name, rel) {
  const [section, ...rest] = rel.replace('_admin/templates', 'writing/new').split('/');
  const rule = / data-(only|except)="([^"]*)"/;
  return partials[name].split('\n')
    .filter((line) => { const m = line.match(rule); return !m || (m[1] === 'only') === (m[2] === section); })
    .map((line) => line.replace(rule, ''))
    .join('\n')
    .replace(`href="/${section}/" class="nav-link"`, `$& aria-current="${rest.length === 1 ? 'page' : 'true'}"`);
}

let changed = 0;
const all = pages(ROOT);
for (const file of all) {
  const rel = path.relative(ROOT, file).split(path.sep).join('/');
  const before = read(file);
  const after = before.replace(/([ \t]*)<!-- @partial:([\w-]+) -->[\s\S]*?<!-- @end -->/g, (_, indent, name) => {
    if (!partials[name]) throw new Error(`${rel} asks for _partials/${name}.html, which does not exist`);
    const body = render(name, rel).split('\n').map((line) => (line ? indent + line : '')).join('\n');
    return `${indent}<!-- @partial:${name} -->\n${body}\n${indent}<!-- @end -->`;
  });
  if (after !== before) { fs.writeFileSync(file, after); changed++; console.log('  synced ' + rel); }
}
console.log(`${all.length} pages checked, ${changed} updated, from ${Object.keys(partials).join(', ')}`);
