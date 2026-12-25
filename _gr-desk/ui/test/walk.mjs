// Uses the whole app, on the demo camera and card, and checks what it did to
// real files.
//
//   npm run walk -- [chromium|webkit|app] [folder for screenshots]
//
// In a browser it runs against the bridge. With `app` it drives the packaged
// app itself, which only Windows' webview allows. GR_DESK_APP says where that is
// and GR_DESK_PORT where its webview listens; .github/workflows/gr-desk.yml sets
// both up. What needs one of the system's own dialogs is left out.
//
// It needs Playwright, which is not among this project's packages:
//   npm install --no-save playwright && npx playwright install chromium webkit

import { spawn } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join, relative } from 'node:path';

const playwright = createRequire(import.meta.url)('playwright');
const engine = process.argv[2] ?? 'chromium';
const pictures = process.argv[3];
if (pictures) mkdirSync(pictures, { recursive: true });

const inApp = engine === 'app';
const dir = mkdtempSync(join(tmpdir(), 'gr-desk-'));
const port = inApp ? process.env.GR_DESK_PORT : 4600 + (process.pid % 300);
const program = inApp ? process.env.GR_DESK_APP : `target/release/gr-desk-bridge${process.platform === 'win32' ? '.exe' : ''}`;
if (!program || !existsSync(program) || (!inApp && !existsSync('dist/index.html'))) {
  console.error('Build first: npm run build && cargo build --release --features bridge -p gr-desk-core');
  process.exit(2);
}
/** Where the app keeps its own files. */
const home = inApp ? join(process.env.APPDATA, 'com.priontherun.grdesk') : join(dir, 'app');
const child = inApp
  ? spawn(program, [], { stdio: 'inherit' })
  : spawn(program, [home, String(port)], { stdio: ['ignore', 'pipe', 'inherit'] });

let browser;
let page;
if (inApp) {
  for (let i = 0; !browser; i++) {
    browser = await playwright.chromium.connectOverCDP(`http://127.0.0.1:${port}`).catch((e) => {
      if (i > 120) throw e;
      if (child.exitCode !== null) throw new Error(`the app ended with ${child.exitCode}`);
    });
    if (!browser) await new Promise((r) => setTimeout(r, 500));
  }
  while (!page) {
    page = browser.contexts().flatMap((c) => c.pages()).find((p) => p.url().includes('tauri'));
    if (!page) await new Promise((r) => setTimeout(r, 100));
  }
} else {
  await new Promise((ready) => child.stdout.once('data', ready));
  browser = await playwright[engine].launch();
  page = await browser.newPage({ viewport: { width: 1360, height: 860 }, deviceScaleFactor: Number(process.env.SCALE ?? 1) });
}
page.setDefaultTimeout(8000);
const troubles = [];
page.on('pageerror', (e) => troubles.push(`page: ${e.message}`));
page.on('console', (m) => m.type() === 'error' && !m.text().includes('404') && troubles.push(`console: ${m.text()}`));
// A picture asked for just before its card is closed never comes, and a movie
// may have none. Those in view are looked at one by one instead.
page.on('response', (r) => {
  const { hostname, pathname } = new URL(r.url());
  const picture = hostname === 'gr.localhost' || pathname.startsWith('/picture/');
  if (r.status() >= 400 && !picture) troubles.push(`${r.status()} for ${r.url()}`);
});
const allShown = async () => {
  await page.waitForFunction(() => {
    const cells = [...document.querySelectorAll('.cell .pic')];
    return cells.length > 0 && cells.every((c) => (c.querySelector('img')?.naturalWidth ?? 0) > 0);
  });
};

const expect = (ok, what) => {
  if (!ok) throw new Error(what);
};
const files = (at) =>
  readdirSync(at, { recursive: true, withFileTypes: true })
    .filter((e) => e.isFile())
    .map((e) => relative(at, join(e.parentPath ?? e.path, e.name)).replaceAll('\\', '/'))
    .sort();
