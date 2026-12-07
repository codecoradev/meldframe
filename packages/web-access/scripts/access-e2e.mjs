// Browser check of the access screens against a real server and the fake provider (ADR-0022, slice 19b):
//   node packages/web-access/scripts/access-e2e.mjs
// It starts what it needs on free loopback ports, with nothing written to a file and no token in any command: the example server
// `access_seam` of `apps/server` (the sign-in and sign-out routes over the fake provider, the grants routes, the person's routes
// for approvals, the tool routes and the live socket; `cargo build -p meldframe-server --example access_seam`, or name the binary in
// MELDFRAME_ACCESS_SEAM_BIN; CARGO_TARGET_DIR moves the directory it is looked for in) and the Vite dev server of `apps/web` in
// its sign-in mode (MELDFRAME_WEB_SIGNIN=1, no token), whose address is the server's public origin. The WASM bridge must be built
// from this revision (`just wasm-build`) and Playwright comes from NODE_PATH. Chromium only.
// What it asks, with a real browser and real cookies: a page with no sign-in shows the gate and opens no file and no socket; the
// Sign in button goes through the provider and back with a cookie the page cannot read; the page then asks who it is (a person),
// shows the bar, and no request of the page carries an Authorization header; an agent that asks (a bearer token, by REST) is
// pending and the bar counts it; the Connected agents screen shows its three tier lines (Read in and locked, Change and Delete each
// on their own), Approve sends the cap that was picked, the lines lock, and the agent can write; its delete of a frame is
// `approval_required` and the Approvals screen shows it, Approve once lets that retry through and Deny keeps another refused; Revoke
// closes the agent's door and Allow again opens it; a second agent that is denied stays out; Escape closes a screen and gives the focus
// back, Tab stays inside it; Sign out ends the cookie and shows the gate; and a sign-in that the provider ends by back channel is a
// 401 on the next poll, and the page loads again into the gate.
// Not run here: any browser but Chromium, Postgres, a real provider, TLS (the cookie is the http loopback one), a screen reader.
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
  // A group of its own, so that `npx` and the Vite server under it end together.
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
      process.kill(-c.pid, 'SIGKILL');
    } catch {
      // Already gone.
    }
  }
}
process.on('exit', cleanup);

async function main() {
  const bin = process.env.MELDFRAME_ACCESS_SEAM_BIN ?? join(process.env.CARGO_TARGET_DIR ?? `${root}target`, 'debug/examples/access_seam');
  if (!existsSync(bin)) throw new Error(`no server at ${bin}: run \`cargo build -p meldframe-server --example access_seam\` (or set MELDFRAME_ACCESS_SEAM_BIN)`);
  if (!existsSync(`${root}apps/web/.wasm/meldframe_wasm.js`)) throw new Error('the WASM bridge is not built: run `just wasm-build`');

  const port = await freePort();
  const web = `http://127.0.0.1:${port}`;
  const seam = start(bin, ['--origin', web], {});
  const ready = await until('the server to print its address', () => seam.lines.find((l) => l.startsWith('READY ')), 30000);
  const server = JSON.parse(ready.slice(6)).server;
  const env = { ...process.env, MELDFRAME_WEB_SIGNIN: '1', MELDFRAME_SERVER: server, VITE_CONFIG_NATIVE_IGNORE_WARNING: 'true' };
  delete env.MELDFRAME_WEB_TOKEN;
  start('npx', ['vite', '--port', String(port), '--strictPort', '--host', '127.0.0.1'], { cwd: `${root}apps/web`, env });
  await until('the dev server', async () => (await fetch(web)).ok, 60000);
  check('the server and the page are up, the page without a token');

  const browser = await chromium.launch();
  try {
    await run(browser, web, server);
  } finally {
    await browser.close();
  }
}

const file = 'file_dev';
async function agent(server, token, key, command) {
  const res = await fetch(`${server}/v1/files/${file}/tools/apply_commands`, {
    method: 'POST',
    headers: { authorization: `Bearer ${token}`, 'content-type': 'application/json' },
    body: JSON.stringify({ ops: [{ key, command }] }),
  });
  return { status: res.status, body: await res.json().catch(() => ({})) };
}
const frame = (id) => ({ type: 'addNode', node: { id, type: 'frame', name: id, w: 800, h: 400 } });
const remove = (id) => ({ type: 'removeNode', id });
const code = (r) => r.body?.error?.code;
async function tokenFor(server, client) {
  const res = await fetch(`${server}/dev/agent-token${client ? `?client=${client}` : ''}`, { method: 'POST' });
  return (await res.json()).token;
}

async function run(browser, web, server) {
  const context = await browser.newContext();
  const page = await context.newPage();
  try {
    await steps(page, context, web, server);
  } catch (e) {
    // What the person would have seen, to read a failure by.
    console.error(`the page said: ${await page.locator('body').innerText().catch(() => '')}`);
    throw e;
  }
  await context.close();
}

