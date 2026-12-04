import { describe, expect, it } from 'vitest';
import { applyAuth, checkTarget, guardRequest, isProxied, resolveProxy } from './proxy-guard';

// Characterization of every refusal of the dev proxy guard, written before the guard moved out of web-tools
// (ADR-0022, slice 19a) and kept green after it: the move changes no answer. Each case states what the guard
// does today, including the quirks, so that a later change (the sign-in mode of slice 19b) shows as a failed case.

const PORT = 5173;
const ok = { host: `127.0.0.1:${PORT}`, origin: `http://127.0.0.1:${PORT}` };
const status = (r: Parameters<typeof guardRequest>[0]) => guardRequest(r, PORT)?.status;

describe('Host (the token must never serve a rebinding or a foreign name)', () => {
  it('lets a loopback name through in any letter case', () => {
    expect(status({ method: 'GET', host: `LOCALHOST:${PORT}` })).toBeUndefined();
    expect(status({ method: 'GET', host: `LocalHost:${PORT}` })).toBeUndefined();
  });
  it('refuses a name that only starts or ends like a loopback name', () => {
    for (const h of [
      `localhost.evil.example:${PORT}`,
      `127.0.0.1.nip.io:${PORT}`,
      `evil-localhost:${PORT}`,
      `localhost.:${PORT}`,
      `0.0.0.0:${PORT}`,
      `127.0.0.2:${PORT}`,
      `[::2]:${PORT}`,
      `[::ffff:127.0.0.1]:${PORT}`,
    ]) {
      expect(status({ method: 'GET', host: h }), h).toBe(403);
    }
  });
  it('refuses a missing, empty or malformed Host, and one that carries a user name or a path', () => {
    for (const h of [undefined, '', ':', `:${PORT}`, `user@127.0.0.1:${PORT}`, `127.0.0.1:${PORT}/x`, `127.0.0.1:${PORT} `, ` 127.0.0.1:${PORT}`, `127.0.0.1:${PORT}:${PORT}`]) {
      expect(status({ method: 'GET', host: h }), JSON.stringify(h)).toBe(403);
    }
  });
  it('refuses a missing port, a wrong port, and a port that is the same number with a sign or a zero', () => {
    for (const h of ['127.0.0.1', 'localhost', `127.0.0.1:${PORT + 1}`, `127.0.0.1:0${PORT}`, `127.0.0.1:+${PORT}`, `127.0.0.1:${PORT}.0`]) {
      expect(status({ method: 'GET', host: h }), h).toBe(403);
    }
  });
  it('is judged first: a bad Host is refused with the same answer whatever else the request holds', () => {
    const bad = guardRequest({ method: 'POST', contentType: 'application/json', host: 'evil.example', origin: 'http://evil.example', secFetchSite: 'same-origin' }, PORT);
    expect(bad).toEqual({ status: 403, reason: 'the dev proxy answers only to its own loopback address' });
  });
  it('compares with the port the server listens on now (a server that has no address yet is port 0)', () => {
    expect(guardRequest({ method: 'GET', host: `127.0.0.1:${PORT}` }, 0)?.status).toBe(403);
    expect(guardRequest({ method: 'GET', host: '127.0.0.1:0' }, 0)).toBeNull();
  });
});