const button = (name, exact = false) => page.getByRole('button', { name, exact });
const chapter = (name) => page.getByRole('navigation').getByRole('button', { name }).click();
const cell = (number) => page.locator('.cell', { hasText: number });
const press = async (...keys) => {
  for (const k of keys) await page.keyboard.press(k);
};
const says = (text) => page.locator('.notice', { hasText: text }).waitFor();
const tally = async (keep, remove) => {
  await page.locator('.tally', { hasText: `${keep} to keep` }).waitFor();
  await page.locator('.tally', { hasText: `${remove} to remove` }).waitFor();
};
const shot = async (name) => {
  if (pictures) await page.screenshot({ path: join(pictures, `${engine}-${name}.png`) });
};
const answers = [];
page.on('dialog', (d) => d.accept(answers.shift() ?? ''));
const drop = async (name, type, bytes) => {
  const data = await page.evaluateHandle(([name, type, text]) => {
    const all = Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
    const t = new DataTransfer();
    t.items.add(new File([all], name, { type }));
    return t;
  }, [name, type, bytes.toString('base64')]);
  await page.dispatchEvent('.app', 'dragover', { dataTransfer: data });
  await page.dispatchEvent('.app', 'drop', { dataTransfer: data });
};
const canvas = () => page.locator('.proof-frame canvas').evaluate((c) => c.toDataURL());
/** Waits until the preview has changed from `before`, and gives the new one. */
const redrawn = async (before) => {
  for (let i = 0; i < 100; i++) {
    const now = await canvas();
    if (now !== before) return now;
    await page.waitForTimeout(60);
  }
  throw new Error('the preview did not change');
};

const began = Date.now();
let failed = false;
async function step(what, work, needsDialog = false) {
  if (failed) return;
  if (needsDialog && inApp) {
    console.log(`-     ${what}`);
    return;
  }
  try {
    await work();
    console.log(`ok    ${what}`);
  } catch (e) {
    failed = true;
    console.log(`FAIL  ${what}\n      ${e.message.split('\n').slice(0, 6).join('\n      ')}`);
    if (pictures) await page.screenshot({ path: join(pictures, `${engine}-failed.png`) });
  }
}

const card = join(home, 'demo/card');
const imports = join(dir, 'Pictures');

await step('the first screen says what to connect', async () => {
  if (inApp) {
    // The dialog that asks for a folder is Windows' own, so the answer is given
    // another way, and the app reads it as it would after a restart.
    await page.evaluate((importTo) => window.__TAURI_INTERNALS__.invoke('call', { name: 'settings', args: { importTo } }), imports);
    await page.reload();
  } else {
    await page.goto(`http://127.0.0.1:${port}/`);
  }
  await page.getByText('Connect your GR IV with its USB-C cable').waitFor();
  await shot('01-connect');
  await button('Try it without a camera').click();
  await button(/RICOH GR IV/).waitFor();
  await button(/Demo card/).waitFor();
  await shot('02-connected');
});

await step('a camera opens with its photos and what they were taken with', async () => {
  await button(/RICOH GR IV/).click();
  await page.getByText('48 shots').waitFor();
  await page.locator('.about .exposure').waitFor();
  await press(...new Array(9).fill('ArrowLeft'));
  await page.locator('.about .look').waitFor();
  await allShown();
  await shot('03-contact');
});

await step('keys mark one photo or several', async () => {
  await press('x');
  await tally(0, 1);
  await press('p');
  await tally(1, 1);
  await press('Shift+ArrowLeft', 'Shift+ArrowLeft', 'x');
  await tally(0, 3);
  await press('Escape', 'u');
  await tally(0, 2);
  await press('ControlOrMeta+a');
  expect((await page.locator('.cell.picked').count()) > 8, 'all are selected');
  await press('Escape');
  expect((await page.locator('.cell.picked').count()) === 0, 'none is selected');
});

const picked = async () => (await page.locator('.cell.picked .cap').allInnerTexts()).map((t) => /\d{3}-(\d{4})/.exec(t)[1]).join();
const marks = (mark) => page.locator(`.cell[data-mark=${mark}]`).count();

