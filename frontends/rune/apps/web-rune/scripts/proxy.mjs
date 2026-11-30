// The dev proxy of the Rune web app (E8.4.2): serves the static build on one port and forwards
// `/v1/*` to the development server of `just dev`, adding the development token to what it
// forwards (the browser cannot set a header on a WebSocket, so the page stays same-origin and the
// token never reaches it). The machinery is `proxy-lib.mjs`; this entry reads the arguments and
// the token of `.dev-token` (`MELDFRAME_TOKEN` wins) and starts it.
//
//   node apps/web-rune/scripts/proxy.mjs [--dir DIR] [--port N] [--server URL] [--token FILE]
import { readFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { start } from './proxy-lib.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
const dir = arg('--dir', join(here, '..', '.web'));
const port = Number(arg('--port', 8091));
const server = arg('--server', process.env.MELDFRAME_SERVER ?? 'http://127.0.0.1:8080');
const tokenFile = arg('--token', process.env.MELDFRAME_TOKEN_FILE ?? join(here, '..', '..', '..', '..', '.dev-token'));

let token = process.env.MELDFRAME_TOKEN ?? '';
if (!token) {
    try {
        token = (await readFile(tokenFile, 'utf8')).trim();
    } catch {
        console.error(`proxy.mjs: no token at ${tokenFile} (start the dev server with \`just dev\` first)`);
        process.exit(1);
    }
}
if (token.length < 16) {
    console.error('proxy.mjs: the development token is shorter than the server accepts');
    process.exit(1);
}

const app = await start({ dir, port, server, token });
console.log(`Rune web app (live): http://127.0.0.1:${app.address().port}/  (static ${dir}, /v1 to ${server})`);
