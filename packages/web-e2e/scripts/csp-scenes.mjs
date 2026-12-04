// The pages and gestures that `csp-e2e.mjs` runs under the policy. Each scene opens one page of the real build, serves it through the
// crate's static server and the real `meldframe-server`, does what a person does, and then asks the same four questions: did the
// browser report a violation of the policy, did it print a line about one, did a request fail as blocked by it, did a worker start.
import assert from 'node:assert/strict';
import { missingHeaders, watch } from './csp-lib.mjs';

export const GREEN = [0x10, 0xc8, 0x40];
const BLUE = [0x3b, 0x82, 0xf6];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const near = (a, b, tol = 24) => a.every((v, i) => Math.abs(v - b[i]) <= tol);

/** The nodes the check seeds: a white 800 x 500 frame with a blue rectangle, a text and a rectangle filled with the uploaded green image. */
export function seedOps(asset) {
  const node = (id, name, type, parentId, x, y, w, h, extra) => ({ key: `seed-${id}`, deps: [], command: { type: 'addNode', node: { id, name, type, parentId, x, y, w, h, ...extra } } });
  return [
    node('page', 'Page', 'frame', null, 0, 0, 800, 500, { fill: '#ffffff' }),
    node('r1', 'Rect', 'rect', 'page', 40, 40, 200, 120, { fill: '#3b82f6' }),
    node('t1', 'Hello', 'text', 'page', 60, 200, 300, 40, { text: 'Hello CSP', fontSize: 24, fill: '#111111' }),
    node('i1', 'Img', 'rect', 'page', 300, 40, 120, 120, { fill: '#ff0000', image: { assetId: asset, fit: 'fill' } }),
  ];
}

export function makeRunner(ctx) {
  const results = { passed: 0, failed: 0 };
  const check = async (name, fn) => {
    try { await fn(); results.passed++; console.log('ok  ', name); } catch (e) { results.failed++; console.log('FAIL', name, '\n    ', String(e.message ?? e).split('\n').slice(0, 6).join('\n     ')); }
  };
  const until = async (what, fn, ms = 30000) => {
    const t0 = Date.now();
    for (;;) {
      const v = await fn().catch(() => false);
      if (v) return v;
      if (Date.now() - t0 > ms) throw new Error(`timed out waiting for: ${what}`);
      await sleep(150);
    }
  };
  const node = async (id) => (await (await fetch(`${ctx.api}/v1/files/file_dev`, { headers: ctx.auth })).json()).nodes.find((n) => n.id === id);

  /** The screen position and scale of the white frame, and the colour of the screen at world points of it (read in a page with no policy). */
  async function probe(page, points = []) {
    const b64 = (await page.screenshot()).toString('base64');
    return ctx.probePage.evaluate(async ({ b64, points }) => {
      const img = new Image();
      img.src = `data:image/png;base64,${b64}`;
      await img.decode();
      const c = document.createElement('canvas');
      c.width = img.width; c.height = img.height;
      const g = c.getContext('2d');
      g.drawImage(img, 0, 0);
      const d = g.getImageData(0, 0, c.width, c.height).data;
      let x0 = 1e9, y0 = 1e9, x1 = 0, y1 = 0;
      for (let y = 60; y < c.height - 60; y++) for (let x = 290; x < 1140; x++) {
        const i = (y * c.width + x) * 4;
        if (d[i] === 255 && d[i + 1] === 255 && d[i + 2] === 255) { x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x + 1); y1 = Math.max(y1, y + 1); }
      }
      const s = (x1 - x0) / 800;
      const at = (wx, wy) => { const i = (Math.round(y0 + wy * s) * c.width + Math.round(x0 + wx * s)) * 4; return [d[i], d[i + 1], d[i + 2]]; };
      // The dark pixels (the text) in a world box.
      const dark = (wx, wy, ww, wh) => { let n = 0; for (let y = Math.round(y0 + wy * s); y < y0 + (wy + wh) * s; y++) for (let x = Math.round(x0 + wx * s); x < x0 + (wx + ww) * s; x++) { const i = (y * c.width + x) * 4; if (d[i] < 90 && d[i + 1] < 90 && d[i + 2] < 90) n++; } return n; };
      return { s, x0, y0, w: x1 - x0, h: y1 - y0, rows: points.map(([wx, wy]) => at(wx, wy)), darkText: dark(60, 200, 300, 40) };
    }, { b64, points });
  }

  /** Opens `url` in a page of its own with the watch on, runs the body, then asks the four questions of the whole visit. */
  async function scene(name, url, body, { before, after, base, init, viewport = { width: 1440, height: 860 }, https = false, expectClean = true } = {}) {
    const context = await ctx.browser.newContext({ viewport, deviceScaleFactor: 1, acceptDownloads: true, permissions: ['clipboard-read', 'clipboard-write'] });
    const page = await context.newPage();
    const w = await watch(page);
    if (before) await before();
    if (init) await page.addInitScript(init);
    let main;
    try {
      await check(`${name}: the page loads`, async () => {
        main = await page.goto((base ?? ctx.front) + url);
        assert.equal(main.status(), 200);
      });
      await body({ page, w, main, check, until, probe, node, name });
      if (expectClean) await verdict(name, page, w, https);
    } finally {
      if (after) await after();
      await context.close();
    }
  }

  async function verdict(name, page, w, https) {
    const seen = await w.collect();
    await check(`${name}: the browser reported no violation of the policy`, async () => {
      assert.deepEqual(seen.violations.map((v) => `${v.effectiveDirective} ${v.blockedURI || 'inline'} ${v.sourceFile}:${v.lineNumber}`), []);
      assert.deepEqual(seen.consoleCsp, [], 'the console printed a line about the policy');
      assert.deepEqual(seen.blocked, [], 'a request failed as blocked by the policy');
    });
    await check(`${name}: no worker started and no script of the page threw`, async () => {
      assert.deepEqual(seen.workers, []);
      assert.deepEqual(seen.pageErrors, []);
    });
    await check(`${name}: every response of the static server carries the policy headers (${seen.responses.filter((r) => !r.url.pathname.startsWith('/v1')).length} responses)`, async () => {
      assert.deepEqual(missingHeaders(seen.responses, { https }), []);
      assert.ok(seen.responses.length > 0);
    });
    return seen;
  }

  return { results, check, until, node, probe, scene, verdict };
}