async function steps(page, context, web, server) {
  const errors = [];
  const sent = [];
  page.on('console', (m) => {
    // The browser logs each failed request as an error; the failed requests are judged by their own list below.
    if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) errors.push(m.text());
  });
  const failed = [];
  page.on('response', (r) => {
    if (r.status() >= 400) failed.push(`${r.status()} ${new URL(r.url()).pathname}`);
  });
  page.on('pageerror', (e) => errors.push(String(e)));
  page.on('request', (r) => sent.push({ url: r.url(), headers: r.headers() }));
  const dialog = (name) => page.getByRole('dialog', { name });
  const bar = (name) => page.getByRole('button', { name });
  const focused = () => page.evaluate(() => document.activeElement?.getAttribute('data-key') ?? null);

  // 1. No sign-in: the gate, and nothing of the editor.
  await page.goto(web);
  await page.locator('[data-testid=sign-in-gate]').waitFor();
  assert.equal(await page.locator('[role=application], canvas').count(), 0, 'no canvas under the gate');
  assert.equal(await page.locator('[data-testid=access-bar]').count(), 0, 'no bar under the gate');
  assert.equal(sent.filter((r) => /\/v1\/(files|live|ws)/.test(r.url)).length, 0, 'no file and no socket before a sign-in');
  assert.equal(await page.evaluate(() => document.activeElement?.id), 'gate-title', 'the gate takes the focus');
  check('a page with no sign-in shows the gate, opens no file and no socket, and takes the focus');

  // 2. Sign in through the provider.
  await page.getByRole('button', { name: 'Sign in' }).click();
  await page.locator('[data-testid=access-bar]').waitFor({ timeout: 30000 });
  const session = await page.evaluate(() => fetch('/v1/session').then((r) => r.json()));
  assert.match(session.actor, /^person:/);
  assert.deepEqual(session.tiers, ['read', 'change', 'delete']);
  const cookies = await context.cookies();
  const sid = cookies.find((c) => c.name === 'mf_sid');
  assert.ok(sid?.httpOnly, 'the sign-in cookie is HttpOnly');
  assert.equal(await page.evaluate(() => document.cookie), '', 'the page cannot read a cookie');
  assert.equal(new URL(page.url()).pathname, '/');
  check('Sign in goes through the provider and back: a person, the bar, a cookie the page cannot read');

  // 3. An agent asks: pending, and the bar counts it.
  const token = await tokenFor(server);
  const pending = await agent(server, token, 'k1', frame('f1'));
  assert.equal(code(pending), 'grant_pending', JSON.stringify(pending));
  await bar(/^Connected agents \(1 waiting\)$/).waitFor({ timeout: 12000 });
  check('an agent that asks is pending, and the bar says one is waiting');

  // 4. The Connected agents screen: three tier lines, Approve with a cap.
  await bar(/^Connected agents/).click();
  const agents = dialog('Connected agents');
  await agents.waitFor();
  assert.equal(await focused(), 'access-close', 'the focus goes into the screen');
  const row = agents.locator('li[data-key^=grant-]');
  assert.equal(await row.count(), 1);
  assert.match(await row.innerText(), /mf_agent_client/);
  const box = (tier) => row.locator(`input[data-tier=${tier}]`);
  assert.deepEqual([await box('read').isChecked(), await box('change').isChecked(), await box('delete').isChecked()], [true, false, false]);
  assert.deepEqual([await box('read').isDisabled(), await box('change').isDisabled(), await box('delete').isDisabled()], [true, false, false]);
  await box('delete').check();
  await box('change').check();
  assert.equal(await box('delete').isChecked(), true, 'Delete is picked without Change being the reason');
  await agents.getByRole('button', { name: 'Approve mf_agent_client' }).click();
  await row.and(page.locator('[data-status=active]')).waitFor();
  assert.deepEqual([await box('read').isDisabled(), await box('change').isDisabled(), await box('delete').isDisabled()], [true, true, true], 'an active grant is locked');
  assert.deepEqual([await box('read').isChecked(), await box('change').isChecked(), await box('delete').isChecked()], [true, true, true]);
  assert.equal(await agents.getByRole('button', { name: /^Approve / }).count(), 0);
  assert.equal(await agents.getByRole('button', { name: 'Revoke mf_agent_client' }).count(), 1);
  const wrote = await agent(server, token, 'k2', frame('f1'));
  assert.equal(wrote.status, 200, JSON.stringify(wrote));
  check('three tier lines (Read locked in, Delete without Change), Approve sends the cap, an active grant is locked, the agent writes');

  // 5. Escape closes it and gives the focus back.
  await page.keyboard.press('Escape');
  await agents.waitFor({ state: 'detached' });
  assert.equal(await focused(), 'open-agents');
  check('Escape closes a screen and gives the focus back to the button that opened it');

  // 6. The agent's delete waits for the person; Approve once and Deny.
  const asked = await agent(server, token, 'k3', remove('f1'));
  assert.equal(code(asked), 'approval_required', JSON.stringify(asked));
  await bar(/^Approvals \(1\)$/).waitFor({ timeout: 12000 });
  await bar(/^Approvals/).click();
  const approvals = dialog('Approvals');
  await approvals.waitFor();
  const waiting = approvals.locator('li[data-key^=approval-]');
  assert.equal(await waiting.count(), 1);
  assert.match(await waiting.innerText(), /remove_node/);
  assert.deepEqual(await approvals.getByRole('button').evaluateAll((bs) => bs.map((b) => b.textContent)), ['Close', 'Approve once', 'Deny']);
  await approvals.getByRole('button', { name: /^Approve once/ }).click();
  await waiting.waitFor({ state: 'detached' });
  const retried = await agent(server, token, 'k3', remove('f1'));
  assert.equal(retried.status, 200, JSON.stringify(retried));
  assert.equal((await agent(server, token, 'k4', frame('f2'))).status, 200);
  const second = await agent(server, token, 'k5', remove('f2'));
  assert.equal(code(second), 'approval_required');
  await waiting.waitFor({ timeout: 12000 });
  await approvals.getByRole('button', { name: /^Deny/ }).click();
  await waiting.waitFor({ state: 'detached' });
  const denied = await agent(server, token, 'k5', remove('f2'));
  assert.equal(code(denied), 'approval_denied', JSON.stringify(denied));
  check('an agent delete shows in Approvals; Approve once lets that retry through; Deny keeps another refused');

  // 7. Tab stays inside a screen.
  for (let i = 0; i < 6; i += 1) {
    await page.keyboard.press('Tab');
    assert.ok(await page.evaluate(() => document.querySelector('[role=dialog]')?.contains(document.activeElement)), `Tab ${i + 1} left the screen`);
  }
  await page.keyboard.press('Shift+Tab');
  assert.ok(await page.evaluate(() => document.querySelector('[role=dialog]')?.contains(document.activeElement)));
  await page.keyboard.press('Escape');
  check('Tab and Shift+Tab stay inside an open screen');

  // 8. Revoke and Allow again; a denied second agent stays out.
  await bar(/^Connected agents/).click();
  await agents.waitFor();
  await agents.getByRole('button', { name: 'Revoke mf_agent_client' }).click();
  await row.and(page.locator('[data-status=revoked]')).waitFor();
  assert.equal(code(await agent(server, token, 'k6', frame('f3'))), 'grant_revoked');
  assert.deepEqual(await row.getByRole('button').evaluateAll((bs) => bs.map((b) => b.textContent)), ['Allow again']);
  const other = await tokenFor(server, 'mf_agent_two');
  assert.equal(code(await agent(server, other, 'o1', frame('g1'))), 'grant_pending');
  await agents.getByRole('button', { name: 'Deny mf_agent_two' }).waitFor({ timeout: 12000 });
  await agents.getByRole('button', { name: 'Deny mf_agent_two' }).click();
  await until('the second agent to show as denied', async () => /Denied/.test(await agents.locator('li', { hasText: 'mf_agent_two' }).innerText()));
  assert.equal(code(await agent(server, other, 'o2', frame('g1'))), 'grant_revoked');
  await agents.getByRole('button', { name: 'Allow again mf_agent_client' }).click();
  await row.filter({ hasText: 'mf_agent_client' }).and(page.locator('[data-status=active]')).waitFor();
  check('Revoke shuts the agent out; a denied agent stays out; Allow again makes a new grant');
  await page.keyboard.press('Escape');

  // 9. Nothing the page sent carried a credential of its own, and nothing logged an error.
  assert.equal(sent.filter((r) => r.headers.authorization !== undefined).length, 0, 'no request of the page carries an Authorization header');
  assert.equal(sent.filter((r) => /\/v1\//.test(r.url) && !r.url.startsWith(web)).length, 0, 'every call is to the page\'s own origin');
  assert.deepEqual(errors, []);
  // The only refusals the page meets are the ones it asks for: a file the server does not know yet is a 404 (it opens empty), and
  // the example server mounts neither the batch nor the checkpoint routes (the Activity tab's lists), so those two are 404 too.
  assert.deepEqual(failed.filter((f) => !/^404 \/v1\/files\/file_dev(\/batches|\/checkpoints)?$/.test(f) && !/^401 \/v1\/session$/.test(f)), []);
  check('no request of the page carried an Authorization header, every call was to its own origin, and nothing logged an error');

  // 10. Sign out: the gate, and the cookie is gone.
  await page.getByRole('button', { name: 'Sign out' }).click();
  await page.locator('[data-testid=sign-in-gate]').waitFor({ timeout: 15000 });
  assert.equal((await context.cookies()).find((c) => c.name === 'mf_sid'), undefined);
  assert.equal((await fetch(`${web}/v1/session`)).status, 401);
  check('Sign out ends the sign-in and shows the gate');

  // 11. The provider ends the sign-in by back channel: a 401 on the next poll, and the page loads again into the gate.
  await page.getByRole('button', { name: 'Sign in' }).click();
  await page.locator('[data-testid=access-bar]').waitFor({ timeout: 30000 });
  const ended = await (await fetch(`${server}/dev/sign-in-ends`, { method: 'POST' })).json();
  assert.equal(ended.delivered, true);
  await page.locator('[data-testid=sign-in-gate]').waitFor({ timeout: 20000 });
  check('a sign-in the provider ended is a 401 on the next poll, and the page shows the gate');
  assert.deepEqual(errors, []);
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
