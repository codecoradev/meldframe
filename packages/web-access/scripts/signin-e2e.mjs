// Browser check of the sign-in against the REAL server binary (ADR-0022, the M2 closing proof):
//   node packages/web-access/scripts/signin-e2e.mjs
// It runs `scripts/dev-signin.sh` (the recipe of `just dev-signin`: the fake identity provider as a process, `meldframe-server`
// as `main.rs` starts it in a deployment, in memory, serving the built editor from its own origin) on a free loopback port, and
// drives Chromium through it with real cookies. Build first: `cargo build -p meldframe-server -p meldframe-fake-idp`
// (MELDFRAME_SERVER_BIN and MELDFRAME_FAKE_IDP_BIN name other binaries; CARGO_TARGET_DIR moves the directory they are looked
// for in), `just wasm-build` and `npm run build` in `apps/web`; Playwright comes from NODE_PATH. Chromium only.
// What it asks: a page with no sign-in shows the gate and opens no file and no socket; Sign in goes through the provider and
// back, and the editor opens on an empty file; Add a frame, through the real button, is one POST of one op and the server's
// file holds that frame; the page's own live socket is open, and so are a probe of `/v1/live` and one of `/v1/ws` opened with
// the page's cookie; the provider ends the sign-in by back channel and the server closes every one of those sockets with
// 4401 `session_ended` and the page shows the gate again; a second sign-in shows the frame the first one made (the file is the
// workspace's, not the sign-in's) and Sign out, the page's own button, closes the sockets the same way and the old cookie is a
// 401; and no cookie value is in any console line, request address, header the page set, response text, storage or page text.
// Not run: any browser but Chromium, Postgres, a real provider or Gatehouse, TLS (the cookie is the `http` loopback `mf_sid`, not
// `__Host-`), a screen reader. The person is the fake's scripted one, with no password screen.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { createRequire } from 'node:module';
import net from 'node:net';
import { join } from 'node:path';

const { chromium } = createRequire(import.meta.url)('playwright');
const root = new URL('../../../', import.meta.url).pathname;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const children = [];
let passed = 0;

function freePort() {
  return new Promise((resolve, reject) => {
    const s = net.createServer();
    s.listen(0, '127.0.0.1', () => {
      const { port } = s.address();
      s.close(() => resolve(port));
    });
    s.on('error', reject);
  });
}

function start(command, args, options) {
  // A group of its own, so that the script and the two processes under it end together.
  const child = spawn(command, args, { ...options, detached: true, stdio: ['ignore', 'pipe', 'pipe'] });
  children.push(child);
  const lines = [];
  const take = (d) => lines.push(...String(d).split('\n').filter(Boolean));
  child.stdout.on('data', take);
  child.stderr.on('data', take);
  return { child, lines };
}

async function until(what, fn, ms = 15000) {
  const end = Date.now() + ms;
  let last;
  while (Date.now() < end) {
    try {
      const v = await fn();
      if (v) return v;
    } catch (e) {
      last = e;
    }
    await sleep(100);
  }
  throw new Error(`timed out waiting for ${what}${last ? `: ${last.message}` : ''}`);
}

function check(name) {
  passed += 1;
  console.log(`ok ${passed} ${name}`);
}

function cleanup() {
  for (const c of children) {
    try {
      process.kill(-c.pid, 'SIGTERM');
    } catch {
      // Already gone.
    }
  }
}
process.on('exit', cleanup);

// What every page of the context records: the sockets it opens and how each closes (the app's own and the probes below).
const recorder = () => {
  const Native = window.WebSocket;
  window.__ws = [];
  window.WebSocket = class extends Native {
    constructor(...args) {
      super(...args);
      const rec = { url: String(args[0]), opened: false, close: null };
      window.__ws.push(rec);
      this.addEventListener('open', () => { rec.opened = true; });
      this.addEventListener('close', (e) => { rec.close = { code: e.code, reason: e.reason }; });
    }
  };
};

const file = 'file_dev';