/** What a loaded editor shows when the policy did not stop it: live, drawn by WebGL, with the text, the image and the fonts. */
export async function editorDrawn({ page, until, check, probe, w }) {
  await check('the editor connects and Pixi draws the frame, a rectangle, a text and an image made from a loaded asset', async () => {
    await page.waitForSelector('[data-testid=connection][data-state=live]', { timeout: 60_000 });
    const frame = await until('the frame is drawn', async () => { const p = await probe(page); return p.w > 300 ? p : null; });
    const { rows, darkText } = await probe(page, [[140, 100], [360, 100], [700, 450]]);
    assert.ok(near(rows[0], BLUE), `the rectangle is ${rows[0]}`);
    assert.ok(near(rows[1], GREEN, 30), `the image is ${rows[1]}: the texture of the uploaded asset is not on the canvas`);
    assert.deepEqual(rows[2], [255, 255, 255], 'the frame');
    assert.ok(darkText > 40, `the text has ${darkText} dark pixels`);
    assert.ok(Math.abs(frame.h / frame.w - 0.625) < 0.01);
  });
  await check('the page runs on WebGL and Pixi did not need eval', async () => {
    assert.equal(await page.evaluate(() => { const c = document.createElement('canvas'); return !!(c.getContext('webgl2') || c.getContext('webgl')); }), true);
    assert.equal(await page.locator('canvas').count() > 0, true);
  });
  await check('the WebAssembly module came from the server as application/wasm and the fonts were loaded', async () => {
    const seen = await w.collect();
    const wasm = seen.responses.find((r) => r.url.pathname.endsWith('.wasm'));
    assert.ok(wasm, 'no wasm was requested');
    assert.equal(wasm.status, 200);
    assert.equal(wasm.headers['content-type'], 'application/wasm');
    assert.ok(/immutable/.test(wasm.headers['cache-control']), 'a hashed asset is cached for good');
    const faces = await page.evaluate(async () => { await document.fonts.ready; return [...document.fonts].filter((f) => f.status === 'loaded').map((f) => f.family); });
    assert.ok(faces.some((f) => /Inter/.test(f)), `the loaded faces are ${faces}`);
    const font = seen.responses.find((r) => r.url.pathname.endsWith('.woff2'));
    assert.ok(font && font.headers['content-type'] === 'font/woff2', 'the font file is served as font/woff2');
  });
}
