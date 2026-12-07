import { describe, expect, it } from 'vitest';
import { codeOf, createApi } from './api';

interface Seen {
  path: string;
  init: RequestInit;
}
function fake(status: number, text = '', seen: Seen[] = []): typeof fetch {
  return (async (path: string, init: RequestInit) => {
    seen.push({ path, init });
    return { status, text: async () => text } as Response;
  }) as unknown as typeof fetch;
}
const header = (s: Seen, name: string) => (s.init.headers as Record<string, string>)[name];

describe('the calls', () => {
  it('ask for the two lists with GET, no body and no content type, to the page\'s own paths', async () => {
    const seen: Seen[] = [];
    const api = createApi(fake(200, '{}', seen));
    await api.grants();
    await api.approvals();
    expect(seen.map((s) => [s.init.method, s.path])).toEqual([['GET', '/v1/grants'], ['GET', '/v1/approvals']]);
    for (const s of seen) {
      expect(s.init.body).toBeUndefined();
      expect(header(s, 'content-type')).toBeUndefined();
      expect(s.init.cache).toBe('no-store');
    }
  });

  it('send the cap as the body of Approve and Allow again, and no body for Deny, Retry and Revoke', async () => {
    const seen: Seen[] = [];
    const api = createApi(fake(200, '{}', seen));
    await api.approve('gr_a', ['read', 'delete']);
    await api.allowAgain('gr_a', ['read']);
    await api.deny('gr_a');
    await api.revoke('gr_a');
    await api.retryRevoke('gr_a');
    expect(seen.map((s) => [s.init.method, s.path, s.init.body])).toEqual([
      ['POST', '/v1/grants/gr_a/approve', '{"cap":["read","delete"]}'],
      ['POST', '/v1/grants/gr_a/allow-again', '{"cap":["read"]}'],
      ['POST', '/v1/grants/gr_a/deny', undefined],
      ['DELETE', '/v1/grants/gr_a', undefined],
      ['POST', '/v1/grants/gr_a/retry-revoke', undefined],
    ]);
    // Every write says it is JSON, with a body or without one (the dev proxy refuses a write that does not).
    for (const s of seen) expect(header(s, 'content-type')).toBe('application/json');
  });

  it('send the decision of an approval as exactly one member, and sign out for this sign-in session only', async () => {
    const seen: Seen[] = [];
    const api = createApi(fake(204, '', seen));
    await api.decide('apr_x', 'approve');
    await api.decide('apr_x', 'deny');
    await api.signOut();
    expect(seen.map((s) => [s.path, s.init.body])).toEqual([
      ['/v1/approvals/apr_x/decision', '{"decision":"approve"}'],
      ['/v1/approvals/apr_x/decision', '{"decision":"deny"}'],
      ['/v1/session/logout', '{"all":false}'],
    ]);
  });

  it('never put an id in a path unencoded, and never send a header that carries a credential', async () => {
    const seen: Seen[] = [];
    await createApi(fake(200, '{}', seen)).revoke('../x?y');
    expect(seen[0]!.path).toBe('/v1/grants/..%2Fx%3Fy');
    for (const s of seen) expect(Object.keys(s.init.headers as object).sort()).toEqual(['accept', 'content-type']);
  });
});

describe('the answers', () => {
  it('are ok for a 200 and a 204, with the text', async () => {
    expect(await createApi(fake(200, 'body')).grants()).toEqual({ kind: 'ok', text: 'body' });
    expect(await createApi(fake(204)).signOut()).toEqual({ kind: 'ok', text: '' });
  });

  it('are signed out for a 401 whatever the call and whatever the body says', async () => {
    const api = createApi(fake(401, '{"error":{"code":"unauthenticated"}}'));
    for (const reply of [await api.grants(), await api.approvals(), await api.approve('a', ['read']), await api.decide('a', 'deny'), await api.signOut()]) expect(reply).toEqual({ kind: 'signedOut' });
  });

  it('are a refusal that carries the code and nothing else of the body', async () => {
    const r = await createApi(fake(403, '{"error":{"code":"person_required","message":"<b>secret</b>","retryable":false}}')).deny('gr_a');
    expect(r).toEqual({ kind: 'refused', code: 'person_required' });
    expect(JSON.stringify(r)).not.toContain('secret');
  });

  it('are unavailable for a body that is not the server\'s, an unusable code, a status nobody maps, and a failed network', async () => {
    for (const [status, text] of [[500, ''], [503, 'Bad gateway'], [403, '{"error":{"code":"Not A Code"}}'], [403, '{"error":{"code":7}}'], [404, '{"error":"x"}'], [302, '']] as const) {
      expect(await createApi(fake(status, text)).deny('a'), `${status} ${text}`).toEqual({ kind: 'unavailable' });
    }
    const down = (async () => {
      throw new TypeError('network');
    }) as unknown as typeof fetch;
    expect(await createApi(down).grants()).toEqual({ kind: 'unavailable' });
    const cut = (async () => ({ status: 200, text: async () => { throw new Error('cut'); } })) as unknown as typeof fetch;
    expect(await createApi(cut).grants()).toEqual({ kind: 'unavailable' });
  });
});

describe('codeOf', () => {
  it('reads a code of the shape the server writes, and nothing that only looks like one', () => {
    expect(codeOf('{"error":{"code":"grant_wrong_state"}}')).toBe('grant_wrong_state');
    for (const text of ['', '[]', 'null', '{"error":null}', '{"error":{"code":"A"}}', '{"error":{"code":"a-b"}}', `{"error":{"code":"${'a'.repeat(65)}"}}`, '{"code":"x"}']) expect(codeOf(text), text).toBeNull();
  });
});
