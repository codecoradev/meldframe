// The calls of the two screens, with `fetch` handed in. Every call is to the page's own origin with its cookie (the browser sends
// it and adds the `Origin` the server's rule reads), nothing carries a token, and a call never throws: it answers one of four
// things. A 401 is "signed out" whatever the path; an answer with a code of the server is a refusal that says that code and
// nothing else of what the server wrote; anything else (a network failure, a body that is not the server's) is "unavailable".

import type { ApprovalDecision, Tier } from './rules';

export type Reply =
  | { kind: 'ok'; text: string }
  | { kind: 'signedOut' }
  | { kind: 'refused'; code: string }
  | { kind: 'unavailable' };

export const GRANTS_PATH = '/v1/grants';
export const APPROVALS_PATH = '/v1/approvals';
export const LOGOUT_PATH = '/v1/session/logout';
const CODE = /^[a-z][a-z_]{0,63}$/;

/** The code of an error body `{"error": {"code": ...}}`, or null when it is not that. */
export function codeOf(text: string): string | null {
  try {
    const body: unknown = JSON.parse(text);
    const error = typeof body === 'object' && body !== null ? (body as { error?: unknown }).error : undefined;
    const code = typeof error === 'object' && error !== null ? (error as { code?: unknown }).code : undefined;
    return typeof code === 'string' && CODE.test(code) ? code : null;
  } catch {
    return null;
  }
}

export interface Api {
  grants(): Promise<Reply>;
  approvals(): Promise<Reply>;
  approve(id: string, cap: readonly Tier[]): Promise<Reply>;
  allowAgain(id: string, cap: readonly Tier[]): Promise<Reply>;
  deny(id: string): Promise<Reply>;
  revoke(id: string): Promise<Reply>;
  retryRevoke(id: string): Promise<Reply>;
  decide(id: string, decision: ApprovalDecision): Promise<Reply>;
  signOut(): Promise<Reply>;
}

export function createApi(get: typeof fetch): Api {
  async function call(method: string, path: string, body?: unknown): Promise<Reply> {
    try {
      const res = await get(path, {
        method,
        cache: 'no-store',
        // Every write says it is JSON, with a body or not: the dev proxy of the page refuses a write that does not, and the server
        // reads a body only where it takes one.
        headers: method === 'GET' ? { accept: 'application/json' } : { accept: 'application/json', 'content-type': 'application/json' },
        body: body === undefined ? undefined : JSON.stringify(body),
      });
      if (res.status === 401) return { kind: 'signedOut' };
      const text = await res.text();
      if (res.status === 200 || res.status === 204) return { kind: 'ok', text };
      const code = codeOf(text);
      return code ? { kind: 'refused', code } : { kind: 'unavailable' };
    } catch {
      return { kind: 'unavailable' };
    }
  }
  const grant = (id: string, action: string) => `${GRANTS_PATH}/${encodeURIComponent(id)}${action}`;
  return {
    grants: () => call('GET', GRANTS_PATH),
    approvals: () => call('GET', APPROVALS_PATH),
    approve: (id, cap) => call('POST', grant(id, '/approve'), { cap }),
    allowAgain: (id, cap) => call('POST', grant(id, '/allow-again'), { cap }),
    deny: (id) => call('POST', grant(id, '/deny')),
    revoke: (id) => call('DELETE', grant(id, '')),
    retryRevoke: (id) => call('POST', grant(id, '/retry-revoke')),
    decide: (id, decision) => call('POST', `${APPROVALS_PATH}/${encodeURIComponent(id)}/decision`, { decision }),
    signOut: () => call('POST', LOGOUT_PATH, { all: false }),
  };
}
