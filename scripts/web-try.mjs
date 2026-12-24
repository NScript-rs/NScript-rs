// SPDX-License-Identifier: GPL-2.0-or-later
//
// Plays the demo game in target/web with a browser and takes pictures:
//   node scripts/web-try.mjs <chromium|firefox|webkit> <folder for pictures>
// Needs the npm package playwright and its browser.
import assert from 'node:assert/strict';
import { mkdir, mkdtemp, readFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { extname, join, normalize } from 'node:path';

const playwright = createRequire(join(process.cwd(), 'x.js'))('playwright');
const [, , name = 'chromium', pictures = 'pictures'] = process.argv;
const root = new URL('../target/web/', import.meta.url).pathname;
const demo = new URL('../apps/demo/0.utf', import.meta.url).pathname;
const types = {
  '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml',
  '.wasm': 'application/wasm', '.png': 'image/png', '.webmanifest': 'application/manifest+json',
};

// Below a folder, as on GitHub Pages.
const server = createServer(async (request, response) => {
  const path = decodeURIComponent(new URL(request.url, 'http://x').pathname).replace(/^\/sub\//, '/');
  const file = join(root, normalize(path === '/' ? '/index.html' : path));
  try {
    const data = await readFile(file);
    response.writeHead(200, { 'content-type': types[extname(file)] ?? 'application/octet-stream' });
    response.end(data);
  } catch {
    response.writeHead(404).end();
  }
}).listen(0);

await mkdir(pictures, { recursive: true });
const profile = await mkdtemp(join(tmpdir(), 'nscript-'));
const context = await playwright[name].launchPersistentContext(profile, {
  viewport: { width: 390, height: 780 }, hasTouch: true, locale: 'en-US',
});
const page = await context.newPage();
page.on('console', (message) => console.log(message.text()));
page.on('pageerror', (error) => console.log(`error: ${error.message}`));
const picture = (what) => page.screenshot({ path: join(pictures, `${name}-${what}.png`) });

/** Takes a picture, and looks whether the game has its colours there. */
async function shows(what, wanted) {
  const text = (await picture(what)).toString('base64');
  const seen = await page.evaluate(async (data) => {
    const image = new Image();
    image.src = `data:image/png;base64,${data}`;
    await image.decode();
    const context = new OffscreenCanvas(1, 1).getContext('2d');
    context.drawImage(image, -10, -200);
    return [...context.getImageData(0, 0, 1, 1).data.slice(0, 3)];
  }, text);
  const isNear = seen.every((value, i) => Math.abs(value - wanted[i]) < 12);
  assert.ok(isNear, `${what}: the picture has ${seen} instead of ${wanted}`);
}

try {
  await page.goto(`http://localhost:${server.address().port}/sub/`);
  await page.getByRole('button', { name: 'Add a game' }).first().click({ timeout: 20000 });
  const added = page.evaluate(async (text) => {
    const { app } = await import('./js/app.js');
    const file = new File([text], '0.utf');
    const id = await app.engine.addFolder([{ path: 'demo/0.utf', file }], 'demo', () => {});
    await app.refresh();
    app.start(app.game(id), false);
  }, await readFile(demo, 'utf8'));
  await added;
  const help = page.getByRole('button', { name: 'Start playing' });
  await help.click({ timeout: 3000 }).catch(() => {});

  const state = (test) => page.evaluate(async (source) => {
    const { app } = await import('./js/app.js');
    const isWanted = new Function('state', `return ${source}`);
    for (let i = 0; i < 100; i += 1) {
      const now = app.engine.session?.state;
      if (now && isWanted(now)) return now;
      await new Promise((done) => setTimeout(done, 100));
    }
    throw new Error(`not reached: ${source}, but ${JSON.stringify(app.engine.session?.state)}`);
  }, test);

  await state("state.waitsFor === 'button'");
  await shows('title', [0x1c, 0x23, 0x40]);
  const box = await page.locator('canvas').boundingBox();
  const tap = (x, y) => page.touchscreen.tap(box.x + (box.width * x) / 640, box.y + (box.height * y) / 480);
  await tap(310, 263);
  await state("state.page.includes('エンジン') && state.waitsFor === 'click'");
  await tap(300, 150);
  await state("state.page.includes('画面を軽く') && state.waitsFor === 'click'");
  // The window of the text darkens the background.
  await shows('text', [25, 52, 70]);

  // What was played is still there after the page is opened again.
  await page.goBack();
  await page.waitForTimeout(1000);
  await page.reload();
  await page.getByRole('button', { name: 'Continue' }).first().click({ timeout: 20000 });
  // A game goes on at the start of the page.
  const { stage } = await state("state.page.includes('エンジン')");
  assert.equal(stage, 'playing');
  await shows('continued', [25, 52, 70]);
  console.log(`${name}: played, left and went on`);
} catch (error) {
  await picture('failed').catch(() => {});
  console.error(error);
  process.exitCode = 1;
} finally {
  await context.close();
  server.close();
}
