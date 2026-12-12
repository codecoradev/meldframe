// The rules `signin-e2e.mjs` judges a run by, with no browser: each one must pass what it should and fail what it should not.
import assert from 'node:assert/strict';
import test from 'node:test';
import { createHash } from 'node:crypto';
import { describeViolation, judgeCredentials, judgePolicy, judgeSiteHeaders, judgeViolations, KNOWN_CONSOLE, KNOWN_VIOLATION, keyed, pkce, textUnder, unexpectedFailed } from './signin-lib.mjs';

const known = 'style-src-elem blocked inline (enforce) at http://127.0.0.1:8085/snippets/rune-bcdf3621eaa7cec8/src/platform/web/bridge.js:42';
const REAL = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'";

test('a violation is told as the directive, what was blocked and where', () => {
    assert.equal(describeViolation({ effectiveDirective: 'style-src-elem', blockedURI: '', disposition: 'enforce', sourceFile: 'http://h/a.js', lineNumber: 3 }), 'style-src-elem blocked inline (enforce) at http://h/a.js:3');
    assert.ok(KNOWN_VIOLATION.test(known));
    assert.ok(!KNOWN_VIOLATION.test(known.replace('style-src-elem', 'script-src-elem')));
    assert.ok(!KNOWN_VIOLATION.test(known.replace('/snippets/rune-bcdf3621eaa7cec8/src/platform/web/bridge.js', '/boot.js')));
});

test('the known console line is Rune\'s refused style and nothing else', () => {
    assert.ok(KNOWN_CONSOLE.test("Applying inline style violates the following Content Security Policy directive 'default-src 'self''. Either the 'unsafe-inline' keyword is required"));
    assert.ok(!KNOWN_CONSOLE.test("Executing inline script violates the following Content Security Policy directive 'script-src 'self''"));
});

test('judgeViolations wants the known one once in each boot and nothing else', () => {
    assert.deepEqual(judgeViolations([[known], [known]]), { unknown: [], wrongCount: [], ok: true });
    // A fix in Rune closes the gap: a boot with none fails, so the entry goes.
    assert.deepEqual(judgeViolations([[known], []]).wrongCount, [[1, 0]]);
    assert.equal(judgeViolations([[known], []]).ok, false);
    // It grew: two in one boot.
    assert.deepEqual(judgeViolations([[known, known]]).wrongCount, [[0, 2]]);
    // Another violation is unknown, whatever else is there.
    const other = 'script-src-elem blocked inline (enforce) at the page:1';
    assert.deepEqual(judgeViolations([[known, other]]).unknown, [other]);
    // No boot at all is no proof.
    assert.equal(judgeViolations([]).ok, false);
});

test('judgePolicy accepts the server\'s policy and refuses a weaker one', () => {
    assert.equal(judgePolicy(REAL).ok, true);
    assert.equal(judgePolicy(undefined).ok, false);
    assert.deepEqual(judgePolicy(REAL.replace("'wasm-unsafe-eval'", "'wasm-unsafe-eval' 'unsafe-inline'")).weak, ["'unsafe-inline'"]);
    assert.deepEqual(judgePolicy(REAL).weak, []);
    const loose = judgePolicy(REAL.replace("script-src 'self'", "script-src 'self' *"));
    assert.equal(loose.ok, false);
    assert.deepEqual(loose.weak, ['*']);
    assert.equal(judgePolicy(`${REAL}; style-src 'unsafe-inline'`).ok, false);
    assert.equal(judgePolicy(REAL.replace("connect-src 'self'; ", '')).ok, false);
});

test('judgeSiteHeaders names the header that is missing or wrong', () => {
    assert.deepEqual(judgeSiteHeaders({ 'x-content-type-options': 'nosniff', 'referrer-policy': 'no-referrer' }), []);
    assert.deepEqual(judgeSiteHeaders({ 'x-content-type-options': 'nosniff' }), ['referrer-policy']);
    assert.deepEqual(judgeSiteHeaders({ 'x-content-type-options': 'sniff', 'referrer-policy': 'origin' }), ['x-content-type-options', 'referrer-policy']);
});

test('judgeCredentials finds a cookie value, a token and an Authorization header', () => {
    const clean = { secrets: ['abc123secret'], texts: ['GET /v1/session', 'hello'], headers: [{ accept: '*/*' }] };
    assert.deepEqual(judgeCredentials(clean), []);
    assert.equal(judgeCredentials({ ...clean, texts: ['x abc123secret y'] }).length, 1);
    const jwt = 'eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiJ4eHh4eHh4eHgifQ.c2ln';
    assert.equal(judgeCredentials({ ...clean, texts: [`token ${jwt}`] }).length, 1);
    assert.equal(judgeCredentials({ ...clean, headers: [{ Authorization: 'Bearer x' }] }).length, 1);
    // An empty secret (a cookie that was never set) is no secret to search for: it would match everything.
    assert.deepEqual(judgeCredentials({ ...clean, secrets: [undefined, ''] }), []);
});

test('unexpectedFailed lets through the refusals the page asks for and no other', () => {
    assert.deepEqual(unexpectedFailed(['401 /v1/session', '401 /v1/grants', '401 /v1/approvals', '401 /v1/files/file_dev/batches', '401 /v1/files/file_dev/checkpoints', '404 /v1/files/file_dev']), []);
    assert.deepEqual(unexpectedFailed(['500 /v1/session', '404 /v1/session', '404 /app_bg.wasm', '403 /mcp', '401 /v1/files/file_dev', '500 /v1/files/file_dev/batches', '401 /v1/files/other/batches']), ['500 /v1/session', '404 /v1/session', '404 /app_bg.wasm', '403 /mcp', '401 /v1/files/file_dev', '500 /v1/files/file_dev/batches', '401 /v1/files/other/batches']);
});

test('pkce gives a verifier and its S256 challenge', () => {
    const { verifier, challenge } = pkce();
    assert.match(verifier, /^[A-Za-z0-9_-]{43}$/);
    assert.equal(challenge, createHash('sha256').update(verifier).digest('base64url'));
    assert.notEqual(pkce().verifier, verifier);
});

test('keyed and textUnder read a tree by the keys of its elements', () => {
    const tree = { elements: [{ key: 'a' }, { key: 'banner-x', role: 'group' }, { parent: 1, role: 'text', text: 'Offline.' }, { key: 'banner-y' }] };
    assert.deepEqual(keyed(tree, 'banner-').map((e) => e.key), ['banner-x', 'banner-y']);
    assert.equal(textUnder(tree, 'banner-x'), 'Offline.');
    assert.equal(textUnder(tree, 'missing'), '');
});
