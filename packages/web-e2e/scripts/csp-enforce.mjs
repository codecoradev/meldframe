/* global loadImage -- defined in the probe page's script (`probeJs`), where the attempts run, not in Node */
// Two things a clean run cannot show. `enforcement`: the policy has teeth, because each thing it is meant to stop is tried from inside the
// loaded editor and the browser reports it (and, for a style set through the CSSOM, does not: that is why no `style-src` relaxation is
// needed). `negative`: a tightened policy makes the same page fail, so the check is able to fail.
import assert from 'node:assert/strict';

const OTHER = 'https://example.invalid';

/** Each attempt runs in the page and says what happened; `directive` is the one the browser must name (null: it must report nothing). */
const ATTEMPTS = [
  { name: 'eval through new Function', directive: 'script-src', blocked: 'eval', run: async () => { try { new Function('return 1')(); return 'ran'; } catch (e) { return e.name; } }, outcome: 'EvalError' },
  { name: 'an inline script element', directive: 'script-src-elem', blocked: 'inline', run: async () => { const s = document.createElement('script'); s.textContent = 'window.__ran = 1'; document.head.append(s); return String(window.__ran); }, outcome: 'undefined' },
  { name: 'an inline event handler attribute', directive: 'script-src-attr', blocked: 'inline', run: async () => { const d = document.createElement('div'); d.setAttribute('onclick', 'window.__ran2 = 1'); document.body.append(d); d.click(); return String(window.__ran2); }, outcome: 'undefined' },
  { name: 'a javascript: URL', directive: 'script-src-elem', blocked: 'inline', run: async () => { const a = document.createElement('a'); a.href = 'javascript:window.__ran3=1'; document.body.append(a); a.click(); await new Promise((r) => setTimeout(r, 50)); return String(window.__ran3); }, outcome: 'undefined' },
  { name: 'fetch of another origin', directive: 'connect-src', blocked: OTHER, run: async (o) => { try { await fetch(`${o}/x`); return 'ok'; } catch (e) { return e.name; } }, outcome: 'TypeError' },
  { name: 'a WebSocket to another origin', directive: 'connect-src', blocked: 'wss://example.invalid', run: async () => { try { const w = new WebSocket('wss://example.invalid/'); await new Promise((res) => { w.onerror = res; w.onopen = res; }); return w.readyState === 1 ? 'open' : 'refused'; } catch { return 'refused'; } }, outcome: 'refused' },
  { name: 'an image from another origin', directive: 'img-src', blocked: OTHER, run: async (o) => loadImage(`${o}/x.png`), outcome: 'error' },
  { name: 'a data: image', directive: 'img-src', blocked: 'data', run: async () => loadImage('data:image/gif;base64,R0lGODlhAQABAAAAACw='), outcome: 'error' },
  { name: 'a blob: image', directive: 'img-src', blocked: 'blob', run: async () => loadImage(URL.createObjectURL(new Blob(['x'], { type: 'image/png' }))), outcome: 'error' },
  { name: 'a stylesheet from another origin', directive: 'style-src-elem', blocked: OTHER, run: async (o) => { const l = document.createElement('link'); l.rel = 'stylesheet'; l.href = `${o}/x.css`; document.head.append(l); return 'added'; }, outcome: 'added' },
  { name: 'an inline style element', directive: 'style-src-elem', blocked: 'inline', run: async () => { const s = document.createElement('style'); s.textContent = 'body{outline:3px solid red}'; document.head.append(s); return getComputedStyle(document.body).outlineStyle; }, outcome: 'none' },
  { name: 'a style attribute set as an attribute', directive: 'style-src-attr', blocked: 'inline', run: async () => { const d = document.createElement('div'); d.setAttribute('style', 'color: red'); document.body.append(d); return getComputedStyle(d).color; }, outcome: 'rgb(0, 0, 0)', loose: true },
  { name: 'a style set through the CSSOM (what Svelte and React do)', directive: null, run: async () => { const d = document.createElement('div'); d.textContent = 'x'; d.style.color = 'rgb(255, 0, 0)'; d.style.cssText += '; width: 10px'; document.body.append(d); return getComputedStyle(d).color; }, outcome: 'rgb(255, 0, 0)' },
  { name: 'a worker from a blob: URL', directive: 'worker-src', blocked: 'blob', run: async () => { try { const w = new Worker(URL.createObjectURL(new Blob(['postMessage(1)']))); const r = await new Promise((res) => { w.onmessage = () => res('ran'); w.onerror = () => res('error'); setTimeout(() => res('silent'), 800); }); return r; } catch (e) { return e.name; } }, outcome: /error|silent|SecurityError/ },
  { name: 'an object element', directive: 'object-src', blocked: OTHER, run: async (o) => { const e = document.createElement('object'); e.data = `${o}/x.swf`; document.body.append(e); return 'added'; }, outcome: 'added' },
  { name: 'a frame of another origin', directive: 'frame-src', blocked: OTHER, run: async (o) => { const f = document.createElement('iframe'); f.src = `${o}/`; document.body.append(f); return 'added'; }, outcome: 'added' },
  { name: 'a base element', directive: 'base-uri', blocked: OTHER, run: async (o) => { const b = document.createElement('base'); b.href = `${o}/`; document.head.append(b); return new URL('x', document.baseURI).origin === o ? 'applied' : 'ignored'; }, outcome: 'ignored' },
  { name: 'a font from another origin', directive: 'font-src', blocked: OTHER, run: async (o) => { try { await new FontFace('csp-x', `url(${o}/f.woff2)`).load(); return 'loaded'; } catch (e) { return e.name; } }, outcome: /./ },
];