await step('the mouse picks what was clicked, and nothing else', async () => {
  await cell('101-0446').click();
  await cell('101-0447').click({ modifiers: ['ControlOrMeta'] });
  await cell('101-0448').click({ modifiers: ['ControlOrMeta'] });
  expect((await picked()) === '0446,0447,0448', `one by one: ${await picked()}`);
  await cell('101-0447').click({ modifiers: ['ControlOrMeta'] });
  expect((await picked()) === '0446,0448', `one taken out again: ${await picked()}`);
  await cell('101-0445').click();
  await cell('101-0447').click({ modifiers: ['Shift'] });
  expect((await picked()) === '0445,0446,0447', `from one to another: ${await picked()}`);
  await press('Escape');
});

await step('a mark goes to photos in view only', async () => {
  // What a filter hides is no longer picked, however it was.
  await button('Undecided', true).click();
  await cell('101-0445').click();
  await cell('101-0447').click({ modifiers: ['Shift'] });
  await press('p');
  await tally(3, 2);
  await press('Shift+ArrowRight', 'x');
  await tally(3, 4);
  await press('ControlOrMeta+a', 'u');
  await button('All', true).click();
  await tally(3, 4);
  // Picking some, then looking at another, means the other.
  await cell('101-0445').click();
  await cell('101-0447').click({ modifiers: ['Shift'] });
  await press('Enter', 'ArrowRight', 'Escape');
  await page.locator('.contact').waitFor();
  await press('u');
  await tally(3, 3);
  await press('ControlOrMeta+a', 'u');
  await tally(0, 0);
  await press('Escape');
  // Back to how the last step left it.
  await cell('101-0449').click();
  await press('Shift+ArrowLeft', 'x', 'Escape');
  await tally(0, 2);
  await cell('101-0450').click();
});

await step('the viewer marks, zooms and compares', async () => {
  await press('Enter');
  await page.locator('.viewer').waitFor();
  await page.waitForFunction(() => {
    const photo = document.querySelector('.viewer img[alt^=Photo]');
    return Math.max(photo?.naturalWidth ?? 0, photo?.naturalHeight ?? 0) > 1000;
  });
  await page.waitForTimeout(150);
  await shot('04-viewer');
  const first = await page.locator('.viewer figcaption').innerText();
  await press('p');
  expect((await page.locator('.viewer figcaption').innerText()) !== first, 'it goes on to the next photo');
  await press('c', 'ArrowRight');
  expect((await page.locator('.viewer .photo').count()) === 2, 'two photos lie side by side');
  await page.waitForTimeout(250);
  await shot('05-compare');
  await press('z');
  await page.locator('.room.close').first().waitFor();
  await page.waitForTimeout(150);
  await shot('06-closer');
  await press('z', 'c', 'Escape');
  await page.locator('.contact').waitFor();
  await tally(1, 2);
});

await step('filters show some of them', async () => {
  await button('Remove', true).first().click();
  await page.waitForFunction(() => document.querySelectorAll('.cell').length === 2);
  await button('All', true).click();
  await page.getByLabel('Recipe').selectOption({ index: 2 });
  await page.waitForFunction(() => {
    const some = document.querySelectorAll('.cell').length;
    return some > 0 && some < 20;
  });
  await button('Clear filters').click();
});

let marked = 0;
await step('the camera’s refusal is explained, with what to do', async () => {
  await page.locator('.contact').evaluate((e) => (e.scrollTop = 900));
  await cell('100-0430').scrollIntoViewIfNeeded();
  await cell('100-0430').click();
  await page.getByText('In the camera', { exact: true }).waitFor();
  await press('x');
  await tally(1, 3);
  marked = 2;
  await button(/^Remove 3/).click();
  const sheet = page.getByRole('dialog');
  await sheet.getByText('does not let a computer remove').waitFor();
  await sheet.getByText('On the card: 2 shots').waitFor();
  await sheet.getByText('own memory: 1 shot').waitFor();
  await sheet.getByText('3 shots are not on this computer').waitFor();
  await page.waitForTimeout(200);
  await shot('07-refused');
});

