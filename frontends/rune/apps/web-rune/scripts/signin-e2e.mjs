// The Rune web page against the REAL sign-in stack (E8.4.2, ADR-0022; the Rune twin of `packages/web-access/scripts/signin-e2e.mjs`):
//
//   bash frontends/rune/apps/web-rune/build.sh
//   cargo build -p meldframe-server -p meldframe-fake-idp
//   node frontends/rune/apps/web-rune/scripts/signin-e2e.mjs [--dir DIR]          (just web-rune-signin-e2e)
//
// It runs `scripts/dev-signin.sh` (the recipe of `just dev-signin`: the fake identity provider as a process and `meldframe-server`
// as `main.rs` starts it in a deployment, in memory, serving the Rune build from its own origin, with the server's own page headers)
// on a free loopback port and drives Chromium through it with real cookies, on the editor root at `/?live=1`. Playwright comes from
// NODE_PATH. `MELDFRAME_SERVER_BIN` and `MELDFRAME_FAKE_IDP_BIN` name other binaries (`CARGO_TARGET_DIR` moves the directory they are
// looked for in), `--dir` another build. Chromium only. The page is drawn on a canvas and with Rune elements, so the checks read the
// element tree the app publishes (`globalThis.__meldframeTree`) and the accessibility mirror, and press a control at the centre of
// its rectangle with the mouse, as `smoke-live-editor.mjs` does. What it asks is listed in the `section` calls below.
// Not run: any browser but Chromium, Postgres, a real provider or Gatehouse, TLS (the cookie is the `http` loopback `mf_sid`, not
// `__Host-`), a screen reader. The person is the fake's scripted one, with no password screen.
import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { counters } from './a11y-lib.mjs';
import { freePort, readTree, until } from './live-lib.mjs';
import { describeViolation, judgeCredentials, judgePolicy, judgeSiteHeaders, judgeViolations, KNOWN_CONSOLE, pkce, start, stop, textUnder, unexpectedFailed } from './signin-lib.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, '..', '..', '..', '..', '..');
const args = process.argv.slice(2);
const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
const dir = arg('--dir', join(here, '..', '.web'));
const c = counters();
let passed = 0;
let gaps = 0;
const check = (ok, what, detail) => {
    if (c.check(ok, what, detail)) passed += 1;
};
const gap = (holds, what, detail) => {
    if (c.gap(holds, what, detail)) gaps += 1;
};
/** The line the browser writes for the page's live socket when the dead cookie is refused at the handshake. */
const REFUSED_SOCKET = /^WebSocket connection to 'wss?:\/\/127\.0\.0\.1:\d+\/v1\/live\/file_dev\?after=\d+' failed: (HTTP Authentication failed; no valid credentials available)?$/;
const file = 'file_dev';

/** What every document of the context records: the sockets it opens and how each closes, and the policy violations it reports. */
const recorder = () => {
    const Native = globalThis.WebSocket;
    const doc = Math.random().toString(36).slice(2);
    globalThis.__doc = doc;
    globalThis.__ws = [];
    // The page loads itself again when the person is signed out (the way back to the gate), which takes its own list with it: every
    // change of a socket is also told to the script, which keeps them by document.
    globalThis.WebSocket = class extends Native {
        constructor(...a) {
            super(...a);
            const rec = { url: String(a[0]), opened: false, close: null };
            const at = globalThis.__ws.push(rec) - 1;
            const tell = () => globalThis.__socket(doc, at, { ...rec });
            tell();
            this.addEventListener('open', () => ((rec.opened = true), tell()));
            this.addEventListener('close', (e) => ((rec.close = { code: e.code, reason: e.reason }), tell()));
        }
    };
    document.addEventListener('securitypolicyviolation', (e) =>
        globalThis.__violation({ doc, effectiveDirective: e.effectiveDirective, blockedURI: e.blockedURI, disposition: e.disposition, sourceFile: e.sourceFile, lineNumber: e.lineNumber }),
    );
    // The app sets this property once for every frame it draws: the first one marks a document that booted the app.
    let value;
    Object.defineProperty(globalThis, '__meldframeTree', {
        configurable: true,
        get: () => value,
        set: (v) => {
            if (!globalThis.__booted) globalThis.__bootedDoc(doc);
            value = v;
            globalThis.__booted = true;
        },
    });
};

