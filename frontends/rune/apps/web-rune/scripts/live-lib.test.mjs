// The pure parts of live-lib.mjs: where each root keeps its connection words, and how each says that the server refused the page or
// that a load got no answer. The rest of the library (the server, the proxy, the pages) is run by the live scripts themselves.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { connectionWords, EDITOR_REFUSAL, gaveUpWords, ownProblems, refusalWords, ROOTS, withoutSessionFallThrough } from './live-lib.mjs';

const tree = (...elements) => ({ elements });
const editorTree = (words) => tree({ key: 'editor' }, { key: 'connection', role: 'region' }, { key: 'x', parent: 1, role: 'text', text: words });

test('the bar keeps its connection words in the status, the editor inside the connection strip', () => {
    assert.equal(connectionWords(tree({ key: 'status', text: 'Connected' }), 'bar'), 'Connected');
    assert.equal(connectionWords(editorTree('Connecting'), 'editor'), 'Connecting');
    assert.equal(connectionWords(tree({ key: 'editor' }), 'editor'), '');
    assert.equal(connectionWords(tree(), 'bar'), '');
});

test('a refusal is the bar\'s status, or the editor\'s error page detail', () => {
    assert.equal(refusalWords(tree({ key: 'status', text: 'Offline, the server did not accept the token (401)' }), 'bar'), 'Offline, the server did not accept the token (401)');
    assert.equal(refusalWords(tree({ key: 'detail-text', text: 'The server answered 401.' }), 'editor'), 'The server answered 401.');
    assert.equal(refusalWords(editorTree('Connected'), 'editor'), '');
});

test('the editor\'s wrong-token words are the status with or without the developer\'s hint, and nothing else', () => {
    const hint = ' The dev credential is missing or wrong: run `just dev` first, then open the app again.';
    assert.ok(EDITOR_REFUSAL.test('The server answered 401.'));
    assert.ok(EDITOR_REFUSAL.test(`The server answered 401.${hint}`));
    assert.equal(refusalWords(tree({ key: 'detail-text', text: `The server answered 401.${hint}` }), 'editor'), `The server answered 401.${hint}`);
    assert.ok(!EDITOR_REFUSAL.test('The server answered 500.'));
    assert.ok(!EDITOR_REFUSAL.test(`The server answered 401. Something else.${hint}`));
    assert.ok(!EDITOR_REFUSAL.test(`${hint.trim()}`));
});

test('a page has given up on a load that got no answer when the bar says offline or the editor draws the error page', () => {
    assert.equal(gaveUpWords(tree({ key: 'status', text: 'Connecting' }), 'bar'), '');
    assert.equal(gaveUpWords(tree({ key: 'status', text: 'Reconnecting, attempt 1' }), 'bar'), 'Reconnecting, attempt 1');
    assert.equal(gaveUpWords(tree({ key: 'status', text: 'Offline' }), 'bar'), 'Offline');
    assert.equal(gaveUpWords(editorTree('Connecting'), 'editor'), '');
    assert.equal(gaveUpWords(tree({ key: 'error-page' }), 'editor'), 'the error page');
});

test('the two roots name the query that opens them and an edit through their real controls', () => {
    assert.deepEqual(Object.keys(ROOTS).sort(), ['bar', 'editor']);
    assert.equal(ROOTS.bar.query, 'root=bar&');
    assert.equal(ROOTS.editor.query, '');
    for (const root of Object.values(ROOTS)) assert.equal(typeof root.move, 'function');
});

test('ownProblems excuses a refused /v1 request or socket and nothing else', () => {
    const page = (...problems) => ({ problems });
    assert.deepEqual(ownProblems(page('console error: Failed to load resource: the server responded with a status of 500 (Internal Server Error) (http://127.0.0.1:9/v1/files/f)', "console error: WebSocket connection to 'ws://127.0.0.1:9/v1/live/f' failed: x (ws://127.0.0.1:9/v1/live/f)", 'request failed: http://127.0.0.1:9/v1/live/f')), []);
    const others = ['console error: Failed to load resource: the server responded with a status of 404 (Not Found) (http://127.0.0.1:9/Inter-Regular.ttf)', 'request failed: http://127.0.0.1:9/scene.json', 'page error: boom'];
    assert.deepEqual(ownProblems(page(...others)), others);
});

test('withoutSessionFallThrough excuses the 404 of /v1/session twice, and no other line', () => {
    const line = (url, status = '404 (Not Found)') => `console error: Failed to load resource: the server responded with a status of ${status} (${url})`;
    const own = line('http://127.0.0.1:41000/v1/session');
    assert.deepEqual(withoutSessionFallThrough([own]), []);
    assert.deepEqual(withoutSessionFallThrough([own, own]), []);
    // A third stays: the page asks twice (the gate and the app's own check), not more.
    assert.deepEqual(withoutSessionFallThrough([own, own, own]), [own]);
    assert.deepEqual(withoutSessionFallThrough([own, own], 1), [own]);
    // Another status, another path, another host, and a page error are never excused.
    const others = [line('http://127.0.0.1:41000/v1/session', '500 (Internal Server Error)'), line('http://127.0.0.1:41000/v1/sessions'), line('http://127.0.0.1:41000/v1/files/f'), line('http://example.com/v1/session'), 'page error: boom'];
    assert.deepEqual(withoutSessionFallThrough(others), others);
    assert.deepEqual(withoutSessionFallThrough([others[0], own, others[2]]), [others[0], others[2]]);
});
