// The browser I/O of the Rune web app in Chromium (E8.4.2): a Blob download, the clipboard from a person's click, an external link
// in another tab, and what is refused. The page is the build of `build.sh` on the scene file, the calls are the wasm exports `io_save`, `io_copy_text` and
// `io_copy_png` and `io_open` (the bridge, `meldframe-browser-io`; a link goes through the app layer's link rule first, and `source` says
// where its text came from), made from the click handler of a button that Playwright presses with the real mouse, so there is a person's
// input behind them.
//
//   bash apps/web-rune/build.sh && node apps/web-rune/scripts/io-e2e.mjs [--dir DIR]
//
// Playwright is found through NODE_PATH. No server is needed.
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { crc32, deflateSync } from 'node:zlib';
import { serve } from './serve.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const dir = args.includes('--dir') ? args[args.indexOf('--dir') + 1] : join(here, '..', '.web');

let failed = 0;
const check = (ok, what, detail = '') => {
    console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${ok || !detail ? '' : `: ${detail}`}`);
    if (!ok) failed += 1;
};

/** A 1 by 1 PNG made here, so that its checksums are right (the browser decodes what it is given and refuses a broken image). */
function png() {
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
    return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk('IHDR', header), chunk('IDAT', deflateSync(Buffer.from([0, 51, 102, 204]))), chunk('IEND', Buffer.alloc(0))]);
}
const PNG = png();

const web = await serve(dir, 0);
const origin = `http://127.0.0.1:${web.address().port}`;
const browser = await chromium.launch();

/** A page of the build with the bridge's exports in hand and a button for each call: a click runs `calls[id]` and the result is left in `__out`. */
async function open(context) {
    const page = await context.newPage();
    await page.bringToFront();
    page.problems = [];
    page.on('console', (m) => m.type() === 'error' && page.problems.push(`console error: ${m.text()}`));
    page.on('pageerror', (e) => page.problems.push(`page error: ${e.message}`));
    await page.goto(origin);
    await page.waitForFunction(() => globalThis.__meldframeTree !== undefined, null, { timeout: 60_000 });
    await page.evaluate(async () => {
        const io = await import('./app.js');
        globalThis.__out = {};
        // Each button runs one call in its click handler: the call is made at once, and what it did is left to read.
        let row = 0;
        const run = (id, fn) => {
            const b = Object.assign(document.createElement('button'), { id, textContent: id });
            b.style.cssText = 'position:fixed;z-index:99999;left:0;top:' + 40 * row++ + 'px;width:200px;height:40px';
            b.onclick = () => {
                const set = (v) => (globalThis.__out[id] = v);
                try {
                    const r = fn(io, globalThis.__args);
                    if (r && typeof r.then === 'function') r.then(() => set('done'), (e) => set(`rejected:${e.name}`));
                    else set('done');
                } catch (e) {
                    set(`threw:${e.message}`);
                }
            };
            document.body.append(b);
        };
        run('save', (io, a) => io.io_save(a.name, a.mime, a.length ? new Uint8Array(a.length).fill(a.fill) : new Uint8Array(a.bytes)));
        run('copyText', (io, a) => io.io_copy_text(a.text));
        run('open', (io, a) => io.io_open(a.url, a.source));
        run('copyPng', (io, a) => io.io_copy_png(new Uint8Array(a.bytes)));
        globalThis.__direct = async (fn, a) => {
            const io = await import('./app.js');
            try {
                const r = { save: () => io.io_save(a.name, a.mime, new Uint8Array(a.bytes)), copyText: () => io.io_copy_text(a.text) }[fn]();
                if (r) await r;
                return 'done';
            } catch (e) {
                return `${e.name}:${e.message}`;
            }
        };
    });
    return page;
}
/** Press the button `id` with the real mouse after setting its arguments; what the call came to. */
async function press(page, id, args) {
    await page.evaluate((a) => ((globalThis.__args = a), (globalThis.__out = {})), args);
    await page.click(`#${id}`);
    await page.waitForFunction((k) => k in globalThis.__out, id, { timeout: 5_000 });
    return page.evaluate((k) => globalThis.__out[k], id);
}
const bytes = (buf) => [...buf];

try {
    const granted = await browser.newContext({ acceptDownloads: true, permissions: ['clipboard-read', 'clipboard-write'] });
    const page = await open(granted);

    // The download: the bytes as they are, under the name given.
    const wanted = Buffer.from('a,b\n1,2\n');
    const [download] = await Promise.all([page.waitForEvent('download', { timeout: 5_000 }), press(page, 'save', { name: 'Frame 1@2x.csv', mime: 'text/csv', bytes: bytes(wanted) })]);
    check(download.suggestedFilename() === 'Frame 1@2x.csv', 'a click saves a file under the name given', download.suggestedFilename());
    const path = await download.path();
    check(path !== null && readFileSync(path).equals(wanted), 'the file holds the bytes given');
    const big = Buffer.alloc(3_000_000, 7);
    const [bigDownload] = await Promise.all([page.waitForEvent('download', { timeout: 10_000 }), press(page, 'save', { name: 'big.bin', mime: 'application/octet-stream', length: big.length, fill: 7 })]);
    check(readFileSync(await bigDownload.path()).equals(big), 'a file of 3 MB comes out whole');

    // What is refused: nothing is saved, the call fails with fixed words, and the hostile name is not in them.
    const hostile = ['../../etc/passwd', 'a\\b.png', 'c:evil.exe', 'a\u202egnp.exe', 'a\u200bb.png', '.htaccess', '..', 'name.', '', 'a'.repeat(300)];
    let leaked = 0;
    let refusedAll = true;
    let saved = 0;
    page.on('download', () => (saved += 1));
    for (const name of hostile) {
        const out = await press(page, 'save', { name, mime: 'image/png', bytes: [1] });
        refusedAll &&= out === 'threw:the name or the type was refused';
        if (name.length > 3 && out.includes(name)) leaked += 1;
    }
    await page.waitForTimeout(500);
    check(refusedAll, `${hostile.length} hostile names are refused with fixed words`);
    check(leaked === 0 && saved === 0, 'none of them is in the words, and none was saved', `${saved} saved`);
    const badType = await press(page, 'save', { name: 'a.png', mime: 'image/png; x=1', bytes: [1] });
    check(badType === 'threw:the name or the type was refused' && saved === 0, 'a media type that is not the plain form is refused');

    // The clipboard, from a click: text and an image are there to read.
    check((await press(page, 'copyText', { text: 'Meldframe ✓' })) === 'done', 'a click copies text');
    check((await page.evaluate(() => navigator.clipboard.readText())) === 'Meldframe ✓', 'the text is on the clipboard');
    const pngOut = await press(page, 'copyPng', { bytes: bytes(PNG) });
    check(pngOut === 'done', 'a click copies a PNG', pngOut);
    const image = await page.evaluate(async () => {
        const [item] = await navigator.clipboard.read();
        const type = item.types.find((t) => t === 'image/png');
        if (!type) return { types: item.types };
        const bitmap = await createImageBitmap(await item.getType(type));
        return { types: item.types, width: bitmap.width, height: bitmap.height };
    });
    check(image.types?.includes('image/png') && image.width === 1 && image.height === 1, 'the image is on the clipboard as a PNG of 1 by 1', JSON.stringify(image));

    // Without the permission the browser refuses, and the refusal reaches the caller as the promise's rejection: a copy is never lost
    // without a word. In this headless Chromium a click is not enough to write without the permission either (no prompt can be
    // answered), so what is checked is the report, with and without an input behind the call; whether a person's input alone is
    // enough is the browser's rule and was not run in a headed browser, WebKit or Firefox.
    const plain = await browser.newContext({ acceptDownloads: true });
    const bare = await open(plain);
    const direct = await bare.evaluate(() => globalThis.__direct('copyText', { text: 'no input' }));
    check(/^NotAllowedError/.test(direct), 'a copy made with no input and no permission is refused and the caller is told', direct);
    const clicked = await press(bare, 'copyText', { text: 'from a click' });
    console.log(`     (from a click, with no permission given: ${clicked})`);

    // An external link: another tab, with no way back to this page and no word of where the person came from; an address that is
    // not a plain https link is refused with fixed words and no tab is opened, whatever it would have done.
    const seenRequests = [];
    await granted.route('https://docs.example.org/**', (route) => {
        seenRequests.push(route.request().headers());
        return route.fulfill({ status: 200, contentType: 'text/html', body: '<title>docs</title>' });
    });
    const tabs = [];
    granted.on('page', (p) => tabs.push(p));
    const [tab] = await Promise.all([granted.waitForEvent('page', { timeout: 5_000 }), press(page, 'open', { url: 'https://docs.example.org/start?x=1#y', source: 'person' })]);
    await tab.waitForLoadState('domcontentloaded').catch(() => {});
    check(tab.url() === 'https://docs.example.org/start?x=1#y', 'a click opens a plain https link in another tab', tab.url());
    // Playwright still names the page that opened a tab (`tab.opener()`), whatever the flags; what the tab itself can reach is `window.opener`.
    const reach = await tab.evaluate(() => ({ opener: window.opener, name: window.name }));
    check(reach.opener === null, 'the new tab has no way back to the page: its window.opener is null (noopener)', JSON.stringify(reach));
    check(seenRequests.length >= 1 && seenRequests.every((h) => h.referer === undefined), 'and its request names no referrer (noreferrer)', JSON.stringify(seenRequests.map((h) => h.referer)));
    check(page.url() === `${origin}/`, 'the page itself did not move');
    const hostileLinks = [
        'javascript:window.__pwned=1', 'JaVaScRiPt:window.__pwned=1', 'data:text/html,<script>window.__pwned=1</script>', 'blob:https://docs.example.org/x',
        'file:///etc/passwd', '//evil.example/x', 'https:evil.example', 'http://docs.example.org/', 'https://good.example@evil.example/',
        'https://docs.example.org\\@evil.example/', 'https://docs.example.org:8443/', 'https://127.0.0.1/', 'https://localhost/', 'https://intranet/', 'https://x.localhost/', 'https://printer.local/', 'https://a.internal/', 'https://a.test/',
        'https://exa\u202emple.example/', 'https://exa\u200bmple.example/', 'https://b\u00fccher.example/', 'https://xn--bcher-kva.example/',
        `https://docs.example.org/${'a'.repeat(3000)}`, '', ' https://docs.example.org/',
    ];
    let linksRefused = true;
    let linkLeaked = 0;
    for (const url of hostileLinks) {
        const out = await press(page, 'open', { url, source: 'person' });
        linksRefused &&= out === 'threw:the address is not a link that may be opened';
        if (url.length > 3 && out.includes(url.slice(0, 20))) linkLeaked += 1;
    }
    await page.waitForTimeout(500);
    check(linksRefused, `${hostileLinks.length} hostile addresses (javascript:, data:, //host, a name in front of the host, a port, an address, a name set aside for local use, a hidden or non-ASCII character, 3,000 characters) are refused with fixed words`);
    check(linkLeaked === 0 && tabs.length === 1 && (await page.evaluate(() => globalThis.__pwned)) === undefined, 'none of them is in the words, none opened a tab, and no code of theirs ran', `${tabs.length} tabs`);

    const problems = [...page.problems, ...bare.problems].filter((p) => !/clipboard|Permissions policy|NotAllowed/i.test(p));
    check(problems.length === 0, 'no page error or console error', problems.join(' | '));
} catch (error) {
    check(false, 'the run finished', String(error?.stack ?? error));
} finally {
    await browser.close();
    web.close();
}
console.log(failed === 0 ? 'io-e2e: ok' : `io-e2e: ${failed} check(s) failed`);
process.exit(failed === 0 ? 0 : 1);
