import { describe, expect, it } from 'vitest';
import { BACKCHANNEL_PATH, CALLBACK_PATH, applyAuth, devSession, guardRequest, resolveProxy } from './proxy-guard';

// The sign-in mode (MELDFRAME_WEB_SIGNIN=1, ADR-0022, slice 19b): the proxy sends no token, the browser's cookies are the
// credential, and two requests that do not come from the page itself have a rule of their own.

const PORT = 5173;
const page = { host: `127.0.0.1:${PORT}`, origin: `http://127.0.0.1:${PORT}` };
const SIGN_IN = { signIn: true };

describe('the sign-in mode of the guard', () => {
  it('lets the browser come back from the provider: a navigation to the callback, whatever site it was sent from', () => {
    for (const site of [undefined, 'cross-site', 'same-site', 'same-origin', 'none']) {
      const r = { method: 'GET', host: page.host, url: `${CALLBACK_PATH}?code=c&state=s`, secFetchSite: site, secFetchMode: 'navigate' };
      expect(guardRequest(r, PORT, SIGN_IN), String(site)).toBeNull();
    }
    expect(guardRequest({ method: 'GET', host: page.host, url: CALLBACK_PATH }, PORT, SIGN_IN)).toBeNull();
  });

  it('refuses the same request in the token mode, which is why the token mode never meets a provider', () => {
    const r = { method: 'GET', host: page.host, url: `${CALLBACK_PATH}?code=c`, secFetchSite: 'cross-site', secFetchMode: 'navigate' };
    expect(guardRequest(r, PORT)?.status).toBe(403);
  });

  it('lets only a navigation through, only to the callback, only by GET and never an upgrade', () => {
    const base = { host: page.host, url: `${CALLBACK_PATH}?code=c`, secFetchSite: 'cross-site' };
    expect(guardRequest({ ...base, method: 'GET', secFetchMode: 'cors' }, PORT, SIGN_IN)?.status).toBe(403);
    expect(guardRequest({ ...base, method: 'GET', secFetchMode: 'no-cors' }, PORT, SIGN_IN)?.status).toBe(403);
    expect(guardRequest({ ...base, method: 'POST', secFetchMode: 'navigate', contentType: 'application/json' }, PORT, SIGN_IN)?.status).toBe(403);
    expect(guardRequest({ ...base, method: 'GET', secFetchMode: 'navigate', url: '/v1/files/f' }, PORT, SIGN_IN)?.status).toBe(403);
    expect(guardRequest({ ...base, method: 'GET', secFetchMode: 'navigate', url: `${CALLBACK_PATH}/x` }, PORT, SIGN_IN)?.status).toBe(403);
    expect(guardRequest({ ...base, method: 'GET', secFetchMode: 'navigate', url: '/v1/auth/login' }, PORT, SIGN_IN)?.status).toBe(403);
    expect(guardRequest({ ...base, method: 'GET', secFetchMode: 'navigate', upgrade: true }, PORT, SIGN_IN)?.status).toBe(403);
  });

  it('still holds the Host rule for the callback: a rebinding name is refused', () => {
    const r = { method: 'GET', url: CALLBACK_PATH, secFetchSite: 'cross-site', secFetchMode: 'navigate' };
    expect(guardRequest({ ...r, host: `evil.example:${PORT}` }, PORT, SIGN_IN)?.status).toBe(403);
    expect(guardRequest({ ...r, host: '127.0.0.1:1' }, PORT, SIGN_IN)?.status).toBe(403);
    expect(guardRequest(r, PORT, SIGN_IN)?.status).toBe(403);
  });

  it('lets the provider post a logout token: a form with no browser header at all', () => {
    const post = { method: 'POST', host: page.host, url: BACKCHANNEL_PATH, contentType: 'application/x-www-form-urlencoded; charset=UTF-8' };
    expect(guardRequest(post, PORT, SIGN_IN)).toBeNull();
    // A browser always says where a request comes from, so a form posted by a page of another site is not this.
    expect(guardRequest({ ...post, secFetchSite: 'cross-site' }, PORT, SIGN_IN)?.status).toBe(403);
    expect(guardRequest({ ...post, origin: 'https://evil.example' }, PORT, SIGN_IN)?.status).toBe(403);
    expect(guardRequest({ ...post, contentType: 'text/plain' }, PORT, SIGN_IN)?.status).toBe(415);
    expect(guardRequest({ ...post, contentType: 'application/json' }, PORT, SIGN_IN)).toBeNull();
    expect(guardRequest({ ...post, url: '/v1/session/logout' }, PORT, SIGN_IN)?.status).toBe(415);
    expect(guardRequest({ ...post, method: 'PUT' }, PORT, SIGN_IN)?.status).toBe(415);
    expect(guardRequest({ ...post, upgrade: true }, PORT, SIGN_IN)?.status).toBe(403);
    expect(guardRequest(post, PORT)?.status).toBe(415);
  });

  it('keeps every other rule: the page itself, a foreign origin, a write that is not JSON', () => {
    expect(guardRequest({ method: 'GET', url: '/v1/session', ...page }, PORT, SIGN_IN)).toBeNull();
    expect(guardRequest({ method: 'POST', url: '/v1/session/logout', contentType: 'application/json', ...page }, PORT, SIGN_IN)).toBeNull();
    expect(guardRequest({ method: 'POST', url: '/v1/session/logout', contentType: 'application/json', host: page.host, origin: 'https://evil.example' }, PORT, SIGN_IN)?.status).toBe(403);
    expect(guardRequest({ method: 'GET', url: '/v1/grants', ...page, secFetchSite: 'cross-site' }, PORT, SIGN_IN)?.status).toBe(403);
    expect(guardRequest({ method: 'POST', url: '/v1/grants/x/deny', contentType: 'text/plain', ...page }, PORT, SIGN_IN)?.status).toBe(415);
    expect(guardRequest({ method: 'GET', upgrade: true, url: '/v1/live/f', host: page.host }, PORT, SIGN_IN)?.status).toBe(403);
    expect(guardRequest({ method: 'GET', upgrade: true, url: '/v1/live/f', ...page }, PORT, SIGN_IN)).toBeNull();
  });
});

