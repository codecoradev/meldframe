// Paste and drop of files on the Rune web app against the real server (E8.4.2): a file pasted or dropped on the live page is
// uploaded to the server through the development proxy and fills the selected shape, within the caps the server keeps, and what
// the page says of a file is not what decides.
//  - a dropped PNG and a pasted one are uploaded (POST /v1/assets, one each), the server holds the bytes under the SHA-256 of
//    them, the selected node's fill is that image on the server, the status line stays "Connected", and one Undo takes it back;
//  - the file name and type the page gives mean nothing: a PNG called x.txt of type text/plain is taken, a text file called x.png
//    of type image/png is refused by the server by its bytes ("Only PNG, JPEG, WebP and GIF images are taken; SVG is not.");
//  - the limit, 10 MiB: a file of exactly that is taken, one byte over is refused by the page before any upload and by the server
//    when it is sent to it, and a file that says it is 5 bytes and holds one byte over is refused by the bytes it holds;
//  - one file for one shape: nothing selected, two files, an empty file are refused with words and nothing is sent;
//  - text pasted, and a drag with no file in it, are left alone; a drag with a file is told it may drop (the page does not
//    navigate to a dropped file).
// The events are made in the page (a DataTransfer with File objects, a ClipboardEvent and a DragEvent): the browser has no way to
// drag a file from the machine in a script.
//
//   bash apps/web-rune/build.sh && cargo build -p meldframe-server --features dev-tokens && node apps/web-rune/scripts/intake-e2e.mjs [--dir DIR]
//
// Playwright is found through NODE_PATH. The server is the main workspace's binary (`MELDFRAME_SERVER_BIN`), in memory, on a free
// port, with a token made for the run; the page is served by the development proxy, which holds the token.
import { createRequire } from 'node:module';
import { spawn } from 'node:child_process';
import { request } from 'node:http';
import { createHash, randomBytes } from 'node:crypto';
import { mkdtempSync, rmSync } from 'node:fs';
import { createServer as probeServer } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { crc32, deflateSync } from 'node:zlib';
import { repoRoot, start as startProxy } from './proxy.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const dir = args.includes('--dir') ? args[args.indexOf('--dir') + 1] : join(here, '..', '.web');
const bin = process.env.MELDFRAME_SERVER_BIN ?? join(repoRoot(here), 'target', 'debug', 'meldframe-server');
const CAP = 10 * 1024 * 1024;
const ACTOR = 'agent:dev';

let failed = 0;
const check = (ok, what, detail = '') => {
    console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${ok || !detail ? '' : `: ${detail}`}`);
    if (!ok) failed += 1;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const sha = (buf) => createHash('sha256').update(buf).digest('hex');

/** A PNG of one pixel of the colour `rgb`, with right checksums; padded with a chunk the decoders skip to `size` bytes when asked. */
function png(rgb, size = 0) {
    const chunk = (type, data) => {
        const body = Buffer.concat([Buffer.from(type), data]);
        const out = Buffer.alloc(12 + data.length);
        out.writeUInt32BE(data.length, 0);
        body.copy(out, 4);
        out.writeUInt32BE(crc32(body), 8 + data.length);
        return out;
    };
    const header = Buffer.alloc(13);
    header.writeUInt32BE(1, 0);
    header.writeUInt32BE(1, 4);
    header.set([8, 2, 0, 0, 0], 8);
    const parts = [Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk('IHDR', header), chunk('IDAT', deflateSync(Buffer.from([0, ...rgb]))), chunk('IEND', Buffer.alloc(0))];
    const plain = Buffer.concat(parts);
    if (size <= plain.length) return plain;
    // A private chunk before the end holds the padding: still a PNG, exactly `size` bytes.
    return Buffer.concat([...parts.slice(0, 3), chunk('pdNG', Buffer.alloc(size - plain.length - 12)), parts[3]]);
}

const freePort = () =>
    new Promise((resolve, reject) => {
        const probe = probeServer();
        probe.once('error', reject);
        probe.listen(0, '127.0.0.1', () => {
            const { port } = probe.address();
            probe.close(() => resolve(port));
        });
    });
const token = randomBytes(24).toString('hex');
const serverPort = await freePort();
const assets = mkdtempSync(join(tmpdir(), 'webrune-intake-'));
const server = spawn(bin, [], {
    env: { ...process.env, MELDFRAME_LISTEN: `127.0.0.1:${serverPort}`, MELDFRAME_DEV_TOKENS: `${token}:ws_dev:${ACTOR}`, MELDFRAME_ASSETS_DIR: assets },
    cwd: tmpdir(),
    stdio: ['ignore', 'pipe', 'inherit'],
});
await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`${bin} did not print its address`)), 30_000);
    server.once('error', reject);
    server.stdout.on('data', (chunk) => String(chunk).includes(`listening on 127.0.0.1:${serverPort}`) && (clearTimeout(timer), resolve()));
});
const serverUrl = `http://127.0.0.1:${serverPort}`;
const proxy = await startProxy({ dir, port: 0, server: serverUrl, token });
const asServer = (path, init = {}) => fetch(`${serverUrl}${path}`, { ...init, headers: { authorization: `Bearer ${token}`, ...init.headers } });
const json = (path) => asServer(path).then((r) => r.json());
const file = `intake_${Date.now()}`;
const apply = (key, command) => asServer(`/v1/files/${file}/tools/apply_commands`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ ops: [{ key, command }] }) });
await apply('seed', { type: 'addNode', node: { id: 'box1', type: 'rect', x: 10, y: 10, w: 100, h: 60, fill: '#3366cc' } });
const listed = async () => (await json('/v1/assets?limit=200')).assets?.length ?? -1;
const fillOf = async () => (await json(`/v1/files/${file}`)).nodes.find((n) => n.id === 'box1')?.image?.assetId;