async function main() {
    const target = process.env.CARGO_TARGET_DIR ?? join(root, 'target');
    const server = process.env.MELDFRAME_SERVER_BIN ?? join(target, 'debug', 'meldframe-server');
    const idp = process.env.MELDFRAME_FAKE_IDP_BIN ?? join(target, 'debug', 'meldframe-fake-idp-serve');
    for (const bin of [server, idp]) if (!existsSync(bin)) throw new Error(`no binary at ${bin}: run \`cargo build -p meldframe-server -p meldframe-fake-idp\``);
    if (!existsSync(join(dir, 'index.html'))) throw new Error(`the Rune page is not built at ${dir}: run \`bash frontends/rune/apps/web-rune/build.sh\``);
    const port = await freePort();
    const env = { ...process.env, MELDFRAME_DEV_SIGNIN_PORT: String(port), MELDFRAME_DEV_SIGNIN_NO_BUILD: '1', MELDFRAME_SERVER_BIN: server, MELDFRAME_FAKE_IDP_BIN: idp, MELDFRAME_WEB_DIR: dir, MELDFRAME_FAKE_IDP_AGENT_CLIENT_ID: 'meldframe-agent', MELDFRAME_FAKE_IDP_AGENT_REDIRECT: 'http://127.0.0.1:33418/callback' };
    delete env.DATABASE_URL;
    delete env.MELDFRAME_REVIEWERS;
    const stack = start('bash', [join(root, 'scripts', 'dev-signin.sh')], { cwd: root, env });
    process.on('exit', () => stop(stack));
    try {
        const ready = await until({ waitForTimeout: (ms) => new Promise((r) => setTimeout(r, ms)) }, () => {
            if (stack.child.exitCode !== null) throw new Error(`the recipe exited: ${stack.lines.join(' | ')}`);
            return stack.lines.find((l) => l.startsWith('READY '));
        }, 180_000);
        if (!ready) throw new Error(`the stack did not print READY: ${stack.lines.join(' | ')}`);
        const info = JSON.parse(ready.slice(6));
        assert.equal(info.origin, `http://127.0.0.1:${port}`);
        check(true, 'the recipe starts the provider and the real server and says where they are');
        const browser = await chromium.launch();
        try {
            await run(browser, info, stack.lines);
        } finally {
            await browser.close();
        }
    } finally {
        stop(stack);
    }
}

async function run(browser, info, stackLines) {
    const web = info.origin;
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
    const watch = { console: [], errors: [], urls: [], headers: [], bodies: [], failed: [], violations: [], documents: [], boots: [], sockets: new Map() };
    // One list of violations for each document that has booted the app: the page (re)loads on every sign-in and sign-out.
    await context.exposeFunction('__violation', (v) => watch.violations.push({ doc: v.doc, text: describeViolation(v) }));
    await context.exposeFunction('__bootedDoc', (doc) => watch.boots.push(doc));
    // The sockets of each document, as the page last told them (`recorder`): `watch.sockets.get(doc)[i]`.
    await context.exposeFunction('__socket', (doc, i, rec) => {
        if (!watch.sockets.has(doc)) watch.sockets.set(doc, []);
        watch.sockets.get(doc)[i] = rec;
    });
    await context.addInitScript(recorder);
    const page = await context.newPage();
    page.on('console', (m) => {
        watch.console.push(m.text());
        // The browser logs each failed request as an error: the failed requests are judged by their own list.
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
        if (r.request().resourceType() === 'document') watch.documents.push({ url: r.url(), status: r.status(), headers: r.headers() });
        const type = r.headers()['content-type'] ?? '';
        if (/json|text|javascript/.test(type) && !/\.js$/.test(r.url())) watch.bodies.push(await r.text().catch(() => ''));
    });
    try {
        await steps(page, context, info, web, watch, stackLines);
    } catch (e) {
        console.error(`the page said: ${await page.locator('body').innerText().catch(() => '')}`);
        console.error(`sockets: ${JSON.stringify([...watch.sockets])}`);
        console.error(`tree keys: ${JSON.stringify((await readTree(page).catch(() => ({ elements: [] }))).elements.map((x) => x.key).filter(Boolean))}`);
        throw e;
    }
    await context.close();
}