describe('Origin', () => {
  it('refuses an origin that is not exactly the page: scheme, name, port, case, null, trailing text', () => {
    for (const o of [
      `https://127.0.0.1:${PORT}`,
      `http://localhost:${PORT}`,
      `http://127.0.0.1`,
      `http://127.0.0.1:${PORT}/`,
      `http://127.0.0.1:${PORT}.evil.example`,
      `HTTP://127.0.0.1:${PORT}`,
      'null',
      '',
      `http://evil.example@127.0.0.1:${PORT}`,
    ]) {
      expect(status({ method: 'GET', host: ok.host, origin: o }), o).toBe(403);
    }
  });
  it('answers an origin refusal with its own reason', () => {
    expect(guardRequest({ method: 'GET', host: ok.host, origin: 'https://evil.example' }, PORT)?.reason).toBe('the origin is not the dev page');
  });
  it('takes the origin of the name the browser used (localhost) and not another loopback name', () => {
    expect(status({ method: 'GET', host: `localhost:${PORT}`, origin: `http://localhost:${PORT}` })).toBeUndefined();
    expect(status({ method: 'GET', host: `localhost:${PORT}`, origin: `http://127.0.0.1:${PORT}` })).toBe(403);
  });
  it('lets a plain GET with no Origin through (a same-origin read of the page itself), and refuses the same as an upgrade', () => {
    expect(status({ method: 'GET', host: ok.host })).toBeUndefined();
    const up = guardRequest({ method: 'GET', host: ok.host, upgrade: true }, PORT);
    expect(up).toEqual({ status: 403, reason: 'a WebSocket needs the dev page as its origin' });
  });
});

describe('WebSocket upgrade', () => {
  it('goes through the same checks as a request: Host, Sec-Fetch-Site and Origin', () => {
    const up = { method: 'GET', upgrade: true, ...ok };
    expect(status(up)).toBeUndefined();
    expect(status({ ...up, host: `evil.example:${PORT}`, origin: `http://evil.example:${PORT}` })).toBe(403);
    expect(status({ ...up, secFetchSite: 'cross-site' })).toBe(403);
    expect(status({ ...up, origin: 'http://evil.example' })).toBe(403);
    expect(status({ ...up, origin: undefined })).toBe(403);
  });
  it('needs no content type (an upgrade is a GET)', () => {
    expect(status({ method: 'GET', upgrade: true, ...ok })).toBeUndefined();
  });
});

describe('Sec-Fetch-Site', () => {
  it('is judged before the Origin, so a cross-site request with a correct Origin is still refused', () => {
    const r = guardRequest({ method: 'GET', ...ok, secFetchSite: 'cross-site' }, PORT);
    expect(r).toEqual({ status: 403, reason: 'the request does not come from the dev page' });
  });
  it('is judged after the Host', () => {
    const r = guardRequest({ method: 'GET', host: 'evil.example', secFetchSite: 'cross-site' }, PORT);
    expect(r?.reason).toBe('the dev proxy answers only to its own loopback address');
  });
  it('is compared exactly: another letter case is another value', () => {
    expect(status({ method: 'GET', ...ok, secFetchSite: 'Same-Origin' })).toBe(403);
    expect(status({ method: 'GET', ...ok, secFetchSite: 'NONE' })).toBe(403);
  });
});

describe('method and content type', () => {
  it('lets a read through with no body type: GET, HEAD and an unset method', () => {
    for (const method of ['GET', 'HEAD', undefined]) expect(status({ method, ...ok }), String(method)).toBeUndefined();
  });
  it('asks JSON of every write: POST, PUT, PATCH, DELETE and a method the guard does not know', () => {
    for (const method of ['POST', 'PUT', 'PATCH', 'DELETE', 'OPTIONS', 'TRACE', 'CONNECT', 'PURGE', 'get', 'head']) {
      expect(status({ method, ...ok }), method).toBe(415);
      expect(status({ method, contentType: 'application/json', ...ok }), `${method} json`).toBeUndefined();
    }
  });
  it('refuses the content types that a cross-site form or a simple request can send', () => {
    for (const t of ['application/x-www-form-urlencoded', 'multipart/form-data; boundary=x', 'text/plain', 'text/plain;charset=UTF-8', 'application/octet-stream', 'image/png', '']) {
      expect(status({ method: 'POST', contentType: t, ...ok }), t).toBe(415);
    }
  });
  it('reads the type with its parameters and in any letter case', () => {
    for (const t of ['application/json; charset=utf-8', 'APPLICATION/JSON', 'Application/Json;charset=UTF-8']) {
      expect(status({ method: 'POST', contentType: t, ...ok }), t).toBeUndefined();
    }
  });
  it('answers a type refusal with its own reason', () => {
    expect(guardRequest({ method: 'POST', contentType: 'text/plain', ...ok }, PORT)).toEqual({ status: 415, reason: 'writes must be application/json' });
  });
  it('is judged after the Origin: a foreign page that sends JSON is still refused as foreign', () => {
    expect(status({ method: 'POST', contentType: 'application/json', host: ok.host, origin: 'https://evil.example' })).toBe(403);
  });
});