describe('resolveProxy in the sign-in mode', () => {
  it('is on only for 1, sends no token, and says so when one is set', () => {
    const on = resolveProxy({ MELDFRAME_WEB_SIGNIN: '1', MELDFRAME_WEB_TOKEN: 'tok_0123456789abcdef' });
    expect(on).toMatchObject({ signIn: true, token: undefined, error: undefined });
    expect(on.warning).toContain('MELDFRAME_WEB_TOKEN');
    expect(on.warning).not.toContain('tok_0123456789abcdef');
    expect(resolveProxy({ MELDFRAME_WEB_SIGNIN: '1' }).warning).toBeUndefined();
    for (const off of [undefined, '', ' ', '0']) {
      expect(resolveProxy({ MELDFRAME_WEB_SIGNIN: off, MELDFRAME_WEB_TOKEN: 'tok_0123456789abcdef' }), String(off)).toMatchObject({ signIn: false, token: 'tok_0123456789abcdef' });
    }
  });

  it('refuses any other value, so a typo cannot start the token mode by accident', () => {
    for (const bad of ['true', 'yes', '2', 'on']) {
      expect(resolveProxy({ MELDFRAME_WEB_SIGNIN: bad }).error, bad).toContain('MELDFRAME_WEB_SIGNIN');
    }
  });

  it('names the cookie and not the token for a remote target', () => {
    const refused = resolveProxy({ MELDFRAME_WEB_SIGNIN: '1', MELDFRAME_SERVER: 'https://dev.example.test' }).error ?? '';
    expect(refused).toContain('MELDFRAME_WEB_ALLOW_REMOTE');
    expect(refused).toContain('cookie');
    expect(refused).not.toContain('dev token');
    const allowed = resolveProxy({ MELDFRAME_WEB_SIGNIN: '1', MELDFRAME_SERVER: 'https://dev.example.test', MELDFRAME_WEB_ALLOW_REMOTE: '1' });
    expect(allowed.error).toBeUndefined();
    expect(allowed.warning).toContain('cookie');
  });

  it('removes the Authorization header of the browser, as it does with no token', () => {
    const calls: string[] = [];
    applyAuth({ setHeader: (k) => calls.push(`set ${k}`), removeHeader: (k) => calls.push(`remove ${k}`) }, resolveProxy({ MELDFRAME_WEB_SIGNIN: '1', MELDFRAME_WEB_TOKEN: 'tok_0123456789abcdef' }).token);
    expect(calls).toEqual(['remove authorization']);
  });
});

describe('devSession (the answer of the token mode)', () => {
  it('is the shape of the server\'s own SessionInfo, with the dev defaults', () => {
    expect(JSON.parse(devSession({}))).toEqual({ workspace: 'ws_dev', actor: 'agent:dev', tiers: ['read', 'change', 'delete'] });
    expect(JSON.parse(devSession({ MELDFRAME_WEB_ACTOR: ' agent:writer ', MELDFRAME_WEB_WORKSPACE: 'ws_x' }))).toMatchObject({ workspace: 'ws_x', actor: 'agent:writer' });
    expect(JSON.parse(devSession({ MELDFRAME_WEB_ACTOR: '', MELDFRAME_WEB_WORKSPACE: '' }))).toMatchObject({ workspace: 'ws_dev', actor: 'agent:dev' });
  });
});