async function main() {
  const target = process.env.CARGO_TARGET_DIR ?? `${root}target`;
  const server = process.env.MELDFRAME_SERVER_BIN ?? join(target, 'debug/meldframe-server');
  const idp = process.env.MELDFRAME_FAKE_IDP_BIN ?? join(target, 'debug/meldframe-fake-idp-serve');
  for (const bin of [server, idp]) if (!existsSync(bin)) throw new Error(`no binary at ${bin}: run \`cargo build -p meldframe-server -p meldframe-fake-idp\``);
  if (!existsSync(`${root}apps/web/dist/index.html`)) throw new Error('the editor is not built: run `just wasm-build` and `npm run build` in apps/web');

  const port = await freePort();
  const env = { ...process.env, MELDFRAME_DEV_SIGNIN_PORT: String(port), MELDFRAME_DEV_SIGNIN_NO_BUILD: '1', MELDFRAME_WEB_DIR: `${root}apps/web/dist`, MELDFRAME_SERVER_BIN: server, MELDFRAME_FAKE_IDP_BIN: idp };
  const stack = start('bash', [`${root}scripts/dev-signin.sh`], { cwd: root, env });
  const ready = await until('the stack to print READY', () => {
    if (stack.child.exitCode !== null) throw new Error(`the recipe exited: ${stack.lines.join(' | ')}`);
    return stack.lines.find((l) => l.startsWith('READY '));
  }, 120000);
  const info = JSON.parse(ready.slice(6));
  assert.equal(info.origin, `http://127.0.0.1:${port}`);
  check('the recipe starts the provider and the real server and says where they are');

  const browser = await chromium.launch();
  try {
    await run(browser, info, stack.lines);
  } finally {
    await browser.close();
  }
}

async function run(browser, info, stackLines) {
  const web = info.origin;
  const context = await browser.newContext();
  await context.addInitScript(recorder);
  const page = await context.newPage();
  const watch = { console: [], errors: [], urls: [], headers: [], bodies: [], failed: [] };
  page.on('console', (m) => {
    watch.console.push(m.text());
    // The browser logs each failed request as an error; the failed requests are judged by their own list.
    if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) watch.errors.push(m.text());
  });
  page.on('pageerror', (e) => {
    watch.console.push(String(e));
    watch.errors.push(String(e));
  });
  page.on('request', (r) => {
    watch.urls.push(r.url());
    watch.headers.push(r.headers());
  });
  page.on('response', async (r) => {
    if (r.status() >= 400) watch.failed.push(`${r.status()} ${new URL(r.url()).pathname}`);
    const type = r.headers()['content-type'] ?? '';
    if (/json|text|javascript/.test(type) && !r.url().endsWith('.js')) watch.bodies.push(await r.text().catch(() => ''));
  });
  try {
    await steps(page, context, info, web, watch, stackLines);
  } catch (e) {
    console.error(`the page said: ${await page.locator('body').innerText().catch(() => '')}`);
    console.error(`sockets: ${JSON.stringify(await page.evaluate(() => window.__ws).catch(() => null))}`);
    throw e;
  }
  await context.close();
}

// A probe socket opened by the page's own origin and cookie, recorded like the app's: `kind` is `live` or `ws`.
async function probe(page, kind) {
  await page.evaluate((k) => {
    const url = `${location.origin.replace('http', 'ws')}${k === 'live' ? `/v1/live/${'file_dev'}?after=0` : '/v1/ws'}`;
    new WebSocket(url);
  }, kind);
}

