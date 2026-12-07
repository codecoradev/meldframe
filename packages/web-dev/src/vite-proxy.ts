import type { IncomingMessage } from 'node:http';
import type { AddressInfo } from 'node:net';
import type { Duplex } from 'node:stream';
import type { Plugin, PreviewServer, ViteDevServer } from 'vite';
import { REFUSED_URL, applyAuth, devSession, guardRequest, isProxied, resolveProxy, type GuardOptions } from './proxy-guard';

// Development only. The browser never holds a token: this server-side proxy adds the dev token to the
// REST calls and the live socket (a browser WebSocket cannot set a header). Set these in the
// environment, never in a committed file: MELDFRAME_WEB_TOKEN (a token of MELDFRAME_DEV_TOKENS; `just web`
// reads it from .dev-token) and MELDFRAME_SERVER (loopback unless MELDFRAME_WEB_ALLOW_REMOTE=1). The proxy
// answers only to the dev page on its own loopback address (see proxy-guard.ts), so `vite --host`
// does not hand the token to the network. With MELDFRAME_WEB_SIGNIN=1 (ADR-0022, slice 19b) there is no token: the browser's
// own cookies and the server's `Set-Cookie` pass through unchanged, and the server's MELDFRAME_PUBLIC_ORIGIN is this
// page's origin. A development token is not a cookie, so the server cannot say who it is: in the token mode this plugin
// answers `GET /v1/session` itself, with the actor of MELDFRAME_WEB_ACTOR (default `agent:dev`) and the workspace of
// MELDFRAME_WEB_WORKSPACE (default `ws_dev`), in the shape of the server's own answer.

const describe = (req: IncomingMessage, upgrade: boolean) => ({
  method: req.method,
  host: req.headers.host,
  origin: req.headers.origin,
  contentType: req.headers['content-type'],
  upgrade,
  secFetchSite: req.headers['sec-fetch-site'] as string | undefined,
  secFetchMode: req.headers['sec-fetch-mode'] as string | undefined,
  url: req.url,
});

/** Runs before the proxy, for HTTP and for WebSocket upgrades of `/v1`. */
function guard(opts: GuardOptions, session: string | undefined): Plugin {
  const install = (server: ViteDevServer | PreviewServer) => {
    const port = () => (server.httpServer?.address() as AddressInfo | null)?.port ?? 0;
    server.middlewares.use((req, res, next) => {
      if (!isProxied(req.url)) return next();
      const refused = guardRequest(describe(req, false), port(), opts);
      if (refused) {
        res.statusCode = refused.status;
        return void res.end(refused.reason);
      }
      if (session === undefined || req.method !== 'GET' || req.url?.split('?')[0] !== '/v1/session') return next();
      res.setHeader('content-type', 'application/json');
      res.setHeader('cache-control', 'no-store');
      res.end(session);
    });
    server.httpServer?.prependListener('upgrade', (req: IncomingMessage, socket: Duplex) => {
      if (isProxied(req.url) && guardRequest(describe(req, true), port(), opts)) {
        // Vite's own upgrade listener runs next and would connect upstream with the token: hide the url from it.
        req.url = REFUSED_URL;
        socket.destroy();
      }
    });
  };
  return { name: 'meldframe-proxy-guard', configureServer: install, configurePreviewServer: install };
}

type ProxyReq = { setHeader(k: string, v: string): void; removeHeader(k: string): void };

/**
 * The plugin and the `server.proxy` / `preview.proxy` table for the environment `env`, and what the environment resolved to
 * (`error` and `warning` are for a running server to throw and print; `vite build` and the tests do not need them).
 */
export function devProxy(env: Record<string, string | undefined>) {
  const resolved = resolveProxy(env);
  const { target, token, signIn } = resolved;
  const route = {
    target,
    ws: true,
    // A remote upstream (opt-in) must see its own Host, not the dev page's.
    changeOrigin: resolved.changeOrigin,
    configure(p: { on(event: string, fn: (req: ProxyReq) => void): void }) {
      const add = (req: ProxyReq) => applyAuth(req, token);
      p.on('proxyReq', add);
      p.on('proxyReqWs', add);
    },
  };
  // `/captures` is the editor's PNG upload for a capture request of an agent (it needs the same login).
  const proxy = { '/v1': route, '^/captures(/|$)': route };
  return { resolved, plugin: guard({ signIn }, signIn ? undefined : devSession(env)), proxy };
}