describe('the capture upload (PNG, under /captures only)', () => {
  const png = (url: string | undefined, method = 'POST') => status({ method, contentType: 'image/png', url, ...ok });
  it('takes a PNG at /captures and /captures/..., with a type parameter', () => {
    expect(png('/captures')).toBeUndefined();
    expect(png('/captures/req_1')).toBeUndefined();
    expect(status({ method: 'PUT', contentType: 'IMAGE/PNG; x=1', url: '/captures/r', ...ok })).toBeUndefined();
  });
  it('refuses a PNG anywhere else, including look-alike paths and a missing url', () => {
    for (const u of ['/capturesx', '/capture/1', '/x/captures/1', '/v1/captures/1', '//captures/1', '/Captures/1', ' /captures/1', undefined]) {
      expect(png(u), String(u)).toBe(415);
    }
  });
  it('is still bound by the Host, the Origin and Sec-Fetch-Site', () => {
    const base = { method: 'POST', contentType: 'image/png', url: '/captures/r' };
    expect(status({ ...base, host: 'evil.example' })).toBe(403);
    expect(status({ ...base, host: ok.host, origin: 'https://evil.example' })).toBe(403);
    expect(status({ ...base, ...ok, secFetchSite: 'same-site' })).toBe(403);
  });
});

describe('isProxied (what the guard sees is what Vite forwards)', () => {
  it('is a plain, case-sensitive prefix test on the raw url: an encoded or dotted path is the string Vite tests', () => {
    for (const u of ['/V1', '/%76%31/x', '//v1', ' /v1', 'v1', '/capture', '/captures2', '/Captures/1']) expect(isProxied(u), u).toBe(false);
    for (const u of ['/v1/../x', '/captures/../v2', '/v1%2f', '/captures?x=1'.replace('?x=1', '')]) expect(isProxied(u), u).toBe(true);
  });
});

describe('checkTarget (the token is sent to the target)', () => {
  it('accepts the three loopback names, with a path or a port', () => {
    for (const t of ['http://127.0.0.1', 'http://localhost:9', 'http://[::1]:8080', 'http://LOCALHOST:8080/x', 'https://127.0.0.1:8443']) {
      expect(checkTarget(t, undefined), t).toEqual({});
    }
  });
  it('refuses a name that only looks like loopback, and any other address of this machine', () => {
    for (const t of ['http://localhost.evil.example', 'http://127.0.0.1.evil.example', 'http://127.0.0.1@evil.example', 'http://evil.example#127.0.0.1', 'http://0.0.0.0:8080', 'http://127.0.0.2:8080', 'http://[::ffff:7f00:1]']) {
      const r = checkTarget(t, undefined);
      expect(r.error, t).toMatch(/MELDFRAME_WEB_ALLOW_REMOTE/);
    }
  });
  it('opts in to a remote target with the value 1 only', () => {
    for (const v of [undefined, '', '0', 'true', 'yes', ' 1', '1 ', 'on']) {
      expect(checkTarget('https://example.com', v).error, String(v)).toBeDefined();
    }
    expect(checkTarget('https://example.com', '1').error).toBeUndefined();
  });
  it('refuses a target that is not an http address at all', () => {
    for (const t of ['', 'nonsense', '//localhost']) expect(checkTarget(t, '1').error, t).toBeDefined();
    expect(checkTarget('file:///etc/passwd', undefined).error).toMatch(/MELDFRAME_WEB_ALLOW_REMOTE/);
  });
  it('does not repeat user information of the target in what it says', () => {
    const r = checkTarget('https://user:pass@example.com', undefined);
    expect(r.error).toBeDefined();
    expect(r.error).not.toContain('pass');
    expect(checkTarget('https://user:pass@example.com', '1').warning).not.toContain('pass');
  });
});

