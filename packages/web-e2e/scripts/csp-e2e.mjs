// Browser check of the Content-Security-Policy of the served editor (ADR-0022, slice 13b): the real build of apps/web, served by
// `meldframe-http-web` (the crate's `serve` example, so the headers are the crate's), the real `meldframe-server` behind the same origin, and
// Chromium. It asks that the policy of the crate lets the whole editor work and that the browser reports no violation, and then asks
// that the policy is really enforced and that a tightened one makes the same page fail, so the check can fail.
//   cargo build -p meldframe-server --features meldframe-server/dev-tokens -p meldframe-http-web --example serve
//   (cd apps/web && npm ci && npm run build)        # with the WASM bridge made first by `just wasm-build`, else the page has no engine
//   node packages/web-e2e/scripts/csp-e2e.mjs [--dist apps/web/dist] [--csp <policy>] [--skip-negative]
// MELDFRAME_SERVER_BIN and MELDFRAME_WEB_STATIC_BIN name the two binaries (default: CARGO_TARGET_DIR or ./target, debug). `--csp` runs
// the first phase under another policy: a policy that is too tight fails it (exit 1), which is how the negative case is also tried by hand.
// Playwright comes from the global module path. Chromium only; run by hand, like the other browser checks (it is not in CI).
import { createRequire } from 'node:module';
import { join, resolve } from 'node:path';
import { tmpdir } from 'node:os';
import { repoRoot, newToken, png, startFront, startServer, startStatic } from './csp-lib.mjs';
import { GREEN, editorDrawn, makeRunner, seedOps } from './csp-scenes.mjs';
import { gestures } from './csp-gestures.mjs';
import { enforcement, negative } from './csp-enforce.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const arg = (name) => { const i = process.argv.indexOf(name); return i < 0 ? undefined : process.argv[i + 1]; };
const dist = resolve(arg('--dist') ?? join(repoRoot, 'apps/web/dist'));
const csp = arg('--csp');
const token = newToken();
const auth = { authorization: `Bearer ${token}` };

const server = await startServer({ token });
let site = await startStatic({ dir: dist, csp });
let front = await startFront({ api: server.url, token, site: site.url });
const browser = await chromium.launch({ args: ['--use-gl=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });
const probePage = await browser.newPage();
await probePage.goto('about:blank');
const ctx = { browser, api: server.url, auth, probePage, get front() { return front.url; }, setFault: (status) => front.setFault(status) };
const run = makeRunner(ctx);
const post = async (path, body, type = 'application/json') => fetch(`${server.url}${path}`, { method: 'POST', headers: { ...auth, 'content-type': type }, body });

let exit = 0;
try {
  // The seed: an image that is one colour, so a texture that did not load shows as the node's red fill and not as green.
  const up = await (await post('/v1/assets', png(8, 8, GREEN), 'application/octet-stream')).json();
  const seeded = await post('/v1/files/file_dev/tools/apply_commands', JSON.stringify({ ops: seedOps(up.id) }));
  if (seeded.status !== 200) throw new Error(`the seed was refused: ${seeded.status} ${await seeded.text()}`);

  await run.scene('editor', '/', async (s) => {
    await editorDrawn({ ...s, probe: run.probe });
  });
  await run.scene('theme', '/', async ({ page, check }) => {
    await check('the stored theme is applied by the script file before the first paint', async () => {
      const theme = await page.evaluate(() => document.documentElement.dataset.theme);
      if (theme !== 'light') throw new Error(`the theme is ${theme}`);
    });
  }, { init: () => localStorage.setItem('meldframe.theme', 'light') });

  await gestures(ctx, run);

  await enforcement(ctx, run, { csp, startStatic, dir: join(tmpdir(), `csp-probe-${process.pid}`) });
  if (!process.argv.includes('--skip-negative') && !csp) {
    const restart = async (policy) => {
      front.stop(); site.stop();
      site = await startStatic({ dir: dist, csp: policy });
      front = await startFront({ api: server.url, token, site: site.url });
    };
    await negative(ctx, run, restart);
  }
} catch (e) {
  console.log('ERROR', e.stack ?? e);
  exit = 1;
} finally {
  await browser.close();
  front.stop(); site.stop(); server.stop();
}
console.log(`\n${run.results.passed} passed, ${run.results.failed} failed`);
process.exit(exit || (run.results.failed ? 1 : 0));
