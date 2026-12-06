// The dev proxy adds the dev token to every `/v1` call, so it must serve the dev page and nobody else: a
// page on another origin (or a rebinding host name) must not be able to use it. Pure, so it is tested.

export interface Req {
  method?: string;
  host?: string;
  origin?: string;
  contentType?: string;
  /** The request path, to tell the capture upload from the rest. */
  url?: string;
  /** A WebSocket upgrade. */
  upgrade?: boolean;
  /** The `Sec-Fetch-Site` header, when the browser sent one. */
  secFetchSite?: string;
  /** The `Sec-Fetch-Mode` header, when the browser sent one (`navigate` for a page load, a redirect included). */
  secFetchMode?: string;
}

/** The sign-in mode (ADR-0022, slice 19b): the proxy adds no token and the browser's own cookies are the credential. */
export interface GuardOptions {
  signIn?: boolean;
}

/** Where the provider sends the browser back to, and where it posts a logout token (the server's routes, ADR-0022). */
export const CALLBACK_PATH = '/v1/auth/callback';
export const BACKCHANNEL_PATH = '/v1/auth/backchannel-logout';
const pathOf = (url: string | undefined): string => (url ?? '').split('?')[0]!;

const LOOPBACK = new Set(['localhost', '127.0.0.1', '[::1]']);

function parseHost(h: string): { name: string; port: string } | null {
  const m = /^(\[[^\]]+\]|[^:]+)(?::(\d+))?$/.exec(h);
  return m ? { name: m[1]!.toLowerCase(), port: m[2] ?? '' } : null;
}

/**
 * The two requests of the sign-in mode that do not come from the page itself and are let through on their own rule (the
 * Host rule above them still holds): the browser coming back from the provider (a top-level navigation, which carries a
 * cross-site `Sec-Fetch-Site` after a redirect from another origin), and the provider's own post of a logout token (no
 * browser headers at all; the signed token is its credential and the server judges it).
 */
function signInPass(r: Req): boolean {
  const path = pathOf(r.url);
  if (r.upgrade) return false;
  if (r.method === 'GET' && path === CALLBACK_PATH) return r.secFetchMode === undefined || r.secFetchMode === 'navigate';
  const form = (r.contentType ?? '').toLowerCase().startsWith('application/x-www-form-urlencoded');
  return r.method === 'POST' && path === BACKCHANNEL_PATH && form && r.origin === undefined && r.secFetchSite === undefined;
}

/** null to let the request through, else the status and reason to answer with. */
export function guardRequest(r: Req, port: number, opts: GuardOptions = {}): { status: number; reason: string } | null {
  const host = r.host ? parseHost(r.host) : null;
  if (!host || !LOOPBACK.has(host.name) || host.port !== String(port)) {
    return { status: 403, reason: 'the dev proxy answers only to its own loopback address' };
  }
  if (opts.signIn && signInPass(r)) return null;
  // A browser says where a request comes from; only the page itself (same-origin) or the user typing the address
  // (none) may use the proxy, whether or not an Origin header came with it.
  if (r.secFetchSite !== undefined && r.secFetchSite !== 'same-origin' && r.secFetchSite !== 'none') {
    return { status: 403, reason: 'the request does not come from the dev page' };
  }
  if (r.origin !== undefined) {
    if (r.origin !== `http://${r.host}`) return { status: 403, reason: 'the origin is not the dev page' };
  } else if (r.upgrade) {
    return { status: 403, reason: 'a WebSocket needs the dev page as its origin' };
  }
  const reads = r.method === undefined || r.method === 'GET' || r.method === 'HEAD';
  const type = (r.contentType ?? '').toLowerCase();
  // The capture upload is a PNG (a cross-site form cannot send that type; the checks above still apply to it).
  const png = type.startsWith('image/png') && /^\/captures(\/|$)/.test(r.url ?? '');
  if (!reads && !png && !type.startsWith('application/json')) {
    return { status: 415, reason: 'writes must be application/json' };
  }
  return null;
}