describe('resolveProxy never says the token', () => {
  const token = 'tok_0123456789abcdef_secret';
  it('keeps it out of the target, the warning and the error for every target it accepts or refuses', () => {
    for (const server of [undefined, 'http://127.0.0.1:8080', 'https://example.test', 'nonsense']) {
      for (const allow of [undefined, '1']) {
        const r = resolveProxy({ MELDFRAME_SERVER: server, MELDFRAME_WEB_TOKEN: token, MELDFRAME_WEB_ALLOW_REMOTE: allow });
        expect(`${r.target} ${r.error ?? ''} ${r.warning ?? ''}`, `${server} ${allow}`).not.toContain(token);
      }
    }
  });
  it('refuses a token that could split a header, and says only the name of the variable', () => {
    for (const bad of ['SECRET\r\nX-Evil: 1', 'SECRET\nb', 'SECRET b', ' SECRET', 'SECRET ', 'SECRET\tb', 'SECRET\u00e9', 'SECRET\u0000b', 'SECRET\u007fb', 'SECRET\u2028b']) {
      const r = resolveProxy({ MELDFRAME_WEB_TOKEN: bad });
      expect(r.error, JSON.stringify(bad)).toContain('MELDFRAME_WEB_TOKEN');
      expect(r.error).not.toContain('SECRET');
    }
  });
  it('trims the server address and not the token', () => {
    expect(resolveProxy({ MELDFRAME_SERVER: '  http://127.0.0.1:9000  ' }).target).toBe('http://127.0.0.1:9000');
    expect(resolveProxy({ MELDFRAME_WEB_TOKEN: 'abc ' }).error).toContain('MELDFRAME_WEB_TOKEN');
  });
  it('lets a remote target through only with the opt-in, and then forwards the Host of the upstream', () => {
    expect(resolveProxy({ MELDFRAME_SERVER: 'https://dev.example.test' }).error).toContain('MELDFRAME_WEB_ALLOW_REMOTE');
    expect(resolveProxy({ MELDFRAME_SERVER: 'https://dev.example.test' }).changeOrigin).toBe(true);
    expect(resolveProxy({ MELDFRAME_SERVER: 'http://localhost:8080' }).changeOrigin).toBe(false);
  });
  it('reports the target error before the token error', () => {
    const r = resolveProxy({ MELDFRAME_SERVER: 'https://dev.example.test', MELDFRAME_WEB_TOKEN: 'a b' });
    expect(r.error).toContain('MELDFRAME_WEB_ALLOW_REMOTE');
  });
});

describe('applyAuth (the proxy owns Authorization)', () => {
  const headers = () => {
    const h = new Map<string, string>([
      ['authorization', 'Bearer from-the-browser'],
      ['cookie', 'session=abc'],
    ]);
    return { h, setHeader: (k: string, v: string) => void h.set(k, v), removeHeader: (k: string) => void h.delete(k) };
  };
  it('writes one Bearer header and nothing else, and leaves the other headers alone', () => {
    const r = headers();
    applyAuth(r, 'dev-token');
    expect(r.h.get('authorization')).toBe('Bearer dev-token');
    expect(r.h.get('cookie')).toBe('session=abc');
    expect([...r.h.keys()].sort()).toEqual(['authorization', 'cookie']);
  });
  it('removes a browser Authorization for an unset or empty token', () => {
    for (const t of [undefined, '']) {
      const r = headers();
      applyAuth(r, t);
      expect(r.h.has('authorization'), String(t)).toBe(false);
      expect(r.h.get('cookie')).toBe('session=abc');
    }
  });
});