/** The policy as the real server sends it, and what the page did under it (every document that booted the app is one boot). */
function judgePage(watch) {
    const docs = watch.documents.filter((d) => d.status === 200 && /\/(\?live=1&poll=off)?$/.test(d.url));
    const bad = docs.filter((d) => !judgePolicy(d.headers['content-security-policy']).ok || judgeSiteHeaders(d.headers).length > 0);
    check(docs.length >= 4 && bad.length === 0, `every one of the ${docs.length} documents the page loaded came with the server's policy (script-src 'self' 'wasm-unsafe-eval', connect-src 'self', no unsafe-inline or unsafe-eval) and nosniff and no-referrer`, JSON.stringify(bad.map((d) => judgePolicy(d.headers['content-security-policy']))));
    const verdict = judgeViolations(watch.boots.map((doc) => watch.violations.filter((v) => v.doc === doc).map((v) => v.text)));
    check(verdict.unknown.length === 0, `no securitypolicyviolation in any of the ${watch.boots.length} boots of the app but the known one`, verdict.unknown.join(' | '));
    // KNOWN GAP, asserted as one (csp-page.mjs): Rune's glue adds a <style> for its print rule, which the policy refuses, once at each boot.
    gap(verdict.wrongCount.length === 0 && watch.boots.length > 0, `the known violation (Rune's print stylesheet, style-src-elem at bridge.js) is there once in each of the ${watch.boots.length} boots`, `the known gap closed or grew: ${JSON.stringify(verdict.wrongCount)}`);
    const known = watch.console.filter((l) => KNOWN_CONSOLE.test(l)).length;
    gap(known === watch.boots.length, 'and its console line once in each boot', `${known} line(s) for ${watch.boots.length} boot(s)`);
}

/** The first request of any MCP client: an `initialize` with the bearer token. */
const initialize = (web, token) =>
    fetch(`${web}/mcp`, {
        method: 'POST',
        headers: { 'content-type': 'application/json', accept: 'application/json, text/event-stream', authorization: `Bearer ${token}` },
        body: '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"probe","version":"0"}}}',
    });

/** An agent's access token from the fake provider: the code flow with PKCE of a public client, for the resource `<origin>/mcp`. */
async function agentToken(info, web) {
    const redirect = 'http://127.0.0.1:33418/callback';
    const { verifier, challenge } = pkce();
    const q = new URLSearchParams({ response_type: 'code', client_id: 'meldframe-agent', redirect_uri: redirect, code_challenge: challenge, code_challenge_method: 'S256', scope: 'offline_access', resource: `${web}/mcp`, state: 'agent1' });
    const sent = await fetch(`${info.issuer}/authorize?${q}`, { redirect: 'manual' });
    assert.equal(sent.status, 302, 'the provider sends the agent back with a code');
    const code = new URL(sent.headers.get('location')).searchParams.get('code');
    const form = new URLSearchParams({ grant_type: 'authorization_code', code, code_verifier: verifier, client_id: 'meldframe-agent', redirect_uri: redirect, resource: `${web}/mcp` });
    const got = await fetch(`${info.issuer}/token`, { method: 'POST', headers: { 'content-type': 'application/x-www-form-urlencoded' }, body: form });
    assert.equal(got.status, 200, 'the provider gives the agent an access token');
    return (await got.json()).access_token;
}

