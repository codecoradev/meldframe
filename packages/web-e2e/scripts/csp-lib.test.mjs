// The pure parts of csp-lib.mjs: the reading of a policy, the sorting of what the browser reported, the headers the front proxy keeps or
// drops, and the PNG the check uploads. The browser check itself (`csp-e2e.mjs`) is run by hand; these run with `npm test`.
import { inflateSync } from 'node:zlib';
import { describe, expect, it } from 'vitest';
import { describeViolation, effectiveSources, isCspMessage, missingHeaders, newToken, parsePolicy, png, POLICY_HEADERS, upstreamHeaders, weakSources } from './csp-lib.mjs';

const STARTING = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'";

describe('parsePolicy', () => {
  it('reads each directive and its sources', () => {
    const p = parsePolicy(STARTING);
    expect(p['default-src']).toEqual(["'self'"]);
    expect(p['script-src']).toEqual(["'self'", "'wasm-unsafe-eval'"]);
    expect(p['frame-ancestors']).toEqual(["'none'"]);
    expect(Object.keys(p)).toHaveLength(6);
  });
  it('lower-cases names, skips empty parts and keeps the first of a repeated directive (as a browser does)', () => {
    const p = parsePolicy("Default-Src 'self';; ;img-src a; IMG-SRC b");
    expect(p).toEqual({ 'default-src': ["'self'"], 'img-src': ['a'] });
  });
  it('reads an empty text as no directives', () => {
    expect(parsePolicy('')).toEqual({});
    expect(parsePolicy(' ; ; ')).toEqual({});
  });
});

describe('effectiveSources', () => {
  const p = parsePolicy(STARTING);
  it('uses the directive itself, else default-src, else nothing', () => {
    expect(effectiveSources(p, 'script-src')).toEqual(["'self'", "'wasm-unsafe-eval'"]);
    expect(effectiveSources(p, 'img-src')).toEqual(["'self'"]);
    expect(effectiveSources(p, 'font-src')).toEqual(["'self'"]);
    expect(effectiveSources(parsePolicy("script-src 'self'"), 'img-src')).toBeNull();
  });
});

describe('weakSources', () => {
  it('finds none in the starting policy', () => {
    expect(weakSources(parsePolicy(STARTING))).toEqual([]);
  });
  it('finds a wildcard, unsafe-eval and a bare scheme, naming the directive', () => {
    const weak = weakSources(parsePolicy("default-src *; script-src 'self' 'unsafe-eval'; img-src https: data:; connect-src ws:"));
    expect(weak).toEqual(['default-src *', "script-src 'unsafe-eval'", 'img-src https:', 'connect-src ws:']);
  });
  it('does not count unsafe-inline or wasm-unsafe-eval as these (they have their own tests in the browser check)', () => {
    expect(weakSources(parsePolicy("script-src 'wasm-unsafe-eval'"))).toEqual([]);
  });
});

describe('isCspMessage', () => {
  it('recognises the lines Chromium writes for a blocked load or inline', () => {
    expect(isCspMessage("Refused to execute inline script because it violates the following Content Security Policy directive: \"script-src 'self'\"")).toBe(true);
    expect(isCspMessage("Refused to load the image 'x' because it violates")).toBe(true);
    expect(isCspMessage('Content Security Policy: The page’s settings blocked')).toBe(true);
  });
  it('lets an ordinary line pass', () => {
    expect(isCspMessage('Failed to load resource: the server responded with a status of 404')).toBe(false);
    expect(isCspMessage('')).toBe(false);
  });
});

describe('describeViolation', () => {
  const base = { effectiveDirective: 'script-src-elem', blockedURI: '', disposition: 'enforce', sourceFile: '', lineNumber: 0 };
  it('says inline for an empty blocked uri and the page for no file', () => {
    expect(describeViolation(base)).toBe('script-src-elem blocked inline (enforce) at the page:0');
  });
  it('cuts a long uri and names the file and line', () => {
    const s = describeViolation({ ...base, blockedURI: `https://x/${'a'.repeat(200)}`, sourceFile: 'https://x/app.js', lineNumber: 7 });
    expect(s).toContain('...');
    expect(s.length).toBeLessThan(200);
    expect(s).toMatch(/at https:\/\/x\/app\.js:7$/);
  });
});

describe('upstreamHeaders', () => {
  it('replaces the host and drops a credential the page sent', () => {
    const h = upstreamHeaders({ authorization: 'Bearer evil', cookie: 'a=b', accept: 'x', host: 'page' }, 'tok', '127.0.0.1:1');
    expect(h).toEqual({ accept: 'x', host: '127.0.0.1:1', authorization: 'Bearer tok' });
  });
  it('adds no credential when there is no token', () => {
    expect(upstreamHeaders({ authorization: 'x' }, '', 'h')).toEqual({ host: 'h' });
  });
});

describe('missingHeaders', () => {
  const at = (path, headers, protocol = 'http:') => ({ url: new URL(`${protocol}//h${path}`), status: 200, headers });
  const all = Object.fromEntries(POLICY_HEADERS.map((h) => [h, 'x']));
  const noHsts = Object.fromEntries(POLICY_HEADERS.filter((h) => h !== 'strict-transport-security').map((h) => [h, 'x']));
  it('passes a response with the four headers, and with three on http', () => {
    expect(missingHeaders([at('/', all)], { https: true })).toEqual([]);
    expect(missingHeaders([at('/', noHsts)], { https: false })).toEqual([]);
  });
  it('names the header a response lacks, with its status and path', () => {
    const lacking = Object.fromEntries(Object.entries(noHsts).filter(([name]) => name !== 'referrer-policy'));
    expect(missingHeaders([at('/assets/a.js', lacking)])).toEqual(['200 /assets/a.js lacks referrer-policy']);
  });
  it('wants HSTS only on https', () => {
    expect(missingHeaders([at('/', noHsts)], { https: true })).toEqual(['200 / lacks strict-transport-security']);
  });
  it('leaves the API, the captures and non-http urls alone', () => {
    expect(missingHeaders([at('/v1/health', {}), at('/captures/x', {}), { url: new URL('data:text/plain,x'), status: 200, headers: {} }])).toEqual([]);
  });
});

describe('newToken', () => {
  it('is long enough for the server (16 bytes or more), hex after a prefix, and new each time', () => {
    const a = newToken();
    expect(a).toMatch(/^csp-[0-9a-f]{32}$/);
    expect(a.length).toBeGreaterThanOrEqual(16);
    expect(newToken()).not.toBe(a);
  });
});

describe('png', () => {
  it('makes a PNG that decodes to the colour asked for', () => {
    const bytes = png(3, 2, [0x12, 0xab, 0x34]);
    expect([...bytes.subarray(0, 8)]).toEqual([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
    expect(bytes.readUInt32BE(16)).toBe(3);
    expect(bytes.readUInt32BE(20)).toBe(2);
    const idat = bytes.indexOf('IDAT');
    const len = bytes.readUInt32BE(idat - 4);
    const raw = inflateSync(bytes.subarray(idat + 4, idat + 4 + len));
    expect(raw).toHaveLength((3 * 3 + 1) * 2);
    for (let y = 0; y < 2; y++) {
      expect(raw[y * 10]).toBe(0);
      for (let x = 0; x < 3; x++) expect([...raw.subarray(y * 10 + 1 + x * 3, y * 10 + 4 + x * 3)]).toEqual([0x12, 0xab, 0x34]);
    }
    expect(bytes.subarray(-12, -8).readUInt32BE()).toBe(0);
    expect(bytes.subarray(-8, -4).toString()).toBe('IEND');
  });
});
