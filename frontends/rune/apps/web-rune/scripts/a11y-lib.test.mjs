// Unit tests of a11y-lib.mjs (E8.4.5): the pure rules of the accessibility checks, with no browser.
//   node --test frontends/rune/apps/web-rune/scripts/a11y-lib.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { unexpected } from './a11y-editor-states.mjs';
import { counters, cycleOf, elementOf, judgeMutant, keptNodes, liveRegions, mirrorItems, named, outerOf, repeats, ringKind, unnamed } from './a11y-lib.mjs';

test('counters: a failed check and a closed gap both count, a held gap and a passed check do not', () => {
    const out = [];
    const c = counters((l) => out.push(l));
    c.check(true, 'a');
    c.gap(true, 'b');
    assert.equal(c.failed, 0);
    c.check(false, 'c', 'why');
    c.gap(false, 'd', 'closed');
    assert.equal(c.failed, 2);
    assert.deepEqual(out.map((l) => l.slice(0, 4)), ['ok  ', 'gap ', 'FAIL', 'FAIL']);
    assert.match(out[2], /c: why/);
    assert.match(out[3], /the gap is closed/);
});

test('keptNodes and unnamed: ignored nodes go, an interactive node with a blank name is found', () => {
    const raw = [
        { ignored: true, role: { value: 'button' }, name: { value: '' } },
        { role: { value: 'button' }, name: { value: 'Move' }, properties: [{ name: 'disabled', value: { value: true } }] },
        { role: { value: 'button' }, name: { value: ' ' } },
        { role: { value: 'textbox' } },
        { role: { value: 'heading' }, name: { value: '' } },
    ];
    const kept = keptNodes(raw);
    assert.equal(kept.length, 4);
    assert.equal(named(kept, 'button', 'Move').props.disabled, true);
    assert.deepEqual(unnamed(kept).map((n) => n.role), ['button', 'textbox'], 'a heading with no name is not interactive');
});

test('liveRegions: only the nodes Chromium marked live, with their politeness', () => {
    const nodes = keptNodes([
        { role: { value: 'status' }, name: { value: '' }, properties: [{ name: 'live', value: { value: 'polite' } }] },
        { role: { value: 'alert' }, name: { value: 'x' }, properties: [{ name: 'live', value: { value: 'assertive' } }] },
        { role: { value: 'group' }, name: { value: '' }, properties: [{ name: 'live', value: { value: 'off' } }] },
    ]);
    assert.deepEqual(liveRegions(nodes), [
        { role: 'status', live: 'polite', name: '' },
        { role: 'alert', live: 'assertive', name: 'x' },
    ]);
});

test('mirrorItems: role, name and flags from an ARIA snapshot, quoted names and bare roles', () => {
    const text = `- document:
  - button "Move" [disabled]
  - 'tab "Activity batches to review: unknown"'
  - tab "Design" [selected]
  - heading "Layers" [level=2]
  - status
  - paragraph: Untitled`;
    const items = mirrorItems(text);
    assert.deepEqual(items.find((i) => i.role === 'button'), { role: 'button', name: 'Move', flags: ['disabled'] });
    assert.deepEqual(items.find((i) => i.role === 'tab' && i.name === 'Design').flags, ['selected']);
    assert.equal(items.find((i) => i.name.startsWith('Activity')).role, 'tab');
    assert.deepEqual(items.find((i) => i.role === 'heading').flags, ['level=2']);
    assert.deepEqual(items.find((i) => i.role === 'status'), { role: 'status', name: '', flags: [] });
    assert.deepEqual(items.find((i) => i.role === 'paragraph'), { role: 'paragraph', name: '', flags: [] });
});

test('cycleOf and repeats: the walk is a cycle once its first stop comes again; names seen twice inside it are listed', () => {
    assert.equal(cycleOf(['a', 'b', 'c']), null);
    assert.deepEqual(cycleOf(['a', 'b', 'c', 'a', 'b']), ['a', 'b', 'c']);
    assert.deepEqual(cycleOf(['a', 'a']), ['a']);
    assert.deepEqual(repeats(['a', 'b', 'f', 'f', 'c', 'f']), ['f']);
    assert.deepEqual(repeats(['a', 'b']), []);
});