/** An agent's grant waits, the person allows it from Connected agents with Change and Delete, the agent's delete waits in Approvals and is allowed. */
async function agentGrant(page, info, web, { tree, has, pressKey, snapshot }) {
    const token = await agentToken(info, web);
    const asked = await initialize(web, token);
    check(asked.status === 403 && (await asked.json()).error.code === 'grant_pending', 'an agent with an access token from the provider is told its grant waits for a person (403 grant_pending)');
    const listed = () => page.evaluate(() => fetch('/v1/grants').then((r) => r.json()));
    const grant = (await listed()).grants[0];
    check((await listed()).total === 1 && grant.state === 'pending', 'and the server lists it as pending', JSON.stringify(grant));
    await pressKey('open-agents');
    check(await until(page, () => has(`grant-${grant.id}`), 15_000), 'Connected agents shows the agent as a row (read from the real server)');
    const buttons = async () => (await tree()).elements.filter((e) => e.role === 'button' && e.key?.endsWith(`-${grant.id}`) && !e.key.startsWith('tier-')).map((e) => e.key.slice(0, -grant.id.length - 1));
    check(JSON.stringify(await buttons()) === JSON.stringify(['approve', 'deny']), 'with the buttons a waiting grant has, Approve and Deny', JSON.stringify(await buttons()));
    const mirror = await page.locator('[data-rune-a11y]').first().ariaSnapshot();
    check(/button "Approve /.test(mirror) && /switch "[^"]*Read/.test(mirror), 'and they, and the three tier lines as switches, are in the accessibility mirror');
    await pressKey(`tier-change-${grant.id}`);
    await pressKey(`tier-delete-${grant.id}`);
    await pressKey(`approve-${grant.id}`);
    const active = await until(page, async () => ((await listed()).grants[0].state === 'active' ? (await listed()).grants[0] : null), 15_000);
    check(active && ['read', 'change', 'delete'].every((t) => active.cap.includes(t)), 'Approve with the two tiers picked makes the grant active at the server, with Read, Change and Delete', JSON.stringify(active?.cap));
    const ok = await initialize(web, token);
    check(ok.status === 200, 'and the agent\'s next call to /mcp is let in (200)', String(ok.status));
    check(await until(page, async () => (await buttons()).join() === 'revoke', 10_000), 'the row now offers Revoke', JSON.stringify(await buttons()));
    // The agent writes a frame of its own in the person's file, which shows in the person's Layers panel over the live socket, and then
    // asks to delete it: that waits for a person.
    const send = (key, command) => fetch(`${web}/v1/files/file_dev/tools/apply_commands`, { method: 'POST', headers: { 'content-type': 'application/json', authorization: `Bearer ${token}` }, body: JSON.stringify({ ops: [{ key, command }] }) });
    const added = await (await send('agent-add-1', { type: 'addNode', node: { id: 'agent_frame', type: 'frame', name: 'Agent frame', w: 300, h: 200 } })).json();
    check(added.accepted?.[0]?.written === true, 'the agent writes a frame in the person\'s file with its token (Change tier)', JSON.stringify(added));
    const rowNames = async () => (await tree()).elements.filter((e) => /^name-/.test(e.key ?? '')).map((e) => e.text);
    check(await until(page, async () => (await rowNames()).includes('Agent frame'), 15_000), 'and it shows in the person\'s Layers panel over the cookie\'s live socket, with no reload', (await rowNames()).join(', '));
    const del = (key) => send(key, { type: 'removeNode', id: 'agent_frame' });
    const waiting = await (await del('agent-del-1')).json();
    check(waiting.error?.code === 'approval_required' && /^apr_/.test(waiting.error?.approvalId ?? ''), 'the agent\'s delete of the frame waits for a person (approval_required)', JSON.stringify(waiting));
    await page.keyboard.press('Escape');
    await pressKey('open-approvals');
    const approval = waiting.error.approvalId;
    check(await until(page, () => has(`approval-${approval}`), 20_000), 'Approvals lists that request (the open screen asks again every 5 seconds)');
    const labels = await page.locator('[data-rune-a11y]').first().ariaSnapshot();
    check(/button "Approve once/.test(labels) && /button "Deny/.test(labels) && !/Approve always/.test(labels), 'with the two answers, Approve once and Deny, and no third');
    await pressKey(`approve-${approval}`);
    const retry = await until(page, async () => {
        const r = await (await del('agent-del-1')).json();
        return r.accepted?.[0]?.written === true ? r : null;
    }, 15_000);
    check(retry && (await snapshot()).nodes.length === 1, 'Approve once lets the agent\'s retry through: its frame is gone from the server\'s file and the person\'s own stays', JSON.stringify(retry));
    check(await until(page, async () => !(await has(`approval-${approval}`)), 15_000), 'and the request leaves the screen');
    await page.keyboard.press('Escape');
    await pressKey('open-agents');
    check(await until(page, () => has(`revoke-${grant.id}`), 10_000), 'Connected agents offers Revoke on the active agent');
    await pressKey(`revoke-${grant.id}`);
    const revoked = await until(page, async () => ((await listed()).grants[0].state === 'revoked' ? 1 : null), 15_000);
    const after = await initialize(web, token);
    check(revoked && after.status === 403 && (await after.json()).error.code === 'grant_revoked', 'Revoke ends the grant at the server and the agent\'s next call is refused (403 grant_revoked)');
    check(await until(page, () => has(`allow-again-${grant.id}`), 10_000), 'and the row offers Allow again');
    await page.keyboard.press('Escape');
}

async function steps(page, context, info, web, watch, stackLines) {
    // The sockets of one document: the one `session` names, the document that booted the app for the sign-in under test.
    let signedDoc = null;
    const docOf = () => page.evaluate(() => globalThis.__doc);
    const sockets = async () => watch.sockets.get(signedDoc ?? (await docOf())) ?? [];
    const live = async () => (await sockets()).filter((s) => /\/v1\/live\//.test(s.url) && s.opened && s.close === null);
    const snapshot = () => page.evaluate((f) => fetch(`/v1/files/${f}`).then((r) => r.json()), file);
    const tree = () => readTree(page);
    const has = async (key) => (await tree()).elements.some((e) => e.key === key);
    const pressKey = async (key, ms = 5_000) => {
        const el = await until(page, async () => (await tree()).elements.find((e) => e.key === key), ms);
        assert.ok(el, `no element ${key} to press`);
        await page.mouse.click(el.rect[0] + el.rect[2] / 2, el.rect[1] + el.rect[3] / 2);
    };
    const booted = () => page.evaluate(() => globalThis.__booted === true).catch(() => false);
    const sign = async (word) => page.getByRole('link', { name: word });

    // 1. No session: the gate, and nothing else started.
    // `poll=off`: since the polling fallback a page whose socket is refused three times polls and says Connected, which would make the
    // banner after an ended sign-in depend on the jitter of the app's backoff, and a poll with a dead cookie is a 401 on the file.
    await page.goto(`${web}/?live=1&poll=off`);
    await page.locator('#status a').waitFor({ timeout: 20_000 });
    check((await page.locator('#status a').innerText()) === 'Sign in' && /^\/v1\/auth\/login\?return_to=/.test(await page.locator('#status a').getAttribute('href')), 'a page with no session shows the gate: words and a Sign in link to /v1/auth/login');
    const asked = watch.urls.map((u) => new URL(u).pathname);
    // The glue script (`app.js` and Rune's snippets) is imported before the gate decides (`boot.js`); the wasm, the scene and the file are not.
    check(!asked.some((p) => /\/v1\/(files|live|ws|assets|grants|approvals)|app_bg\.wasm|scene\.json/.test(p)) && asked.filter((p) => p === '/v1/session').length === 1, 'and it asked only who is signed in, once: no file, no socket, no wasm, no scene', asked.join(' '));
    check((await page.locator('canvas').count()) === 0 && !(await booted()), 'no canvas and no app frame under the gate');
    const gate = watch.documents.find((d) => d.url === `${web}/?live=1&poll=off`);
    check(gate !== undefined && judgePolicy(gate.headers['content-security-policy']).ok && judgeSiteHeaders(gate.headers).length === 0, 'the page came with the server\'s policy and headers', JSON.stringify([gate && judgePolicy(gate.headers['content-security-policy']), gate && judgeSiteHeaders(gate.headers)]));

    // 2. Sign in through the provider and back: the editor opens, on a file the server does not know yet.
    await page.locator('#status a').click();
    await page.waitForFunction(() => globalThis.__booted === true, null, { timeout: 60_000 });
    signedDoc = await docOf();
    check(new URL(page.url()).pathname === '/' && new URL(page.url()).search === '?live=1&poll=off', 'Sign in goes through the provider and back to the same page and query', page.url());
    const session = await page.evaluate(() => fetch('/v1/session').then((r) => r.json()));
    const sid = (await context.cookies()).find((x) => x.name === 'mf_sid');
    check(/^person:/.test(session.actor) && sid?.httpOnly === true && (await page.evaluate(() => document.cookie)) === '', 'the session is a person\'s and its cookie is HttpOnly: the page cannot read it', JSON.stringify({ actor: session.actor, httpOnly: sid?.httpOnly }));
    check(await until(page, async () => (await live()).length === 1, 20_000), 'the app\'s own live socket for the file is open');
    check(await until(page, () => has('empty-state'), 20_000), 'the editor opens Connected on an empty file: the empty state is up');

    // 3. An edit through the real control is one POST of one op, and the server's file holds the frame.
    const posts = [];
    page.on('request', (r) => r.method() === 'POST' && /\/tools\/apply_commands$/.test(r.url()) && posts.push(r.postDataJSON()));
    await pressKey('add-frame');
    const filed = await until(page, async () => {
        const s = await snapshot();
        return s.error ? null : s;
    }, 15_000);
    check(posts.length === 1 && posts[0].ops.length === 1 && posts[0].ops[0].command.type === 'addNode' && filed.seq === 1 && filed.nodes.length === 1 && filed.nodes[0].lastActor === session.actor, 'Add a frame is one POST of one op, and the server\'s file holds that one frame, made by the signed-in person', JSON.stringify({ posts: posts.length, seq: filed.seq, actor: filed.nodes?.[0]?.lastActor }));
    check(await until(page, async () => !(await has('empty-state')), 10_000), 'and the empty state goes');

    // 4. The bar of a person.
    const barNames = async () => (await tree()).elements.filter((e) => ['open-approvals', 'open-agents', 'sign-out'].includes(e.key)).map((e) => `${e.role} ${e.label ?? e.text}`);
    check(await until(page, async () => (await barNames()).length === 3, 15_000), 'the bar for a person is drawn', JSON.stringify(await barNames()));
    const mirror = await page.locator('[data-rune-a11y]').first().ariaSnapshot();
    check(['Approvals', 'Connected agents', 'Sign out'].every((n) => new RegExp(`button "${n}`).test(mirror)), 'and its three buttons are in the accessibility mirror by name: Approvals, Connected agents, Sign out');

    // 5. The two screens open on the empty state.
    const grants = [];
    page.on('response', (r) => /\/v1\/(grants|approvals)$/.test(r.url()) && grants.push(`${new URL(r.url()).pathname} ${r.status()}`));
    await pressKey('open-agents');
    check(await until(page, () => has('agents-dialog'), 10_000), 'Connected agents opens as a dialog');
    check(await until(page, async () => textUnder(await tree(), 'list-empty') !== '' || (await has('list-empty')), 10_000), 'on the empty state once the server has answered');
    await page.keyboard.press('Escape');
    check(await until(page, async () => !(await has('agents-dialog')), 5_000), 'Escape closes it');
    await pressKey('open-approvals');
    check(await until(page, () => has('approvals-dialog'), 10_000) && (await until(page, () => has('list-empty'), 10_000)), 'Approvals opens on its empty state');
    await page.keyboard.press('Escape');
    check(grants.includes('/v1/grants 200') && grants.includes('/v1/approvals 200'), 'both lists were read from the real server (200)', grants.join(' '));

    // 6. An agent asks to work in the person's designs: the grant waits, and the person allows it from the screen.
    await agentGrant(page, info, web, { tree, has, pressKey, snapshot });

    // 7. The provider ends the sign-in by back channel: every socket the cookie opened closes 4401 session_ended.
    const probe = (kind, on = page) => on.evaluate((k) => new WebSocket(`${location.origin.replace('http', 'ws')}${k === 'live' ? '/v1/live/file_dev?after=0' : '/v1/ws'}`) && true, kind);
    // The probes are opened from a second page of the same context (the same cookie): the app's page loads itself again as soon as its own
    // socket is seen to close, and a probe of its own would go with it before its close frame was read.
    const side1 = await context.newPage();
    await side1.goto(`${web}/v1/health`);
    const side1Doc = await side1.evaluate(() => globalThis.__doc);
    const probes1 = () => watch.sockets.get(side1Doc) ?? [];
    await probe('live', side1);
    await probe('ws', side1);
    check(await until(page, async () => (await sockets()).length === 1 && (await sockets())[0].opened && probes1().length === 2 && probes1().every((x) => x.opened), 15_000), 'the app\'s live socket and, from a second page with the same cookie, a probe of /v1/live and one of /v1/ws are open');
    const dead = (x) => x.close?.code === 4401 && x.close?.reason === 'session_ended';
    const firstCookie = `mf_sid=${sid.value}`;
    const ended = await fetch(`${info.issuer}/end-session?client_id=${info.clientId}`);
    check(ended.status === 200, 'the provider ends the sign-in (its end-session answers 200)', String(ended.status));
    await until(page, async () => [...(await sockets()), ...probes1()].every((x) => x.close !== null), 20_000);
    check([...(await sockets()), ...probes1()].every(dead), 'the back-channel logout closes the app\'s socket and both probes with 4401 session_ended', JSON.stringify([...(await sockets()), ...probes1()]));
    await side1.close();
    check((await fetch(`${web}/v1/session`, { headers: { cookie: firstCookie } })).status === 401, 'and the old cookie is a 401 at the server');
    // The page goes back to its gate by itself. The app asked the server who is signed in when its socket was lost (the browser reports a
    // socket refused for a dead cookie as a plain 1006, so a lost connection is the one moment it can learn the sign-in ended), the server
    // said 401, and the page loaded itself again: `boot.js` asked for the session, met the 401 and shows the gate, with no editor and
    // none of the app's sockets, and nothing was pressed or reloaded from here.
    const onGate = async () => {
        await page.locator('#status a').waitFor({ timeout: 30_000 });
        return (await page.locator('#status').innerText()).startsWith('Sign in to open your designs') && (await page.locator('canvas').count()) === 0 && !(await booted());
    };
    check(await onGate(), 'after the provider ended the sign-in the page shows the gate by itself (Sign in, no canvas, no app), with no reload from here');
    // The sockets of the document that is up now (the gate's): `sockets()` is the sign-in under test's, which the page has left.
    const inGate = async () => watch.sockets.get(await docOf()) ?? [];
    check((await inGate()).length === 0, 'and the document of the gate holds no socket of the app', JSON.stringify(await inGate()));

    // 8. A second sign-in is a new session that shows the frame the first one made; Sign out, the page's own button, ends it, and the
    // page goes back to the gate the same way, and a third sign-in works.
    await page.locator('#status a').click();
    await page.waitForFunction(() => globalThis.__booted === true, null, { timeout: 60_000 });
    signedDoc = await docOf();
    const again = await until(page, async () => (await context.cookies()).find((x) => x.name === 'mf_sid'), 10_000);
    check(again && again.value !== sid.value, 'a new sign-in is a new session (another cookie)');
    check(await until(page, async () => (await tree()).elements.some((e) => /^name-/.test(e.key ?? '')) && (await has('access-bar')), 30_000), 'the editor shows the frame the first sign-in made (the file is the workspace\'s) and the bar of a person');
    check((await snapshot()).nodes.length === 1, 'and the server\'s file still holds that one frame');
    await until(page, async () => (await live()).length === 1, 20_000);
    // The page loads itself again as soon as Sign out is answered, which takes its own sockets with it before their close is seen, so the
    // two probes are opened from a second page of the same context (the same cookie, and no app that reloads): they are what shows the
    // server closing the sockets of the ended session.
    const side = await context.newPage();
    await side.goto(`${web}/v1/health`);
    const sideDoc = await side.evaluate(() => globalThis.__doc);
    const probes = () => watch.sockets.get(sideDoc) ?? [];
    await probe('live', side);
    await probe('ws', side);
    check(await until(page, async () => probes().length === 2 && probes().every((x) => x.opened), 15_000), 'the two probes (a /v1/live and a /v1/ws socket, opened from a second page with the same cookie) are open before Sign out, beside the app\'s own live socket');
    await pressKey('sign-out');
    await until(page, async () => probes().every((x) => x.close !== null), 20_000);
    check(probes().every(dead), 'Sign out closes both probes with 4401 session_ended', JSON.stringify(probes()));
    await side.close();
    check(!(await context.cookies()).some((x) => x.name === 'mf_sid') && (await fetch(`${web}/v1/session`, { headers: { cookie: `mf_sid=${again.value}` } })).status === 401, 'the cookie is gone from the browser and the second cookie is a 401 at the server');
    check(await onGate(), 'and after Sign out the page shows the gate by itself: Sign in, no canvas, no app, so no editor on a dead cookie and no bar of a person');
    check((await inGate()).length === 0, 'with none of the app\'s sockets in the document of the gate');
    await page.locator('#status a').click();
    await page.waitForFunction(() => globalThis.__booted === true, null, { timeout: 60_000 });
    signedDoc = await docOf();
    const third = await until(page, async () => (await context.cookies()).find((x) => x.name === 'mf_sid'), 10_000);
    check(third && third.value !== again.value && third.value !== sid.value, 'a sign-in after Sign out is a third session (another cookie)');
    check(await until(page, async () => (await live()).length === 1 && (await has('access-bar')), 30_000), 'and the editor opens on it, with its live socket and the bar of a person');

    // 8b. What a sign-out costs is said at the gate. The page's own writes are cut (the connection is lost as far as the app can tell), so an
    // edit made through the real New frame menu waits in the app and is never sent; then the provider ends the sign-in, the page returns
    // to its gate, and the gate says in fixed words that one change was not saved (the app left the number in the session storage, one key,
    // before the page loaded itself again). A page that loads again afterwards says nothing.
    await page.route('**/tools/apply_commands', (route) => route.abort('connectionrefused'));
    await pressKey('frame-presets');
    await pressKey('preset-a4');
    await new Promise((resolve) => setTimeout(resolve, 1_500)); // the app's request is cut; the edit stays queued
    check((await snapshot()).nodes.length === 1, 'an edit made while the page cannot write (New frame, A4) never reaches the server, which still holds one frame');
    const endedAgain = await fetch(`${info.issuer}/end-session?client_id=${info.clientId}`);
    check(endedAgain.status === 200, 'the provider ends the third sign-in as well');
    check(await onGate(), 'and the page shows the gate by itself');
    const GATE_LINE = 'You were signed out. 1 unsent change was not saved.';
    const gateText = await page.locator('#status').innerText();
    check(gateText.includes(GATE_LINE), 'with one line in fixed words: one unsent change was not saved', gateText);
    check((await page.evaluate(() => sessionStorage.getItem('meldframe.unsent'))) === null, 'the count is read once and its key is cleared from the session storage');
    await page.unroute('**/tools/apply_commands');
    await page.reload();
    await page.locator('#status a').waitFor({ timeout: 20_000 });
    check(!(await page.locator('#status').innerText()).includes('unsent'), 'a gate loaded again says nothing of it');
    await page.locator('#status a').click();
    await page.waitForFunction(() => globalThis.__booted === true, null, { timeout: 60_000 });
    signedDoc = await docOf();
    const fourth = await until(page, async () => (await context.cookies()).find((x) => x.name === 'mf_sid'), 10_000);
    check(fourth && ![sid.value, again.value, third.value].includes(fourth.value), 'a sign-in after it is a fourth session (another cookie) and the editor opens');
    check(await until(page, async () => (await live()).length === 1 && (await has('access-bar')), 30_000), 'with its live socket and the bar of a person');

    // 9. The policy: the server's headers on every document and file of the page, no violation but the known one of Rune's own glue.
    judgePage(watch);
    // 10. No credential anywhere the page, the console or the network could show it.
    const stored = await page.evaluate(() => JSON.stringify([{ ...localStorage }, { ...sessionStorage }, document.documentElement.outerHTML]));
    const found = judgeCredentials({ secrets: [sid.value, again.value, third.value, fourth.value], texts: [...watch.console, ...watch.urls, ...watch.bodies, ...stackLines, stored], headers: watch.headers });
    check(found.length === 0, 'no cookie value or token in the console, any address, any header the page set, any response, storage, the page or the stack\'s output', found.join('; '));
    check(watch.urls.filter((u) => /\/v1\//.test(u) && !u.startsWith(web)).length === 0, 'every call of the page is to its own origin');
    const failed = unexpectedFailed(watch.failed);
    check(failed.length === 0, 'every refusal the page met is one it asks for (the gate and the screens asking who is signed in: 401; a file the server does not know yet: 404)', failed.join(' | '));
    const own = watch.errors.filter((e) => !KNOWN_CONSOLE.test(e) && !REFUSED_SOCKET.test(e));
    check(own.length === 0, 'no console error or page error but the known policy line of Rune\'s glue and the browser\'s line for a socket the dead cookie was refused', own.join(' | '));
}

try {
    await main();
    console.log(c.failed === 0 ? `signin-e2e: ok, ${passed} checks passed and ${gaps} known gaps asserted` : `signin-e2e: ${c.failed} check(s) failed (${passed} passed)`);
} catch (e) {
    console.error(`signin-e2e: ${e.stack ?? e}`);
    process.exitCode = 1;
}
process.exit(process.exitCode ?? (c.failed === 0 ? 0 : 1));