/** The server the proxy forwards to, with the token: loopback only, unless MELDFRAME_WEB_ALLOW_REMOTE=1. */
export function checkTarget(target: string, allowRemote: string | undefined, sends = 'the dev token'): { error?: string; warning?: string } {
  let url: URL;
  try {
    url = new URL(target);
  } catch {
    return { error: `MELDFRAME_SERVER is not a URL: ${target}` };
  }
  if (LOOPBACK.has(url.hostname)) return {};
  if (allowRemote !== '1') {
    return { error: `MELDFRAME_SERVER ${url.host} is not on this machine; the proxy would send ${sends} there. Set MELDFRAME_WEB_ALLOW_REMOTE=1 to allow it.` };
  }
  return { warning: `the dev proxy sends ${sends} to ${url.host}, which is not on this machine` };
}

/** The prefix test of the proxy (Vite proxies every url that starts with the context); the guard uses the same one. */
export const PROXY_PREFIX = '/v1';
/** The editor's capture upload goes to `POST /captures/{id}` on the server, outside `/v1`. */
export const CAPTURE_PREFIX = '/captures';
export const isProxied = (url: string | undefined): boolean =>
  url !== undefined && (url.startsWith(PROXY_PREFIX) || url.startsWith(CAPTURE_PREFIX + '/') || url === CAPTURE_PREFIX);

/** What a refused upgrade's url is rewritten to, so the proxy's own upgrade listener does not connect upstream. */
export const REFUSED_URL = '/__refused';

/** An error for a token that cannot be a header value (never includes the token), else undefined. */
export function checkToken(token: string | undefined): string | undefined {
  if (token === undefined || /^[\x21-\x7e]+$/.test(token)) return undefined;
  return 'MELDFRAME_WEB_TOKEN holds a character that is not allowed in a header value (a line break, a space or a non-ASCII character); check the token';
}

interface AuthTarget {
  setHeader(k: string, v: string): void;
  removeHeader(k: string): void;
}

/** The proxy owns the Authorization header: the dev token when there is one, else none (never the browser's own; in the sign-in mode there is never one). */
export function applyAuth(req: AuthTarget, token: string | undefined): void {
  if (token) req.setHeader('authorization', `Bearer ${token}`);
  else req.removeHeader('authorization');
}

export const DEFAULT_TARGET = 'http://127.0.0.1:8080';

/** What `GET /v1/session` answers in the token mode, where the server cannot (a development token is no cookie): the shape of `SessionInfo`. */
export function devSession(env: Record<string, string | undefined>): string {
  const actor = env.MELDFRAME_WEB_ACTOR?.trim() || 'agent:dev';
  const workspace = env.MELDFRAME_WEB_WORKSPACE?.trim() || 'ws_dev';
  return JSON.stringify({ workspace, actor, tiers: ['read', 'change', 'delete'] });
}

/** What the dev proxy runs with, from the environment. An empty variable counts as unset. */
export function resolveProxy(env: Record<string, string | undefined>): {
  target: string;
  token: string | undefined;
  /** MELDFRAME_WEB_SIGNIN=1: no token, the browser's cookies pass through (ADR-0022, slice 19b). */
  signIn: boolean;
  changeOrigin: boolean;
  error?: string;
  warning?: string;
} {
  const target = env.MELDFRAME_SERVER?.trim() || DEFAULT_TARGET;
  const mode = env.MELDFRAME_WEB_SIGNIN?.trim() ?? '';
  const signIn = mode === '1';
  // The token of a development server is never sent in the sign-in mode: a person's cookie is the credential there.
  const token = signIn ? undefined : env.MELDFRAME_WEB_TOKEN || undefined;
  const checked = checkTarget(target, env.MELDFRAME_WEB_ALLOW_REMOTE, signIn ? "the browser's sign-in cookie" : undefined);
  const modeError = mode !== '' && mode !== '0' && mode !== '1' ? 'MELDFRAME_WEB_SIGNIN must be 1 (sign in with a person) or unset' : undefined;
  const ignored = signIn && env.MELDFRAME_WEB_TOKEN ? 'MELDFRAME_WEB_TOKEN is set and ignored: in the sign-in mode the proxy sends no token' : undefined;
  let remote = false;
  try {
    remote = !LOOPBACK.has(new URL(target).hostname);
  } catch {
    // checkTarget already reports it.
  }
  return { target, token, signIn, changeOrigin: remote, error: modeError ?? checked.error ?? checkToken(token), warning: checked.warning ?? ignored };
}
