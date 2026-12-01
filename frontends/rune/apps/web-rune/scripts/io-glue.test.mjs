// Unit tests of the JavaScript glue of the browser's own I/O (E8.4.2) in Node, with fakes for the browser's objects: what the
// Blob download does with its link and its URL, and that the clipboard calls are made at once and hand the promise back.
// Run: `node --test scripts/io-glue.test.mjs`. The same glue runs in Chromium in `io-e2e.mjs`.
import assert from 'node:assert/strict';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { afterEach, beforeEach, describe, test } from 'node:test';

const here = dirname(fileURLToPath(import.meta.url));
const { save, copyText, copyImage, read, open } = await import(join(here, '..', '..', '..', 'crates', 'os', 'meldframe-browser-io', 'js', 'io.js'));

const saved = {};
let page;
beforeEach(() => {
    page = { links: [], appended: [], revoked: [], timers: [], written: [], items: [] };
    for (const k of ['document', 'URL', 'ClipboardItem', 'setTimeout', 'navigator']) saved[k] = Object.getOwnPropertyDescriptor(globalThis, k);
    Object.defineProperty(globalThis, 'document', {
        configurable: true,
        value: {
            createElement: (tag) => {
                const link = { tag, click: () => page.links.push({ ...link, clicked: true, inDocument: page.appended.includes(link) }), remove: () => (page.appended = page.appended.filter((l) => l !== link)) };
                return link;
            },
            body: { append: (link) => page.appended.push(link) },
        },
    });
    const real = saved.URL.value;
    Object.defineProperty(globalThis, 'URL', {
        configurable: true,
        value: Object.assign(function URL(...a) { return new real(...a); }, { createObjectURL: (blob) => ((page.blob = blob), 'blob:fake/1'), revokeObjectURL: (u) => page.revoked.push(u) }),
    });
    Object.defineProperty(globalThis, 'setTimeout', { configurable: true, value: (fn, ms) => page.timers.push({ fn, ms }) });
    Object.defineProperty(globalThis, 'ClipboardItem', { configurable: true, value: class { constructor(data) { this.data = data; page.items.push(this); } } });
    Object.defineProperty(globalThis, 'navigator', {
        configurable: true,
        value: { clipboard: { writeText: (t) => (page.written.push(['text', t]), Promise.resolve('text-done')), write: (items) => (page.written.push(['items', items]), Promise.resolve('write-done')) } },
    });
});
afterEach(() => {
    for (const [k, d] of Object.entries(saved)) d ? Object.defineProperty(globalThis, k, d) : delete globalThis[k];
});

describe('save', () => {
    test('makes a Blob of the bytes and the type, clicks a link with the name while it is in the page, and takes it out', async () => {
        save(new Uint8Array([1, 2, 3]), 'a.png', 'image/png');
        assert.equal(page.links.length, 1);
        const [link] = page.links;
        assert.equal(link.download, 'a.png');
        assert.equal(link.href, 'blob:fake/1');
        assert.equal(link.inDocument, true, 'a link that is not in the page is not clicked by every browser');
        assert.equal(page.appended.length, 0, 'the link does not stay in the page');
        assert.equal(page.blob.type, 'image/png');
        assert.deepEqual(new Uint8Array(await page.blob.arrayBuffer()), new Uint8Array([1, 2, 3]));
    });

    test('keeps the URL for a minute (some browsers read it after the click returns) and then frees it', () => {
        save(new Uint8Array([1]), 'a.png', 'image/png');
        assert.deepEqual(page.revoked, []);
        assert.equal(page.timers.length, 1);
        assert.equal(page.timers[0].ms, 60_000);
        page.timers[0].fn();
        assert.deepEqual(page.revoked, ['blob:fake/1']);
    });

    test('copies the bytes, not a view of the memory they came from', async () => {
        const memory = new Uint8Array([9, 9, 9]);
        save(memory, 'a.bin', 'application/octet-stream');
        memory.fill(0);
        assert.deepEqual(new Uint8Array(await page.blob.arrayBuffer()), new Uint8Array([9, 9, 9]));
    });
});

describe('the clipboard', () => {
    test('text is written in the call and the browser\'s promise is handed back', async () => {
        const done = copyText('hello');
        assert.deepEqual(page.written, [['text', 'hello']], 'written before the call returns');
        assert.equal(await done, 'text-done');
    });

    test('an image is one item of the given type with a Blob of the bytes, written in the call', async () => {
        const done = copyImage(new Uint8Array([7, 8]), 'image/png');
        assert.equal(page.written.length, 1);
        assert.equal(page.items.length, 1);
        const blob = page.items[0].data['image/png'];
        assert.equal(blob.type, 'image/png');
        assert.deepEqual(new Uint8Array(await blob.arrayBuffer()), new Uint8Array([7, 8]));
        assert.equal(await done, 'write-done');
    });

    test('a refusal of the browser is the promise\'s, not swallowed', async () => {
        globalThis.navigator.clipboard.writeText = () => Promise.reject(new Error('not allowed'));
        await assert.rejects(copyText('x'), /not allowed/);
    });
});

describe('read', () => {
    test('asks for at most one byte past the limit, whatever size the file says it has', async () => {
        const asked = [];
        const file = { size: 3, slice: (from, to) => (asked.push([from, to]), new Blob([new Uint8Array(100)]).slice(from, to)) };
        const buffer = await read(file, 10);
        assert.deepEqual(asked, [[0, 11]]);
        assert.equal(buffer.byteLength, 11, 'a file over the limit comes back one byte over it, which is how it is seen to be');
    });

    test('hands back all of a file that is under the limit, and the browser\'s refusal is the promise\'s', async () => {
        assert.equal((await read(new Blob([new Uint8Array(4)]), 10)).byteLength, 4);
        const broken = { slice: () => ({ arrayBuffer: () => Promise.reject(new Error('unreadable')) }) };
        await assert.rejects(read(broken, 10), /unreadable/);
    });
});

describe('open', () => {
    test('opens the address in another tab with no way back and no word of where it came from', () => {
        const calls = [];
        Object.defineProperty(globalThis, 'window', { configurable: true, value: { open: (...a) => calls.push(a) } });
        try {
            open('https://docs.example.org/a');
        } finally {
            delete globalThis.window;
        }
        assert.deepEqual(calls, [['https://docs.example.org/a', '_blank', 'noopener,noreferrer']]);
    });
});
