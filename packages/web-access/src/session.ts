// Who the page is signed in as: `GET /v1/session` (ADR-0022, slice 11b) read into one of three answers. The page asks once, before
// it opens anything, so that the editor's actor is the person's and not a name the build chose.
//
// A 401 is "signed out" and nothing else is: an outage (a 503, a network failure, a body that is not the server's) is
// "unavailable", which the server's rule of failing closed keeps from looking like a refused sign-in. Nothing the server said is
// kept beyond the three fields of the session, and a body that has another shape is not the server's.

import type { SessionInfo } from '@meldframe/protocol';

export type SessionState = { state: 'signedIn'; info: SessionInfo } | { state: 'signedOut' } | { state: 'unavailable' };

export const SESSION_PATH = '/v1/session';
export const LOGIN_PATH = '/v1/auth/login';
export const LOGOUT_PATH = '/v1/session/logout';

const TIERS = ['read', 'change', 'delete'];
const NAME = /^[A-Za-z0-9_.:-]{1,128}$/;

/** The session a 200 body stands for, or null when it is not exactly `{workspace, actor, tiers}` of plain names and known tiers. */
export function readInfo(text: string): SessionInfo | null {
  let body: unknown;
  try {
    body = JSON.parse(text);
  } catch {
    return null;
  }
  if (typeof body !== 'object' || body === null || Array.isArray(body)) return null;
  const o = body as Record<string, unknown>;
  const { workspace, actor, tiers } = o;
  if (Object.keys(o).length !== 3 || typeof workspace !== 'string' || typeof actor !== 'string' || !Array.isArray(tiers)) return null;
  if (!NAME.test(workspace) || !NAME.test(actor)) return null;
  if (!tiers.every((t): t is string => typeof t === 'string' && TIERS.includes(t)) || new Set(tiers).size !== tiers.length) return null;
  return { workspace, actor, tiers: TIERS.filter((t) => tiers.includes(t)) };
}

/** Ask the server who this page is signed in as. Never throws. */
export async function readSession(get: typeof fetch): Promise<SessionState> {
  try {
    const res = await get(SESSION_PATH, { headers: { accept: 'application/json' }, cache: 'no-store' });
    if (res.status === 401) return { state: 'signedOut' };
    if (res.status !== 200) return { state: 'unavailable' };
    const info = readInfo(await res.text());
    return info ? { state: 'signedIn', info } : { state: 'unavailable' };
  } catch {
    return { state: 'unavailable' };
  }
}

/** Where the sign-in starts, with the page to come back to: its path and query without the `login_error` of an earlier try. */
export function signInUrl(location: { pathname: string; search: string }): string {
  // The other parts are kept as written (a bare `?layout` stays `?layout`).
  const rest = location.search.replace(/^\?/, '').split('&').filter((p) => p !== '' && p !== 'login_error' && !p.startsWith('login_error=')).join('&');
  return `${LOGIN_PATH}?return_to=${encodeURIComponent(location.pathname + (rest ? `?${rest}` : ''))}`;
}

/** The `login_error` of the address, when the server sent the person back with one. */
export function loginError(search: string): string | null {
  return new URLSearchParams(search).get('login_error');
}

/**
 * Whether this session is a person's. A development token is an agent, and the screens of this package are a person's (the
 * server answers `person_required` to anything else), so they are drawn for a person only.
 */
export const isPerson = (info: SessionInfo): boolean => info.actor.startsWith('person:');