/** The probe page: a document of its own under the same headers, whose script runs one attempt at load, as page code (a script that the
 *  test tool evaluates is exempt from the policy's eval rule, so the attempts must not be run from the tool). */
const PROBE_HTML = '<!doctype html><html><head><meta charset="utf-8"><title>probe</title></head><body><script src="/probe.js"></script></body></html>\n';
const probeJs = () => `const loadImage = (src) => new Promise((res) => { const i = new Image(); i.onload = () => res('load'); i.onerror = () => res('error'); i.src = src; });
const other = ${JSON.stringify(OTHER)};
const attempts = [${ATTEMPTS.map((a) => a.run.toString()).join(',\n')}];
window.__csp = [];
document.addEventListener('securitypolicyviolation', (e) => window.__csp.push({ effectiveDirective: e.effectiveDirective, blockedURI: e.blockedURI, disposition: e.disposition }));
attempts[Number(location.hash.slice(1))](other).then((r) => { window.__out = String(r); }, (e) => { window.__out = 'threw ' + e.name; });
`;

export async function enforcement(ctx, run, { csp, startStatic, dir }) {
  const { mkdirSync, writeFileSync, rmSync } = await import('node:fs');
  mkdirSync(dir, { recursive: true });
  writeFileSync(`${dir}/index.html`, PROBE_HTML);
  writeFileSync(`${dir}/probe.js`, probeJs());
  const probe = await startStatic({ dir, csp });
  try {
    for (const [index, a] of ATTEMPTS.entries()) {
      await run.scene(`enforcement (${a.name})`, `/#${index}`, async ({ page, check, until }) => {
        await check(`the policy stops: ${a.name}${a.directive ? '' : ' (and does not report the CSSOM)'}`, async () => {
          await until('the attempt finished', async () => (await page.evaluate(() => window.__out)) !== undefined, 10000);
          await new Promise((r) => setTimeout(r, 300));
          const outcome = await page.evaluate(() => window.__out);
          const seen = await page.evaluate(() => window.__csp);
          if (a.outcome instanceof RegExp) assert.match(String(outcome), a.outcome);
          else if (!a.loose) assert.equal(outcome, a.outcome, `what the attempt did: ${outcome}`);
          if (a.directive === null) return assert.deepEqual(seen, [], 'the CSSOM is not a violation');
          const hit = seen.find((v) => v.effectiveDirective === a.directive);
          assert.ok(hit, `no ${a.directive} violation; the browser said ${JSON.stringify(seen)}`);
          assert.equal(hit.disposition, 'enforce');
          assert.ok(hit.blockedURI.includes(a.blocked) || hit.blockedURI === '' || (hit.blockedURI === 'inline' && a.blocked === 'inline'), `blocked ${hit.blockedURI}, expected ${a.blocked}`);
        });
      }, { base: probe.url, expectClean: false });
    }
    await run.scene('enforcement (framing)', '/', async ({ check, until }) => {
      await check('the editor cannot be framed by another page (frame-ancestors)', async () => {
        await ctx.probePage.setContent(`<iframe id="f" src="${ctx.front}/" style="width:400px;height:300px"></iframe>`);
        await until('the frame settled', async () => ctx.probePage.frames().length > 1 && ctx.probePage.frames()[1].url() !== 'about:blank');
        const frame = ctx.probePage.frames()[1];
        assert.ok(!frame.url().startsWith(ctx.front), `the editor was framed: ${frame.url()}`);
        assert.ok(/chrome-error/.test(frame.url()), `the frame is ${frame.url()}`);
      });
    }, { expectClean: false });
  } finally {
    probe.stop();
    rmSync(dir, { recursive: true, force: true });
  }
}

/** A tightened policy, the page that must then fail, and what shows that it did. */
const NEGATIVE = [
  { name: 'no wasm-unsafe-eval', policy: "default-src 'self'; script-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'", directive: 'script-src', blocked: 'wasm-eval' },
  { name: 'connect-src none', policy: "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'none'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'", directive: 'connect-src', blocked: '' },
  { name: 'default-src none', policy: "default-src 'none'", directive: 'script-src-elem', blocked: '' },
];

export async function negative(ctx, run, restart) {
  for (const n of NEGATIVE) {
    await restart(n.policy);
    await run.scene(`negative (${n.name})`, '/', async ({ page, w, check }) => {
      await check(`the tightened policy "${n.name}" produces a violation and the editor does not come up`, async () => {
        await new Promise((r) => setTimeout(r, 6000));
        const seen = await w.collect();
        const hit = seen.violations.find((v) => v.effectiveDirective === n.directive && v.blockedURI.includes(n.blocked));
        assert.ok(hit, `no ${n.directive} violation (${n.blocked}); the browser said ${JSON.stringify(seen.violations)}`);
        assert.equal(await page.locator('[data-testid=connection][data-state=live]').count(), 0, 'the editor came up under a policy that forbids what it needs');
      });
    }, { expectClean: false });
  }
}
