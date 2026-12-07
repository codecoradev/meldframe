import { describe, expect, it } from 'vitest';
import { isPerson, loginError, readInfo, readSession, signInUrl } from './session';

const good = { workspace: 'ws_abcdefghij234567abcd', actor: 'person:per_abcdefghij234567abcd', tiers: ['read', 'change'] };
const answer = (status: number, body: string): typeof fetch => (async () => new Response(body, { status })) as unknown as typeof fetch;

describe('readInfo (the body of GET /v1/session)', () => {
  it('reads exactly the three fields, with the tiers in their order and each once', () => {
    expect(readInfo(JSON.stringify(good))).toEqual(good);
    expect(readInfo(JSON.stringify({ ...good, tiers: ['delete', 'read'] }))?.tiers).toEqual(['read', 'delete']);
    expect(readInfo(JSON.stringify({ ...good, tiers: [] }))?.tiers).toEqual([]);
  });

  it('refuses a body that is not the server\'s, whatever else is true of it', () => {
    const bad: unknown[] = [
      null,
      [],
      'text',
      7,
      {},
      { ...good, extra: 1 },
      { workspace: good.workspace, actor: good.actor },
      { ...good, workspace: '' },
      { ...good, workspace: 'ws id with spaces' },
      { ...good, actor: 'person:' + 'x'.repeat(200) },
      { ...good, actor: 'person:per_a\nb' },
      { ...good, actor: 7 },
      { ...good, tiers: 'read' },
      { ...good, tiers: ['read', 'admin'] },
      { ...good, tiers: ['read', 'read'] },
      { ...good, tiers: ['Read'] },
      { ...good, tiers: [1] },
    ];
    for (const b of bad) expect(readInfo(JSON.stringify(b)), JSON.stringify(b)).toBeNull();
    for (const text of ['', '{', 'nope', '{"workspace":']) expect(readInfo(text), text).toBeNull();
  });
});

describe('readSession', () => {
  it('is signed in for a 200 that is the server\'s body', async () => {
    expect(await readSession(answer(200, JSON.stringify(good)))).toEqual({ state: 'signedIn', info: good });
  });

  it('is signed out for a 401 and for nothing else', async () => {
    expect(await readSession(answer(401, '{"error":{"code":"unauthenticated"}}'))).toEqual({ state: 'signedOut' });
    for (const status of [400, 403, 404, 429, 500, 502, 503, 504]) {
      expect(await readSession(answer(status, '')), String(status)).toEqual({ state: 'unavailable' });
    }
  });

  it('is unavailable for a 200 whose body is not the server\'s, for a network failure and for a body that fails halfway', async () => {
    expect(await readSession(answer(200, '<html>a proxy page</html>'))).toEqual({ state: 'unavailable' });
    expect(await readSession(answer(200, '{}'))).toEqual({ state: 'unavailable' });
    const down = (async () => {
      throw new TypeError('Failed to fetch');
    }) as unknown as typeof fetch;
    expect(await readSession(down)).toEqual({ state: 'unavailable' });
    const broken = (async () => ({ status: 200, text: async () => Promise.reject(new Error('cut')) })) as unknown as typeof fetch;
    expect(await readSession(broken)).toEqual({ state: 'unavailable' });
  });

  it('asks for the path of the session with no cache and no body', async () => {
    const seen: [unknown, RequestInit | undefined][] = [];
    const get = (async (url: unknown, init?: RequestInit) => {
      seen.push([url, init]);
      return new Response('', { status: 401 });
    }) as unknown as typeof fetch;
    await readSession(get);
    expect(seen).toHaveLength(1);
    expect(seen[0]![0]).toBe('/v1/session');
    expect(seen[0]![1]?.cache).toBe('no-store');
    expect(seen[0]![1]?.method).toBeUndefined();
    expect(seen[0]![1]?.body).toBeUndefined();
  });
});

describe('signInUrl and loginError', () => {
  it('goes to the login route with the page to come back to, in the form the server reads', () => {
    expect(signInUrl({ pathname: '/', search: '' })).toBe('/v1/auth/login?return_to=%2F');
    expect(signInUrl({ pathname: '/', search: '?layout' })).toBe('/v1/auth/login?return_to=%2F%3Flayout');
  });

  it('leaves out the login_error of an earlier try, so a new try does not come back to the old message', () => {
    expect(signInUrl({ pathname: '/', search: '?login_error=cancelled' })).toBe('/v1/auth/login?return_to=%2F');
    expect(signInUrl({ pathname: '/', search: '?login_error=expired&x=1' })).toBe('/v1/auth/login?return_to=%2F%3Fx%3D1');
  });

  it('encodes what could break out of the value', () => {
    const url = signInUrl({ pathname: '/a b', search: '?q=1&return_to=//evil.example' });
    expect(url.startsWith('/v1/auth/login?return_to=')).toBe(true);
    expect(url.split('return_to=').length).toBe(2);
    expect(url).not.toContain(' ');
    expect(url).not.toContain('&');
  });

  it('reads the code of a refused sign-in from the address', () => {
    expect(loginError('?login_error=cancelled')).toBe('cancelled');
    expect(loginError('')).toBeNull();
    expect(loginError('?other=1')).toBeNull();
  });
});

describe('isPerson', () => {
  it('is true for a person: the screens of this package are a person\'s, and a development token is an agent', () => {
    expect(isPerson(good)).toBe(true);
    expect(isPerson({ ...good, actor: 'agent:dev' })).toBe(false);
    expect(isPerson({ ...good, actor: 'agent:person:x' })).toBe(false);
  });
});