await step('what else is in the camera’s memory is imported, and then it may be cleared', async () => {
  const sheet = page.getByRole('dialog');
  await sheet.getByRole('button', { name: 'Import them…' }).click();
  await sheet.getByText('so that nothing is lost').waitFor();
  if (!inApp) {
    answers.push(imports);
    await sheet.getByRole('button', { name: 'Choose…' }).click();
  }
  await sheet.getByText('Pictures').waitFor();
  await sheet.getByRole('button', { name: /^Import 4 files/ }).click();
  await says('4 files imported and checked');
  const [some] = files(imports);
  await button(/^Remove 3/).click();
  await sheet.getByText('The other 3 shots in there are on this computer').waitFor();
  await page.waitForTimeout(200);
  await shot('07-cleared');
  await sheet.getByRole('button', { name: 'Done' }).click();
  // A copy that is thrown away afterwards counts no longer.
  const kept = readFileSync(join(imports, some));
  rmSync(join(imports, some));
  await button(/^Remove 3/).click();
  await sheet.getByText('1 shot is not on this computer').waitFor();
  await sheet.getByRole('button', { name: 'Done' }).click();
  writeFileSync(join(imports, some), kept);
});

await step('an import copies, checks and says so', async () => {
  await button('Import…').click();
  const sheet = page.getByRole('dialog');
  await sheet.getByRole('button', { name: /All shown 48/ }).click();
  await sheet.getByText('Pictures').waitFor();
  // RAW files stay behind, for the next step to notice.
  await sheet.getByLabel('RAW').uncheck();
  await page.waitForTimeout(100);
  await shot('08-import');
  await sheet.getByRole('button', { name: /^Import 48 files/ }).click();
  await says('45 files imported and checked, 3 already there');
  await shot('09-imported');
  const there = files(imports).filter((f) => f.endsWith('.JPG'));
  expect(there.length === 48 && there.every((f) => /^2026\/2026-12-\d\d\/R\d{7}\.JPG$/.test(f)), there.slice(0, 4).join());
});

await step('the card knows what was marked over the cable', async () => {
  await button('Close', true).click();
  await page.locator('.menu .warn', { hasText: '2 to remove' }).waitFor();
  await shot('10-waiting');
  await button(/Demo card/).click();
  await page.waitForFunction(() => document.querySelectorAll('.cell').length === 2);
  await allShown();
});

await step('removing says what is nowhere else, and removes just that', async () => {
  const before = files(card);
  await button('All', true).click();
  await cell('101-0447').click();
  await press('x');
  marked += 1;
  await button(new RegExp(`^Remove ${marked}`)).click();
  const sheet = page.getByRole('dialog');
  await sheet.getByText('This cannot be undone.').waitFor();
  await sheet.getByText(/RAW file.* on this computer/).waitFor();
  await page.waitForTimeout(200);
  await shot('11-remove');
  await sheet.getByRole('button', { name: /^Remove 3 shots/ }).click();
  await says('removed');
  const after = files(card);
  const gone = before.filter((f) => !after.includes(f));
  expect(gone.some((f) => f.endsWith('R0000447.JPG')) && gone.some((f) => f.endsWith('R0000447.DNG')), gone.join());
  expect(new Set(gone.map((f) => f.slice(0, -4))).size === 3, gone.join());
  await tally(1, 0);
  await shot('12-removed');
});

await step('only the RAW files can go', async () => {
  const before = files(card);
  await cell('101-0456').click();
  await press('x');
  await button('Remove 1…').click();
  const sheet = page.getByRole('dialog');
  await sheet.getByRole('button', { name: 'RAW only, keep the JPEG' }).click();
  await sheet.getByRole('button', { name: /^Remove 1 RAW file/ }).click();
  await says('1 file removed');
  const gone = before.filter((f) => !files(card).includes(f));
  expect(gone.join() === 'DCIM/101RICOH/R0000456.DNG', gone.join());
  await tally(1, 0);
  await allShown();
});