const browser = await chromium.launch();
try {
    // The clipboard is the browser's own here: a real Control+V pastes what `navigator.clipboard` was given.
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, permissions: ['clipboard-read', 'clipboard-write'] });
    const page = await context.newPage();
    const problems = [];
    // The uploads, counted where they arrive (the proxy), at once: the page's own record of a request with a 10 MiB body comes late.
    const uploads = [];
    proxy.prependListener('request', (req) => req.method === 'POST' && req.url.split('?')[0] === '/v1/assets' && uploads.push(req.url));
    // The browser logs every 4xx answer as an error of the resource; the refusals of the server are the point of some checks.
    page.on('console', (m) => m.type() === 'error' && !/Failed to load resource/.test(m.text()) && problems.push(`console error: ${m.text()}`));
    page.on('pageerror', (e) => problems.push(`page error: ${e.message}`));
    // Everything the page read from the proxy and the server, to ask at the end that no token is among it.
    const read = [];
    page.on('request', (r) => read.push(JSON.stringify(r.headers())));
    page.on('response', async (r) => {
        try {
            read.push(JSON.stringify(await r.allHeaders()));
            if (/text|json|javascript/.test(r.headers()['content-type'] ?? '')) read.push(await r.text());
        } catch {
            // a body that is gone with its page is not one the page could read
        }
    });
    await page.goto(`http://127.0.0.1:${proxy.address().port}/?root=bar&live=1&file=${file}&actor=${ACTOR}`);
    await page.waitForFunction(() => globalThis.__meldframeTree !== undefined, null, { timeout: 60_000 });
    const tree = async () => JSON.parse(await page.evaluate(() => globalThis.__meldframeTree));
    const element = async (key) => (await tree()).elements.find((e) => e.key === key);
    const status = async () => (await element('status'))?.text;
    const until = async (fn, ms = 10_000) => {
        for (const end = Date.now() + ms; Date.now() < end; await sleep(100)) {
            const value = await fn();
            if (value) return value;
        }
        return undefined;
    };
    await until(async () => (await status()) === 'Connected');
    const select = async () => {
        const canvas = await element('canvas');
        return until(async () => {
            await page.mouse.click(canvas.rect[0] + 60, canvas.rect[1] + 40);
            await sleep(250);
            return element('selection');
        });
    };
    const clear = async () => {
        const canvas = await element('canvas');
        await page.mouse.click(canvas.rect[0] + 700, canvas.rect[1] + 500);
        await sleep(300);
    };
    /** Make a file in the page ({ bytes: base64 | length+fill, name, type, claim }) and dispatch the event with `files` of them. */
    const send = (how, files) =>
        page.evaluate(
            ({ how, files }) => {
                const transfer = new DataTransfer();
                for (const f of files) {
                    const data = f.length !== undefined ? new Uint8Array(f.length).fill(f.fill) : Uint8Array.from(atob(f.b64 ?? ''), (c) => c.charCodeAt(0));
                    const made = new File([data], f.name, { type: f.type });
                    if (f.claim !== undefined) Object.defineProperty(made, 'size', { value: f.claim });
                    transfer.items.add(made);
                }
                if (how === 'text') transfer.setData('text/plain', 'hello');
                const options = { bubbles: true, cancelable: true };
                if (how === 'paste' || how === 'text') {
                    const event = new ClipboardEvent('paste', { ...options, clipboardData: transfer });
                    document.body.dispatchEvent(event);
                    return { prevented: event.defaultPrevented };
                }
                const over = new DragEvent('dragover', { ...options, dataTransfer: transfer });
                document.body.dispatchEvent(over);
                const drop = new DragEvent('drop', { ...options, dataTransfer: transfer });
                document.body.dispatchEvent(drop);
                return { overPrevented: over.defaultPrevented, dropPrevented: drop.defaultPrevented };
            },
            { how, files },
        );
    const b64 = (buf) => buf.toString('base64');
    const words = async (expected) => (await until(async () => ((await status()) === expected ? expected : null), 8_000)) ?? (await status());

    // 1. A dropped PNG, and a pasted one, fill the selected shape; the page's name and type for them mean nothing.
    const first = png([200, 30, 30]);
    check((await select()) !== undefined, 'the seeded box is selected');
    const sent = await send('drop', [{ b64: b64(first), name: 'x.txt', type: 'text/plain' }]);
    check(sent.overPrevented === true && sent.dropPrevented === true, 'a drag with a file is told it may drop, and the drop is taken (the page does not navigate)');
    check(await until(async () => (await fillOf()) === sha(first)), 'a dropped PNG named x.txt of type text/plain is uploaded and fills the node on the server, under the SHA-256 of its bytes');
    const stored = await asServer(`/v1/assets/${sha(first)}`);
    check(stored.status === 200 && Buffer.from(await stored.arrayBuffer()).equals(first), 'the server holds the bytes as they were sent');
    check(uploads.length === 1 && (await status()) === 'Connected', 'one upload was made, and the status line stays Connected', `${uploads.length}, ${await status()}`);
    const second = png([30, 200, 30]);
    await send('paste', [{ b64: b64(second), name: 'image.png', type: 'image/png' }]);
    check(await until(async () => (await fillOf()) === sha(second)), 'a pasted PNG fills it too');
    const undo = await element('undo');
    await page.mouse.click(undo.rect[0] + undo.rect[2] / 2, undo.rect[1] + undo.rect[3] / 2);
    check(await until(async () => (await fillOf()) === sha(first)), 'one Undo takes the last fill back');

    // 2. What the page says of a file is not what decides: a text file called x.png of type image/png is refused by its bytes.
    const before = { assets: await listed(), uploads: uploads.length };
    await send('drop', [{ b64: b64(Buffer.from('just some text, not an image')), name: 'x.png', type: 'image/png' }]);
    const refusedType = 'Only PNG, JPEG, WebP and GIF images are taken; SVG is not.';
    check((await words(`Connected: ${refusedType}`)) === `Connected: ${refusedType}`, 'a text file called x.png of type image/png is refused by the server by its bytes, in words', await status());
    check(uploads.length === before.uploads + 1 && (await listed()) === before.assets && (await fillOf()) === sha(first), 'it was sent once, stored nowhere, and the fill is as it was');
    await send('drop', [{ b64: b64(Buffer.from('<svg xmlns="http://www.w3.org/2000/svg"/>')), name: 'v.svg', type: 'image/svg+xml' }]);
    await sleep(800);
    check((await status()) === `Connected: ${refusedType}`, 'an SVG is refused the same way');
    await send('drop', [{ b64: b64(png([1, 2, 3])), name: 'ok.png', type: 'image/png' }]);
    check((await words('Connected')) === 'Connected', 'the next file taken clears the words');

    // 3. The limit: exactly 10 MiB is taken; one byte over is refused by the page, and by the server when it is sent to it.
    const atCap = png([9, 9, 9], CAP);
    await send('drop', [{ b64: b64(atCap), name: 'cap.png', type: 'image/png' }]);
    check(await until(async () => (await fillOf()) === sha(atCap), 20_000), 'a file of exactly 10 MiB is taken and stored');
    const uploadsBeforeBig = uploads.length;
    const tooLarge = 'The image is too large: the most is 10 MiB.';
    await send('drop', [{ length: CAP + 1, fill: 1, name: 'big.png', type: 'image/png' }]);
    check((await words(`Connected: ${tooLarge}`)) === `Connected: ${tooLarge}`, 'a file one byte over the limit is refused in words', await status());
    check(uploads.length === uploadsBeforeBig, 'and nothing was sent to the server for it');
    // Sent in chunks with no length given, so that the server reads the body to the limit and one byte more, as it does for a client
    // that does not say (a declared length over the limit is refused before the body is read, and the connection can close under
    // the sender).
    const direct = await new Promise((resolve, reject) => {
        const req = request({ host: '127.0.0.1', port: serverPort, path: '/v1/assets', method: 'POST', headers: { authorization: `Bearer ${token}`, 'content-type': 'application/octet-stream' } });
        req.on('response', (res) => {
            const chunks = [];
            res.on('data', (c) => chunks.push(c));
            res.on('end', () => resolve({ status: res.statusCode, text: Buffer.concat(chunks).toString() }));
        });
        req.on('error', (e) => setTimeout(() => reject(e), 500).unref());
        req.write(first.subarray(0, 8));
        req.write(Buffer.alloc(CAP + 1 - 8));
        req.end();
    });
    const directBody = (() => {
        try {
            return JSON.parse(direct.text);
        } catch {
            return {};
        }
    })();
    check(directBody.error?.code === 'asset_too_large', 'the server itself refuses one byte over: the page and the server agree on the limit', `${direct.status} ${JSON.stringify(directBody)}`);
    await send('drop', [{ b64: b64(png([4, 4, 4])), name: 'ok.png', type: 'image/png' }]);
    await words('Connected');
    const beforeLie = uploads.length;
    await send('drop', [{ length: CAP + 1, fill: 1, name: 'lie.png', type: 'image/png', claim: 5 }]);
    check((await words(`Connected: ${tooLarge}`)) === `Connected: ${tooLarge}` && uploads.length === beforeLie, 'a file that says it is 5 bytes and holds one byte over the limit is refused by the bytes it holds, and not sent');

    // 4. One file for one shape, and not empty: refused with words, nothing sent.
    const refused = async (what, how, files, expected) => {
        await send('drop', [{ b64: b64(png([5, 5, 5])), name: 'ok.png', type: 'image/png' }]);
        await words('Connected');
        const sentBefore = uploads.length;
        await send(how, files);
        const got = await words(`Connected: ${expected}`);
        check(got === `Connected: ${expected}` && uploads.length === sentBefore, what, got);
    };
    const one = { b64: b64(png([6, 6, 6])), name: 'a.png', type: 'image/png' };
    await refused('two files are refused with words and nothing is sent', 'drop', [one, { ...one, name: 'b.png' }], 'Drop one image at a time.');
    await refused('an empty file is refused with words and nothing is sent', 'drop', [{ b64: '', name: 'e.png', type: 'image/png' }], 'The file is empty.');
    await clear();
    await send('drop', [one]);
    const none = 'Select one shape or frame first: the image fills it.';
    check((await words(`Connected: ${none}`)) === `Connected: ${none}`, 'with nothing selected a file is refused in words', await status());
    const afterNone = uploads.length;
    await select();

    // 5. What is not a file is left alone.
    const quiet = await status();
    const text = await send('text', []);
    const over = await page.evaluate(() => {
        const transfer = new DataTransfer();
        transfer.setData('text/plain', 'x');
        const event = new DragEvent('dragover', { bubbles: true, cancelable: true, dataTransfer: transfer });
        document.body.dispatchEvent(event);
        return event.defaultPrevented;
    });
    await sleep(500);
    check(text.prevented === false && over === false && (await status()) === quiet && uploads.length === afterNone, 'pasted text and a drag with no file are left alone');

    // 6. A field that takes text is the field's: a paste into it, an image included, is not a file for the selected shape, and a drag
    // over it is the browser's. The paste here is a real one (Control+V with the clipboard filled through the browser's own API).
    await page.evaluate(() => {
        for (const [tag, id, top] of [['textarea', 'field', 0], ['div', 'editable', 60]]) {
            const el = Object.assign(document.createElement(tag), { id });
            el.style.cssText = `position:fixed;z-index:99999;left:300px;top:${top}px;width:200px;height:50px;background:#fff`;
            if (tag === 'div') el.contentEditable = 'true';
            document.body.append(el);
        }
    });
    const value = (id) => page.evaluate((k) => document.getElementById(k).value ?? document.getElementById(k).textContent, id);
    const setClipboard = (png64) =>
        page.evaluate(async (b64) => {
            if (!b64) return navigator.clipboard.writeText('hello');
            const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
            await navigator.clipboard.write([new ClipboardItem({ 'image/png': new Blob([bytes], { type: 'image/png' }) })]);
            return undefined;
        }, png64);
    const paste = () => page.keyboard.press('ControlOrMeta+V');
    const fillBefore = await fillOf();
    const sentBefore = uploads.length;
    const statusBefore = await status();
    await setClipboard('');
    await page.click('#field');
    await paste();
    check((await value('field')) === 'hello', 'a real paste of text into a text field reaches the field', await value('field'));
    const thirdPng = png([77, 88, 99]);
    await setClipboard(b64(thirdPng));
    await page.click('#field');
    await paste();
    await page.click('#editable');
    await paste();
    await sleep(1200);
    check(uploads.length === sentBefore && (await fillOf()) === fillBefore && (await status()) === statusBefore, 'an image pasted into a text field or an editable element uploads nothing and fills nothing, and says nothing');
    const overField = await page.evaluate(() => {
        const transfer = new DataTransfer();
        transfer.items.add(new File([new Uint8Array([1])], 'a.png', { type: 'image/png' }));
        const out = {};
        for (const id of ['field', 'editable']) {
            const over = new DragEvent('dragover', { bubbles: true, cancelable: true, dataTransfer: transfer });
            document.getElementById(id).dispatchEvent(over);
            document.getElementById(id).dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }));
            out[id] = over.defaultPrevented;
        }
        return out;
    });
    await sleep(500);
    check(overField.field === false && overField.editable === false && uploads.length === sentBefore, 'a drag with a file over a field is left to the browser, and a drop on it uploads nothing', JSON.stringify(overField));
    // The same image pasted with the shape selected and nothing else focused is a file for the shape: the real paste fills it.
    await select();
    await page.evaluate(() => document.activeElement?.blur());
    await paste();
    // The browser hands a pasted image over as a PNG of its own making, not as the bytes that were put on the clipboard: the id is
    // whatever the server made of what arrived, so the check is that the fill changed and the asset is a PNG of one pixel.
    const pasted = await until(async () => ((await fillOf()) !== fillBefore ? fillOf() : undefined), 15_000);
    const pastedAsset = pasted ? await asServer(`/v1/assets/${pasted}`) : undefined;
    const pastedBytes = pastedAsset ? Buffer.from(await pastedAsset.arrayBuffer()) : Buffer.alloc(0);
    check(pasted !== undefined && /^[0-9a-f]{64}$/.test(pasted) && pastedBytes.subarray(1, 4).toString() === 'PNG' && pastedBytes.readUInt32BE(16) === 1, 'the same image pasted with the shape selected, by a real paste, fills the shape with a PNG of 1 by 1', `${pasted}`);
    // An event that another listener has dealt with (it called preventDefault) is not ours either.
    const fourthPng = png([11, 22, 33]);
    const handled = await page.evaluate((b64) => {
        const stop = (e) => e.preventDefault();
        document.addEventListener('paste', stop, true);
        const transfer = new DataTransfer();
        transfer.items.add(new File([Uint8Array.from(atob(b64), (c) => c.charCodeAt(0))], 'h.png', { type: 'image/png' }));
        document.body.dispatchEvent(new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData: transfer }));
        document.removeEventListener('paste', stop, true);
        return true;
    }, b64(fourthPng));
    await sleep(1000);
    check(handled && (await fillOf()) === pasted, 'a paste that another listener already handled is not taken');

    // 7. No token in anything the page read, from the proxy or the server.
    check(!read.join('\n').includes(token), `no token in a header or a text body the page read (${read.length} items searched)`);

    check(problems.length === 0, 'no page error or console error', problems.join(' | '));
} catch (error) {
    check(false, 'the run finished', String(error?.stack ?? error));
} finally {
    await browser.close();
    proxy.close();
    server.kill('SIGTERM');
    rmSync(assets, { recursive: true, force: true });
}
console.log(failed === 0 ? 'intake-e2e: ok' : `intake-e2e: ${failed} check(s) failed`);
process.exit(failed === 0 ? 0 : 1);