async function steps(page, context, info, web, watch, stackLines) {
  const sockets = () => page.evaluate(() => window.__ws);
  const open = async (re) => (await sockets()).filter((s) => re.test(s.url) && s.opened && s.close === null);
  const snapshot = () => page.evaluate((f) => fetch(`/v1/files/${f}`).then((r) => r.json()), file);

  await page.goto(web);
  await page.locator('[data-testid=sign-in-gate]').waitFor();
  assert.equal(await page.locator('canvas').count(), 0, 'no canvas under the gate');
  assert.equal(watch.urls.filter((u) => /\/v1\/(files|live|ws)/.test(u)).length, 0, 'no file and no socket before a sign-in');
  check('a page with no sign-in shows the gate and opens no file and no socket');

  // 2. Sign in through the provider: the editor opens on a file the server does not know yet.
  await page.getByRole('button', { name: 'Sign in' }).click();
  await page.getByRole('button', { name: 'Add a frame' }).waitFor({ timeout: 30000 });
  await page.locator('[data-testid=access-bar]').waitFor();
  const session = await page.evaluate(() => fetch('/v1/session').then((r) => r.json()));
  assert.match(session.actor, /^person:/);
  const sid = (await context.cookies()).find((c) => c.name === 'mf_sid');
  assert.ok(sid?.httpOnly, 'the sign-in cookie is HttpOnly');
  assert.equal(await page.evaluate(() => document.cookie), '', 'the page cannot read a cookie');
  await until('the page\'s live socket', async () => (await open(/\/v1\/live\//)).length === 1);
  check('Sign in goes through the provider and back: a person, the editor on an empty file, the live socket open, a cookie the page cannot read');

  // 3. An edit through the real control is one POST of one op, and the server's file holds the frame.
  const posts = [];
  page.on('request', (r) => r.method() === 'POST' && /\/tools\/apply_commands$/.test(r.url()) && posts.push(r.postDataJSON()));
  await page.getByRole('button', { name: 'Add a frame' }).click();
  const filed = await until('the frame in the server\'s file', async () => {
    const snap = await snapshot();
    return snap.error ? null : snap;
  });
  assert.equal(posts.length, 1, 'one POST');
  assert.equal(posts[0].ops.length, 1, 'of one op');
  assert.equal(posts[0].ops[0].command.type, 'addNode');
  assert.equal(filed.seq, 1, 'the server\'s log holds exactly that op');
  assert.equal(filed.nodes.length, 1);
  assert.equal(filed.nodes[0].lastActor, session.actor, 'by the person who signed in');
  await page.getByRole('button', { name: 'Add a frame' }).waitFor({ state: 'detached' });
  check('Add a frame is one POST of one op, and the server\'s file holds that one frame, made by the signed-in person');

  // 4. The provider ends the sign-in by back channel: every socket the cookie opened closes 4401 session_ended.
  const dead = (s) => s.close?.code === 4401 && s.close?.reason === 'session_ended';
  const firstCookie = `mf_sid=${sid.value}`;
  await probe(page, 'live');
  await probe(page, 'ws');
  await until('both probes to be open', async () => (await sockets()).slice(1, 3).every((x) => x.opened));
  const before = (await sockets()).slice(0, 3);
  assert.deepEqual(before.map((x) => x.url.replace(/^ws:\/\/[^/]+/, '')), [`/v1/live/${file}?after=0`, `/v1/live/${file}?after=0`, '/v1/ws']);
  assert.ok(before.every((x) => x.close === null), 'three sockets open: the app\'s, and a probe of each kind');
  const ended = await fetch(`${info.issuer}/end-session?client_id=${info.clientId}`);
  assert.equal(ended.status, 200);
  await until('the three sockets to close', async () => (await sockets()).slice(0, 3).every((x) => x.close !== null), 20000);
  const closed = (await sockets()).slice(0, 3);
  assert.ok(closed.every(dead), `every socket closes 4401 session_ended: ${JSON.stringify(closed)}`);
  await page.locator('[data-testid=sign-in-gate]').waitFor({ timeout: 20000 });
  assert.equal((await fetch(`${web}/v1/session`, { headers: { cookie: firstCookie } })).status, 401, 'the old cookie is dead at the server');
  check('the provider\'s back-channel logout closes the app\'s live socket and a /v1/live and a /v1/ws probe with 4401 session_ended, and the page shows the gate');

  // 5. Sign in again: the frame is the workspace's, and Sign out (the page's own button) closes the sockets the same way.
  await page.getByRole('button', { name: 'Sign in' }).click();
  await page.locator('[data-testid=access-bar]').waitFor({ timeout: 30000 });
  await page.getByText('Desktop').first().waitFor({ timeout: 15000 });
  const again = (await context.cookies()).find((c) => c.name === 'mf_sid');
  assert.notEqual(again.value, sid.value, 'a new sign-in is a new session');
  assert.equal((await snapshot()).nodes.length, 1, 'the file is the workspace\'s: the frame is still there');
  // The page loaded again after the sign-in, so its record starts over: the app's socket first, then the two probes.
  await until('the new live socket', async () => (await open(/\/v1\/live\//)).length === 1);
  await probe(page, 'live');
  await probe(page, 'ws');
  await until('both new probes to be open', async () => (await sockets()).length === 3 && (await sockets()).every((x) => x.opened));
  await page.getByRole('button', { name: 'Sign out' }).click();
  await page.locator('[data-testid=sign-in-gate]').waitFor({ timeout: 20000 });
  await until('the probes to close', async () => (await sockets()).slice(1, 3).every((x) => x.close !== null), 20000);
  const probes = (await sockets()).slice(1, 3);
  assert.ok(probes.every(dead), `Sign out closes the sockets 4401 session_ended: ${JSON.stringify(probes)}`);
  assert.equal((await context.cookies()).find((c) => c.name === 'mf_sid'), undefined, 'the cookie is gone');
  assert.equal((await fetch(`${web}/v1/session`, { headers: { cookie: `mf_sid=${again.value}` } })).status, 401, 'the second cookie is dead at the server too');
  check('a second sign-in shows the same frame; Sign out closes a /v1/live and a /v1/ws probe with 4401 session_ended, shows the gate and kills the cookie at the server');

  // 6. No credential anywhere the page, the console or the network could show it.
  const stored = await page.evaluate(() => JSON.stringify([{ ...localStorage }, { ...sessionStorage }, document.documentElement.outerHTML]));
  const secrets = [sid.value, again.value];
  const jwt = /eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\./;
  const visible = [...watch.console, ...watch.urls, ...watch.bodies, ...stackLines, stored];
  for (const v of secrets) assert.equal(visible.filter((t) => t.includes(v)).length, 0, 'a cookie value is nowhere the page or the output shows');
  assert.equal(visible.filter((t) => jwt.test(t)).length, 0, 'no token is in the console, a response, storage, the page or the recipe\'s output');
  assert.equal(watch.headers.filter((h) => Object.keys(h).some((k) => k.toLowerCase() === 'authorization')).length, 0, 'no request of the page carries an Authorization header');
  assert.equal(watch.urls.filter((u) => /\/v1\//.test(u) && !u.startsWith(web)).length, 0, 'every call is to the page\'s own origin');
  // After a sign-in ends the app's live socket tries once more with the dead cookie before the gate takes over, and the browser
  // logs that refused handshake (two sign-ins ended: two lines). It is the one console error expected, and only for the live path.
  const refused = /^WebSocket connection to 'ws:\/\/127\.0\.0\.1:\d+\/v1\/live\/file_dev\?after=\d+' failed: HTTP Authentication failed; no valid credentials available$/;
  assert.deepEqual(watch.errors.filter((e) => !refused.test(e)), []);
  assert.ok(watch.errors.length <= 2, `at most one refused reconnect for each ended sign-in: ${watch.errors.length}`);
  // The refusals the page meets are the ones it asks for: the gate asks who it is (401), the access screens' poll may reach a session
  // that has just ended (401, which is how the page learns it), and a file the server does not know yet is a 404.
  const unexpected = watch.failed.filter((f) => !/^401 \/v1\/(session|grants|approvals)$/.test(f) && !/^404 \/v1\/files\/file_dev(\/batches|\/checkpoints)?$/.test(f));
  assert.deepEqual(unexpected, []);
  check('no cookie value or token in the console, any address, any header the page set, any response, storage or the page, and no console error');
}

try {
  await main();
  console.log(`${passed} checks passed`);
} catch (e) {
  console.error(`FAIL after ${passed} checks: ${e.stack ?? e}`);
  process.exitCode = 1;
} finally {
  cleanup();
}
