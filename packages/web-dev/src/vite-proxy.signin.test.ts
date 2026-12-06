import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { CALLBACK_PATH } from './proxy-guard';
import { call, devServer, upgrade, upstream } from './vite-proxy.testutil';

// The sign-in mode in a real Vite dev server in front of a stand-in upstream (ADR-0022, slice 19b): no token is sent, the
// browser's cookie goes to the upstream and the upstream's `Set-Cookie` and redirect come back unchanged, the page does not
// answer its own session question (the server says who the cookie is), and the two requests of the sign-in flow that the page
// itself does not make are let through. The guard's rules for them are in proxy-guard.signin.test.ts.

const TOKEN = 'tok_dev_0123456789abcdef_NEVER_SHOWN';
const COOKIE = '__Host-mf_sid=a-cookie-of-the-browser-0123456789';
const SET_COOKIE = 'mf_sid=a-new-cookie-0123456789; Path=/; HttpOnly; SameSite=Lax';

describe('devProxy in the sign-in mode, in a real Vite dev server', () => {
  const logs: string[] = [];
  let up: Awaited<ReturnType<typeof upstream>>;
  let dev: Awaited<ReturnType<typeof devServer>>;
  let page: Record<string, string>;
  const json = { 'content-type': 'application/json' };

  beforeAll(async () => {
    up = await upstream({ 'set-cookie': SET_COOKIE });
    // A token is set on purpose: the mode must ignore it.
    dev = await devServer({ MELDFRAME_SERVER: `http://127.0.0.1:${up.port}`, MELDFRAME_WEB_SIGNIN: '1', MELDFRAME_WEB_TOKEN: TOKEN }, logs);
    page = { host: `127.0.0.1:${dev.port}`, origin: `http://127.0.0.1:${dev.port}` };
  });
  afterAll(async () => {
    await dev.stop();
    await up.stop();
  });

  it('resolves with no token and a warning that one was ignored', () => {
    expect(dev.dev.resolved).toMatchObject({ signIn: true, token: undefined, error: undefined });
    expect(dev.dev.resolved.warning).toContain('ignored');
  });

  it('sends the browser cookie to the upstream and no Authorization header, not even the browser\'s own', async () => {
    const a = await call(dev.port, '/v1/session', { host: page.host!, cookie: COOKIE, authorization: 'Bearer from-the-browser' });
    expect(a.status).toBe(200);
    const seen = up.seen.at(-1)!;
    expect(seen).toMatchObject({ method: 'GET', url: '/v1/session' });
    expect(seen.headers.cookie).toBe(COOKIE);
    expect(seen.headers.authorization).toBeUndefined();
    expect(JSON.stringify(seen.headers)).not.toContain(TOKEN);
  });

  it('does not answer GET /v1/session itself: the server says who the cookie is', async () => {
    const before = up.seen.length;
    const a = await call(dev.port, '/v1/session', { host: page.host! });
    expect(a.body).toBe('upstream');
    expect(up.seen).toHaveLength(before + 1);
  });

  it('gives the browser the Set-Cookie of the upstream as it was', async () => {
    const a = await call(dev.port, '/v1/session', { host: page.host! });
    expect(a.headers['set-cookie']).toEqual([SET_COOKIE]);
  });

  it('forwards a JSON write of the page with its cookie, as the sign-out is', async () => {
    const a = await call(dev.port, '/v1/session/logout', { ...page, ...json, cookie: COOKIE }, 'POST', '{"all":false}');
    expect(a.status).toBe(200);
    expect(up.seen.at(-1)).toMatchObject({ method: 'POST', url: '/v1/session/logout' });
    expect(up.seen.at(-1)?.headers.cookie).toBe(COOKIE);
    expect((await call(dev.port, '/v1/session/logout', { ...page, 'content-type': 'text/plain', cookie: COOKIE }, 'POST', 'x')).status).toBe(415);
  });

  it('lets the browser come back from the provider to the callback, and nothing else from another site', async () => {
    const before = up.seen.length;
    const back = { host: page.host!, 'sec-fetch-site': 'cross-site', 'sec-fetch-mode': 'navigate', cookie: 'mf_login=a-login-cookie' };
    const a = await call(dev.port, `${CALLBACK_PATH}?code=c&state=s`, back);
    expect(a.status).toBe(200);
    expect(up.seen).toHaveLength(before + 1);
    expect(up.seen.at(-1)).toMatchObject({ method: 'GET', url: `${CALLBACK_PATH}?code=c&state=s` });
    expect(up.seen.at(-1)?.headers.cookie).toBe('mf_login=a-login-cookie');
    expect((await call(dev.port, '/v1/session', { ...back })).status).toBe(403);
    expect((await call(dev.port, '/v1/grants', { ...back })).status).toBe(403);
    expect((await call(dev.port, CALLBACK_PATH, { ...back, 'sec-fetch-mode': 'cors' })).status).toBe(403);
    expect((await call(dev.port, CALLBACK_PATH, { ...back, host: `evil.example:${dev.port}` })).status).toBe(403);
    expect(up.seen).toHaveLength(before + 1);
  });

  it('lets the provider post a logout token, with no cookie of the browser involved', async () => {
    const form = { host: page.host!, 'content-type': 'application/x-www-form-urlencoded' };
    const a = await call(dev.port, '/v1/auth/backchannel-logout', form, 'POST', 'logout_token=x');
    expect(a.status).toBe(200);
    expect(up.seen.at(-1)).toMatchObject({ method: 'POST', url: '/v1/auth/backchannel-logout' });
    const before = up.seen.length;
    expect((await call(dev.port, '/v1/auth/backchannel-logout', { ...form, 'sec-fetch-site': 'cross-site' }, 'POST', 'logout_token=x')).status).toBe(403);
    expect((await call(dev.port, '/v1/session/logout', form, 'POST', 'a=b')).status).toBe(415);
    expect(up.seen).toHaveLength(before);
  });

  it('refuses a foreign Host, a foreign Origin and a cross-site read with nothing sent upstream, as in the token mode', async () => {
    const before = up.seen.length;
    expect((await call(dev.port, '/v1/grants', { host: 'evil.example', cookie: COOKIE })).status).toBe(403);
    expect((await call(dev.port, '/v1/grants', { host: page.host!, origin: 'https://evil.example', cookie: COOKIE })).status).toBe(403);
    expect((await call(dev.port, '/v1/grants', { ...page, 'sec-fetch-site': 'cross-site', cookie: COOKIE })).status).toBe(403);
    expect(up.seen).toHaveLength(before);
  });

  it('upgrades a WebSocket of the page with its cookie and no token, and refuses the rest', async () => {
    expect(await upgrade(dev.port, '/v1/live/f', { ...page, cookie: COOKIE, authorization: 'Bearer from-the-browser' })).toBe('upgraded');
    const seen = up.seen.at(-1)!;
    expect(seen.headers.cookie).toBe(COOKIE);
    expect(seen.headers.authorization).toBeUndefined();
    const sent = up.seen.length;
    expect(await upgrade(dev.port, '/v1/live/f', { host: page.host!, cookie: COOKIE })).toBe('refused');
    expect(await upgrade(dev.port, '/v1/live/f', { host: page.host!, origin: 'https://evil.example', cookie: COOKIE })).toBe('refused');
    expect(await upgrade(dev.port, CALLBACK_PATH, { ...page, 'sec-fetch-site': 'cross-site', 'sec-fetch-mode': 'navigate' })).toBe('refused');
    expect(up.seen).toHaveLength(sent);
  });

  it('never puts the token in an answer to the browser or in the dev server log', async () => {
    const answers = [await call(dev.port, '/v1/session', { host: page.host! }), await call(dev.port, '/v1/session', { host: 'evil.example' })];
    for (const a of answers) expect(JSON.stringify(a)).not.toContain(TOKEN);
    expect(logs.join('\n')).not.toContain(TOKEN);
  });
});