test('ringKind: all four sides is a full ring; the three upper ones and nothing below is the clipped one; anything else is none', () => {
    assert.equal(ringKind({ top: 1, right: 1, bottom: 0.9, left: 0.85 }), 'full');
    assert.equal(ringKind({ top: 1, right: 1, bottom: 0, left: 1 }), 'bottom-clipped');
    assert.equal(ringKind({ top: 1, right: 1, bottom: 0.5, left: 1 }), 'none', 'half a bottom side is neither');
    assert.equal(ringKind({ top: 1, right: 1, bottom: 1, left: 0 }), 'none', 'the left side has none');
    assert.equal(ringKind({ top: 0, right: 0, bottom: 0, left: 0 }), 'none');
    assert.equal(ringKind({}), 'none');
});

test('elementOf: the nth element with a role and a label, the last one when there are fewer; a card of the same name is not a button', () => {
    const els = [
        { role: 'complementary', label: 'Right panel', rect: [0, 0, 9, 9], id: 0 },
        { role: 'radio', label: 'Fixed', rect: [1, 1, 1, 1], id: 1 },
        { role: 'radio', label: 'Hug', rect: [2, 2, 2, 2] },
        { role: 'radio', label: 'Fixed', rect: [3, 3, 3, 3], id: 2 },
        { role: 'button', label: 'Right panel', rect: [4, 4, 4, 4], id: 3 },
        { role: 'button', label: 'Gone' },
    ];
    assert.equal(elementOf(els, 'radio', 'Fixed', 0).id, 1);
    assert.equal(elementOf(els, 'radio', 'Fixed', 1).id, 2);
    assert.equal(elementOf(els, 'radio', 'Fixed', 5).id, 2);
    assert.equal(elementOf(els, 'button', 'Right panel', 0).id, 3);
    assert.equal(elementOf(els, 'button', 'Gone', 0), undefined, 'an element with no rectangle is not one');
});

test('outerOf: the box around a field is the largest text box that holds the labelled element; the element itself when none does', () => {
    const els = [
        { role: 'textbox', rect: [996, 120, 256, 28], key: 'box' },
        { role: 'textbox', rect: [1008, 125, 232, 17], label: 'Search', key: 'input' },
        { role: 'group', rect: [0, 0, 2000, 2000] },
    ];
    assert.equal(outerOf(els, els[1]).key, 'box');
    const alone = { role: 'textbox', rect: [5, 5, 5, 5] };
    assert.equal(outerOf([alone], alone), alone);
});

test('judgeMutant: caught only when the run failed and every named check printed FAIL', () => {
    const out = 'ok   a\nFAIL the Tab stops with nothing selected are: x\nFAIL with a node selected the walk: y\n';
    assert.deepEqual(judgeMutant(out, 1, ['the Tab stops with nothing', 'with a node selected the walk']), { caught: true, missing: [], extra: [], failed: 2 });
    assert.equal(judgeMutant(out, 0, ['the Tab stops']).caught, false);
    assert.deepEqual(judgeMutant(out, 1, ['the accessibility mirror']).missing, ['the accessibility mirror']);
    assert.deepEqual(judgeMutant(out, 1, ['the Tab stops']).extra, ['FAIL with a node selected the walk: y']);
    assert.equal(judgeMutant('ok   a\n', 1, []).caught, true);
});

test('the refusals a state is made of are for a /v1 URL only: a missing font or scene file is a problem', () => {
    const state = [
        'console error: Failed to load resource: the server responded with a status of 404 (Not Found) (http://127.0.0.1:9/v1/files/f)',
        "console error: WebSocket connection to 'ws://127.0.0.1:9/v1/live/f?after=0' failed: x (ws://127.0.0.1:9/v1/live/f?after=0)",
        'HTTP 500: http://127.0.0.1:9/v1/files/f',
        'request failed: http://127.0.0.1:9/v1/live/f',
    ];
    assert.deepEqual(unexpected(state), []);
    const other = [
        'console error: Failed to load resource: the server responded with a status of 404 (Not Found) (http://127.0.0.1:9/Inter-Regular.ttf)',
        'HTTP 404: http://127.0.0.1:9/scene.json',
        "console error: WebSocket connection to 'ws://127.0.0.1:9/other' failed: x (ws://127.0.0.1:9/other)",
        'page error: boom',
    ];
    assert.deepEqual(unexpected(other), other);
});