await step('an answer that comes late is not taken for one about another card', async () => {
  // The card drops out while photos are being removed from it, and is opened
  // again before the answer is there.
  let arrived;
  let release;
  const removed = new Promise((r) => (arrived = r));
  const gate = new Promise((r) => (release = r));
  await page.route('**/call/remove', async (route) => {
    const response = await route.fetch();
    arrived();
    await gate;
    await route.fulfill({ response });
  });
  await cell('101-0445').click();
  await press('x');
  await button('Remove 1…').click();
  await page.getByRole('dialog').getByRole('button', { name: /^Remove 1 shot/ }).click();
  await removed;
  await press('Escape', 'Escape', 'Escape');
  await page.waitForTimeout(150);
  expect(await page.getByRole('dialog').isVisible(), 'a busy dialog stays open');
  const ask = (name) => page.evaluate((name) => fetch(`/call/${name}`, { method: 'POST', body: '{}' }).then((r) => r.json()), name);
  await ask('demo.stop');
  await button('Try it without a camera').click();
  await button(/Demo card/).click();
  await page.locator('.tally', { hasText: '44 undecided' }).waitFor();
  release();
  await says('removed');
  await page.locator('.tally', { hasText: '44 undecided' }).waitFor();
  await page.unroute('**/call/remove');
}, true);

await step('a recipe is made on a photo, and kept', async () => {
  // A colourful one to look at.
  await cell('101-0443').scrollIntoViewIfNeeded();
  await cell('101-0443').click();
  await chapter('Recipes');
  await page.getByText('In your photos').waitFor();
  await page.locator('.proof-frame img').waitFor();
  let now = await redrawn('data:,');
  await button(/^Vivid/).click();
  now = await redrawn(now);
  await page.waitForTimeout(500);
  const plain = await canvas();
  const saturation = page.getByRole('slider', { name: 'Saturation' });
  await saturation.focus();
  await press('ArrowRight', 'ArrowRight', 'ArrowRight');
  await redrawn(plain);
  await page.waitForTimeout(400);
  await shot('13-recipe');
  await button('Undo changes').click();
  await page.waitForTimeout(400);
  expect((await canvas()) === plain, 'undoing gives the first picture back');
  await saturation.focus();
  await press('ArrowRight');
  await page.getByLabel('Name', { exact: true }).fill('Copenhagen');
  await button('Save to my recipes').click();
  await says('Copenhagen is saved');
  await page.getByText('My recipes').waitFor();
});

await step('a pasted recipe is understood', async () => {
  await button('Paste a recipe…').click();
  const sheet = page.getByRole('dialog');
  await sheet.getByLabel('The recipe').fill(
    'Night Window\nEffect: Negative Film\nSaturation +1, Contrast -2\nHighlight -3\nShadow: +2\nSharpness: +6\nWB: Daylight A2 G1\nEV -0.3',
  );
  await sheet.getByRole('heading', { name: 'Night Window' }).waitFor();
  await sheet.getByText('Sharpness +6').waitFor();
  await page.waitForTimeout(100);
  await shot('14-paste');
  await sheet.getByRole('button', { name: 'Use this recipe' }).click();
  expect((await page.getByLabel('Name', { exact: true }).inputValue()) === 'Night Window', 'it has its name');
  await button('Save to my recipes').click();
  await says('Night Window is saved');
});

await step('it can be set on the camera by hand', async () => {
  await button('Set on the camera').click();
  await page.getByRole('heading', { name: 'Open a Custom slot' }).waitFor();
  await press('ArrowDown', 'ArrowDown', 'ArrowDown', 'ArrowDown');
  await shot('15-by-hand');
  await press('Escape');
});

await step('and sent to a slot', async () => {
  await button('Send by Bluetooth…').click();
  const sheet = page.getByRole('dialog');
  await shot('16-send');
  await sheet.getByRole('button', { name: 'Connect' }).click();
  await sheet.getByText('Accept the code').waitFor();
  await shot('17-pairing');
  await sheet.getByText('RICOH GR IV is connected').waitFor();
  await sheet.getByRole('button', { name: /^C1/ }).click();
  await shot('18-slots');
  await sheet.getByRole('button', { name: 'Replace Evening walk' }).click();
  await says('Night Window is in C1');
  await shot('19-sent');
  await sheet.getByRole('button', { name: /^C1 Night Window/ }).waitFor();
  await sheet.getByRole('button', { name: 'Close' }).click();
  // What the slot held is not lost.
  await button(/^Evening walk/).waitFor();
});

