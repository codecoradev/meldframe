// A TCP relay in front of a server, for the checks that lose answers and cut connections (live-e2e.mjs). `mode`:
//  - 'pass': everything goes through;
//  - 'swallow': the server gets what the client sends and nothing comes back, and when the server closes, the client's side closes
//    (a server that applied an op and died before it answered);
//  - 'hold': the same, but the client's side stays open and silent until `cut()`;
//  - 'drop': a connection is closed as soon as it is made, and what an open one sends goes nowhere (a server that is gone);
//  - 'refuse': a new connection is closed as soon as it is made, while the open ones go on (the live socket is fine and every
//    request fails).
// `cut()` closes every connection that is open. Resolves to the relay: `{ mode, port, server, cut }`.
import { connect, createServer } from 'node:net';

export function relayTo(target) {
    const open = new Set();
    const relay = { mode: 'pass', cut: () => open.forEach((c) => c.destroy()) };
    relay.server = createServer((client) => {
        if (relay.mode === 'drop' || relay.mode === 'refuse') return void client.destroy();
        const server = connect(target, '127.0.0.1');
        open.add(client).add(server);
        const forget = () => [client, server].forEach((c) => (c.destroy(), open.delete(c)));
        client.on('data', (d) => relay.mode !== 'drop' && server.write(d));
        server.on('data', (d) => (relay.mode === 'pass' || relay.mode === 'refuse') && client.write(d));
        client.on('error', forget).on('close', forget);
        server.on('error', () => relay.mode !== 'hold' && forget()).on('close', () => relay.mode !== 'hold' && forget());
    });
    return new Promise((resolve) => relay.server.listen(0, '127.0.0.1', () => resolve(Object.assign(relay, { port: relay.server.address().port }))));
}