await step('a photo dropped on the window gives up its recipe', async () => {
  const photo = files(card).find((f) => f.endsWith('.JPG') && f.includes('100RICOH'));
  await drop('R0000412.JPG', 'image/jpeg', readFileSync(join(card, photo)));
  await page.getByText('From R0000412.JPG').first().waitFor();
  await page.waitForTimeout(700);
  await shot('20-dropped');
});

await step('a recipe file goes out and comes back', async () => {
  await button(/^Copenhagen/).click();
  const [saved] = await Promise.all([page.waitForEvent('download'), button('Save as file').click()]);
  const bytes = readFileSync(await saved.path());
  await button('Delete', true).click();
  await says('Copenhagen was removed');
  expect((await button(/^Copenhagen/).count()) === 0, 'it is gone');
  await drop('Copenhagen.json', 'application/json', bytes);
  await says('1 recipe added');
  await button(/^Copenhagen/).waitFor();
  await button('Delete', true).click();
  await page.locator('.notice').getByRole('button', { name: 'Undo' }).click();
  await button(/^Copenhagen/).waitFor();
}, true);

await step('the log counts the photos', async () => {
  await chapter('Log');
  await page.locator('.chart').first().waitFor();
  await page.waitForTimeout(100);
  await shot('21-log');
  await button('Show as a table').click();
  await page.locator('.chart table').first().waitFor();
  const total = await page.locator('.chart').first().locator('td:nth-child(2)').allInnerTexts();
  const sum = total.reduce((a, n) => a + Number(n), 0);
  const left = files(card).filter((f) => f.endsWith('.JPG')).length;
  expect(sum === left, `${sum} counted, ${left} on the card`);
});

await step('a folder with a movie in it opens too', async () => {
  const folder = join(dir, 'Folder');
  mkdirSync(folder);
  copyFileSync(join(card, 'DCIM/101RICOH/R0000443.JPG'), join(folder, 'R0000443.JPG'));
  writeFileSync(join(folder, 'R0000500.MOV'), 'not much of a movie');
  await chapter('Photos');
  await button('Eject').or(button('Close', true)).click();
  answers.push(folder);
  await button('Open a folder…').click();
  await page.getByText('2 shots').first().waitFor();
  // Copied just now, and still listed under the day it was taken.
  await page.getByRole('heading', { name: 'Sunday, 20 December 2026' }).waitFor();
  await cell('0500').dblclick();
  await button('Play in your movie player').waitFor();
  await shot('22-movie');
  await press('Escape');
  await cell('0443').click();
  await press('x');
  await button('Remove 1…').click();
  await page.getByRole('dialog').getByText(/They go to the (Trash|Recycle Bin)/).waitFor();
  await page.getByRole('dialog').getByRole('button', { name: /^Remove 1 shot/ }).click();
  await says('1 file removed');
  expect(files(folder).join() === 'R0000500.MOV', files(folder).join());
}, true);

await step('the demo is put away', async () => {
  await chapter('Setup');
  await shot('23-setup');
  await button('Put the demo away').click();
  await chapter('Photos');
  // The folder is still open; the demo's own card would have closed.
  if (!inApp) await button('Close', true).click();
  await button('Try it without a camera').waitFor();
});

await step('nothing went wrong along the way', async () => {
  expect(troubles.length === 0, troubles.join('\n'));
  expect(statSync(join(home, 'recipes.json')).size > 100, 'the recipes are on the disk');
});

console.log(`${failed ? 'Failed' : 'Done'} in ${((Date.now() - began) / 1000).toFixed(1)} s, ${engine}`);
await browser.close();
child.kill();
await new Promise((gone) => (child.exitCode === null && child.signalCode === null ? child.once('exit', gone) : gone()));
rmSync(dir, { recursive: true, force: true });
process.exit(failed ? 1 : 0);
