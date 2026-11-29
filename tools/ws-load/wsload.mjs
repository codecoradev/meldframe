// Load generator for the meldframe live sockets. Node 22, no dependencies: a hand-written WebSocket client over
// `net` so that each connection can bind its own loopback source address (127.0.x.y), which the server's
// per-client cap (32 connections per address) needs.
//
//   node wsload.mjs <scenario> --port P --pid SERVERPID [options]
// scenarios: idle | fanout | slow | storm | limits   (see the options at the top of each function)
import net from 'node:net';
import fs from 'node:fs';
import crypto from 'node:crypto';
import http from 'node:http';

const argv = process.argv.slice(2);
const scenario = argv[0];
const opt = (k, d) => { const i = argv.indexOf('--' + k); return i < 0 ? d : (isNaN(+argv[i + 1]) ? argv[i + 1] : +argv[i + 1]); };
const PORT = opt('port', 18080), PID = opt('pid', 0);
// The tokens are derived from a secret that server.sh makes at random for each machine (WSLOAD_SECRET, or the file
// $DIR/secret that `server.sh start` writes with mode 600), so no token is written in the source.
const SECRET = process.env.WSLOAD_SECRET ?? (() => {
  try { return fs.readFileSync(`${process.env.DIR || '/tmp/ws-load'}/secret`, 'utf8').trim(); }
  catch { throw new Error('no secret: run ./server.sh start first, or set WSLOAD_SECRET'); }
})();
const derive = (name) => crypto.createHash('sha256').update(`${SECRET}-${name}`).digest('hex').slice(0, 32);
const writerToken = (w) => `w${w}-${derive(`writer-${w}`)}`;
// 4 workspaces (ws_meas0..3, 32 open files each at most) x 12 tokens (one actor each).
const tokenFor = (ws, k) => `t${ws}x${k % 12}-${derive(`token-${ws}-${k % 12}`)}`;
const SINGLE = opt('single', 0);
const placeDefault = (files) => (i) => { const j = i % files; return { file: `meas_f${j}`, ws: j % 4, k: SINGLE ? 0 : Math.floor(i / files) + j }; };
const now = () => performance.now();
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
// 30 connections per source address stays under the cap of 32; `base` keeps scenarios apart.
const srcIp = (i, base = 1) => `127.0.${base}.${1 + Math.floor(i / 30)}`;

// ---- /proc sampling of the server ----
const CLK = 100; // USER_HZ
function proc() {
  if (!PID) return {};
  const st = fs.readFileSync(`/proc/${PID}/status`, 'utf8');
  const kb = (k) => +(st.match(new RegExp(`^${k}:\\s+(\\d+)`, 'm')) || [0, 0])[1];
  const stat = fs.readFileSync(`/proc/${PID}/stat`, 'utf8').split(') ')[1].split(' ');
  const cpu = (+stat[11] + +stat[12]) / CLK; // utime+stime seconds
  let fds = 0; try { fds = fs.readdirSync(`/proc/${PID}/fd`).length; } catch {}
  return { rssKB: kb('VmRSS'), hwmKB: kb('VmHWM'), threads: kb('Threads'), fds, cpuS: cpu, t: now() / 1000 };
}
function sysCpu() { const l = fs.readFileSync('/proc/stat', 'utf8').split('\n')[0].split(/\s+/).slice(1).map(Number); const idle = l[3] + l[4]; const tot = l.reduce((a, b) => a + b, 0); return { idle, tot }; }
const pct = (a, p) => { if (!a.length) return null; const s = [...a].sort((x, y) => x - y); return +s[Math.min(s.length - 1, Math.floor(p / 100 * s.length))].toFixed(2); };

// ---- minimal WebSocket client ----
class Ws {
  constructor(sock) { this.sock = sock; this.buf = Buffer.alloc(0); this.closeCode = null; this.onText = () => {}; this.onClose = () => {}; this.dead = false; this.bytesIn = 0;
    sock.on('data', (d) => { this.bytesIn += d.length; this.buf = this.buf.length ? Buffer.concat([this.buf, d]) : d; this.parse(); });
    const fin = () => { if (!this.dead) { this.dead = true; this.onClose(this.closeCode); } };
    sock.on('close', fin); sock.on('error', () => { this.errored = true; });
  }
  parse() {
    for (;;) {
      const b = this.buf; if (b.length < 2) return;
      const op = b[0] & 15; let len = b[1] & 127, off = 2;
      if (len === 126) { if (b.length < 4) return; len = b.readUInt16BE(2); off = 4; }
      else if (len === 127) { if (b.length < 10) return; len = Number(b.readBigUInt64BE(2)); off = 10; }
      if (b.length < off + len) return;
      const payload = b.subarray(off, off + len); this.buf = b.subarray(off + len);
      if (op === 1) this.onText(payload.toString('utf8'));
      else if (op === 8) { this.closeCode = payload.length >= 2 ? payload.readUInt16BE(0) : 1005; this.closeReason = payload.subarray(2).toString(); }
      else if (op === 9) this.frame(10, payload);
    }
  }
  frame(op, payload) {
    const mask = crypto.randomBytes(4); const n = payload.length;
    const head = n < 126 ? Buffer.from([0x80 | op, 0x80 | n]) : Buffer.from([0x80 | op, 0x80 | 126, n >> 8, n & 255]);
    const body = Buffer.from(payload); for (let i = 0; i < n; i++) body[i] ^= mask[i & 3];
    this.sock.write(Buffer.concat([head, mask, body]));
  }
  send(text) { if (!this.dead) this.frame(1, Buffer.from(text)); }
  ping() { this.send('{"type":"ping"}'); }
  close() { try { this.frame(8, Buffer.from([0x03, 0xe8])); } catch {} setTimeout(() => this.sock.destroy(), 200); }
  pause() { this.sock.pause(); }
}

// Open a live socket. Resolves {ok, status, ws, ms} or {ok:false, status, body, ms, error}.
function openWs({ ip, file, tok, after = 0, timeoutMs = 20000, port = PORT }) {
  return new Promise((resolve) => {
    const t0 = now(); let done = false;
    const fin = (r) => { if (!done) { done = true; clearTimeout(tm); r.ms = now() - t0; resolve(r); } };
    const sock = net.connect({ host: '127.0.0.1', port, localAddress: ip });
    const tm = setTimeout(() => { sock.destroy(); fin({ ok: false, status: 0, error: 'timeout' }); }, timeoutMs);
    sock.setNoDelay(true);
    sock.on('error', (e) => fin({ ok: false, status: 0, error: e.code || String(e) }));
    sock.on('close', () => fin({ ok: false, status: 0, error: 'closed-before-response' }));
    sock.on('connect', () => {
      sock.write(`GET /v1/live/${file}?after=${after} HTTP/1.1\r\nHost: 127.0.0.1:${port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: ${crypto.randomBytes(16).toString('base64')}\r\nSec-WebSocket-Version: 13\r\nAuthorization: Bearer ${tok}\r\n\r\n`);
    });
    let head = Buffer.alloc(0);
    const onData = (d) => {
      head = Buffer.concat([head, d]); const i = head.indexOf('\r\n\r\n'); if (i < 0) return;
      sock.off('data', onData);
      const text = head.subarray(0, i).toString(); const status = +text.split(' ')[1];
      if (status !== 101) { setTimeout(() => { fin({ ok: false, status, body: head.subarray(i + 4).toString().slice(0, 300) }); sock.destroy(); }, 50); return; }
      sock.removeAllListeners('close'); sock.removeAllListeners('error');
      const ws = new Ws(sock);
      const rest = head.subarray(i + 4); if (rest.length) { ws.buf = rest; ws.bytesIn += rest.length; setImmediate(() => ws.parse()); }
      fin({ ok: true, status, ws });
    };
    sock.on('data', onData);
  });
}

// REST writer: POST apply_commands with keep-alive agents bound to a source address.
function makeWriter(ip, tok, file) {
  const agent = new http.Agent({ keepAlive: true, localAddress: ip, maxSockets: 4 });
  return (key, command) => new Promise((resolve) => {
    const body = JSON.stringify({ ops: [{ key, command, deps: [] }] });
    const t = now();
    const req = http.request({ host: '127.0.0.1', port: PORT, path: `/v1/files/${file}/tools/apply_commands`, method: 'POST', agent,
      headers: { 'content-type': 'application/json', authorization: `Bearer ${tok}`, 'content-length': Buffer.byteLength(body) } }, (res) => {
      let s = ''; res.on('data', (d) => (s += d)); res.on('end', () => resolve({ status: res.statusCode, body: s.slice(0, 200), ms: now() - t }));
    });
    req.on('error', (e) => resolve({ status: 0, body: String(e.code || e), ms: now() - t }));
    req.end(body);
  });
}
const addNode = (id, extra = {}) => ({ type: 'addNode', node: { id, type: 'rect', name: id, w: 10, h: 10, x: 0, y: 0, ...extra } });
const moveNode = (id, x) => ({ type: 'updateNode', id, patch: { x } });

// Connect `n` subscribers spread over `files` files; returns {conns, fails}. `jitter` ms random delay before each starts.
async function connectMany(n, files, { jitter = 0, pace = opt('pace', 10), ipBase = 1, place = placeDefault(files), pingMs = 15000, onEvent, timeoutMs = 30000 } = {}) {
  const conns = [], fails = [], times = [];
  const t0 = now();
  await Promise.all(Array.from({ length: n }, async (_, i) => {
    if (jitter) await sleep(Math.random() * jitter); else if (pace) await sleep(i * pace);
    const { file, ws: wsx, k } = place(i);
    const r = await openWs({ ip: srcIp(i, ipBase), file, tok: tokenFor(wsx, k ?? i), timeoutMs });
    if (!r.ok) { fails.push({ i, status: r.status, error: r.error, body: r.body, ms: Math.round(r.ms) }); return; }
    times.push(r.ms);
    const ws = r.ws; ws.i = i; ws.file = file;
    ws.msgs = 0; ws.hb = 0; ws.subscribed = false;
    ws.onText = (t) => {
      ws.msgs++;
      if (t.includes('"type":"heartbeat"')) ws.hb++;
      else if (t.includes('"type":"subscribed"')) ws.subscribed = true;
      else if (onEvent) onEvent(ws, t);
    };
    ws.onClose = (code) => { ws.closedAt = now(); ws.closeCodeSeen = code; };
    ws.timer = setInterval(() => ws.ping(), pingMs + (i % 7) * 100);
    conns.push(ws);
  }));
  return { conns, fails, times, allMs: now() - t0 };
}
const closeAll = (conns) => conns.forEach((c) => { clearInterval(c.timer); c.close(); });
const summary = (conns) => ({ open: conns.filter((c) => !c.dead).length, subscribed: conns.filter((c) => c.subscribed).length, dead: conns.filter((c) => c.dead).length });

async function sampler(ms, every = 5000, extra = () => ({})) {
  const out = []; const a = proc(), s0 = sysCpu(); const c0 = process.cpuUsage(); const t0 = now();
  const end = t0 + ms;
  while (now() < end) { await sleep(Math.min(every, end - now())); out.push({ ...proc(), ...extra() }); }
  const b = proc(), s1 = sysCpu(), c1 = process.cpuUsage(); const wall = (now() - t0) / 1000;
  return {
    samples: out, wallS: +wall.toFixed(1),
    serverCpuPctOfOneCore: +(((b.cpuS - a.cpuS) / wall) * 100).toFixed(2),
    clientCpuPctOfOneCore: +((((c1.user - c0.user) + (c1.system - c0.system)) / 1e6 / wall) * 100).toFixed(2),
    machineBusyPct: +((1 - (s1.idle - s0.idle) / (s1.tot - s0.tot)) * 100).toFixed(1),
    startRssKB: a.rssKB, endRssKB: b.rssKB, hwmKB: b.hwmKB, threads: b.threads, fds: b.fds,
  };
}

// ============ scenarios ============
// idle: --n N --files F --window S : N subscribers over F files, pinging every 15 s, sampled for S seconds.
async function idle() {
  const n = opt('n', 50), files = opt('files', 1), win = opt('window', 60);
  const base = proc();
  const r = await connectMany(n, files, { ipBase: 1 });
  await sleep(3000); // let startup work settle
  const afterConnect = proc();
  const s = await sampler(win * 1000, 10000, () => ({ ...summary(r.conns) }));
  const last = s.samples[s.samples.length - 1] || {};
  const res = { scenario: 'idle', n, files, connected: r.conns.length, failed: r.fails.length, failSample: r.fails.slice(0, 3), connectAllMs: Math.round(r.allMs),
    connectP50: pct(r.times, 50), connectP99: pct(r.times, 99), serverBefore: base, afterConnect, window: s, final: summary(r.conns),
    heartbeatsPerConn: +(r.conns.reduce((a, c) => a + c.hb, 0) / Math.max(1, r.conns.length)).toFixed(2), bytesInPerConn: Math.round(r.conns.reduce((a, c) => a + c.bytesIn, 0) / Math.max(1, r.conns.length)) };
  closeAll(r.conns); console.log(JSON.stringify(res)); process.exit(0);
}

// fanout: --n N --rate R --dur S : N subscribers on one file, writers send R ops/s (split over W identities).
async function fanout() {
  const n = opt('n', 10), rate = opt('rate', 20), dur = opt('dur', 60), writers = opt('writers', Math.ceil(rate / 25)), file = 'meas_fan';
  const sent = new Map(); // key -> t send
  const delays = []; let recv = 0, resyncs = 0, dup = 0;
  const seen = new Set();
  const r = await connectMany(n, 1, { place: (i) => ({ file, ws: 0, k: SINGLE ? 0 : i }), ipBase: 2, onEvent: (ws, t) => {
    const tr = now();
    if (t.includes('"type":"event"')) { const m = t.match(/"key":"([^"]+)"/); if (m && sent.has(m[1])) { const id = ws.i + m[1]; if (seen.has(id)) dup++; seen.add(id); delays.push(tr - sent.get(m[1])); recv++; } }
    else if (t.includes('"type":"resync"')) resyncs++;
  } });
  // writer identities: tokens 100.., addresses 127.0.50.x, each its own actor
  const ws = Array.from({ length: writers }, (_, w) => ({ send: makeWriter(`127.0.50.${1 + w}`, writerToken(w), file), w }));
  // writers use the tokens writerToken(w): the server is started with those too.
  const first = await ws[0].send('setup', addNode('target'));
  if (first.status !== 200) { console.log(JSON.stringify({ error: 'setup failed', first })); process.exit(1); }
  await sleep(1500); sent.clear(); delays.length = 0; recv = 0; seen.clear();
  const before = proc(); let k = 0; const results = { ok: 0, bad: 0, badSample: [], ackMs: [] };
  const sp = sampler(dur * 1000, 10000, () => ({ ...summary(r.conns), recv }));
  const t0 = now(); const period = 1000 / rate;
  let i = 0;
  while (now() - t0 < dur * 1000) {
    const due = t0 + i * period; const wait = due - now(); if (wait > 0) await sleep(wait);
    const key = `w${i}`; const w = ws[i % writers]; i++;
    sent.set(key, now());
    w.send(key + '', moveNode('target', i)).then((x) => { x.status === 200 ? results.ok++ : (results.bad++, results.badSample.length < 3 && results.badSample.push(x)); results.ackMs.push(x.ms); });
  }
  const s = await sp; await sleep(1500);
  const res = { scenario: 'fanout', n, rate, achievedRate: +(results.ok / (( now() - t0) / 1000 - 1.5)).toFixed(1), writers, dur, connected: r.conns.length, failed: r.fails.length, opsSent: i, opsAccepted: results.ok, opsRefused: results.bad, refusedSample: results.badSample,
    expectedDeliveries: results.ok * r.conns.length, delivered: recv, dup, resyncs, over20ms: +(delays.filter((x) => x > 20).length / Math.max(1, delays.length) * 100).toFixed(2), over100ms: +(delays.filter((x) => x > 100).length / Math.max(1, delays.length) * 100).toFixed(2), delayMs: { p50: pct(delays, 50), p90: pct(delays, 90), p99: pct(delays, 99), max: pct(delays, 100) }, ackMs: { p50: pct(results.ackMs, 50), p99: pct(results.ackMs, 99) },
    serverBefore: before, window: s, final: summary(r.conns) };
  closeAll(r.conns); console.log(JSON.stringify(res)); process.exit(0);
}

// slow: --n N (others reading) --rate R --dur S : one subscriber (python, 2 KiB receive buffer, see slowclient.py) stops reading.
import { spawn } from 'node:child_process';
function tcpState(localPort, remotePort) { // state of the SERVER side socket (local=server port) from /proc/net/tcp
  const hex = (n) => n.toString(16).toUpperCase().padStart(4, '0');
  for (const l of fs.readFileSync('/proc/net/tcp', 'utf8').split('\n').slice(1)) {
    const f = l.trim().split(/\s+/); if (f.length < 4) continue;
    if (f[1].endsWith(':' + hex(localPort)) && f[2].endsWith(':' + hex(remotePort))) return f[3];
  } return null; // no such socket
}
const STATES = { '01': 'ESTABLISHED', '02': 'SYN_SENT', '04': 'FIN_WAIT1', '05': 'FIN_WAIT2', '06': 'TIME_WAIT', '08': 'CLOSE_WAIT', '09': 'LAST_ACK' };
async function slow() {
  const n = opt('n', 10), rate = opt('rate', 20), dur = opt('dur', 120), ping = opt('ping', 0), resume = opt('resume', 100), pad = opt('pad', 0), file = 'meas_slow';
  const bigText = 'y'.repeat(Math.max(0, pad - 10));
  let recv = 0, resyncs = 0;
  const r = await connectMany(n, 1, { place: (i) => ({ file, ws: 0, k: i }), ipBase: 2, onEvent: (ws, t) => { recv++; if (t.includes('"type":"resync"')) resyncs++; } });
  const w = makeWriter('127.0.50.1', writerToken(0), file);
  await w('setup', pad ? addNode('target', { type: 'text', text: 'hi' }) : addNode('target')); await sleep(1000);
  const NOV = opt('novictim', 0);
  const py = NOV ? spawn('sleep', ['0']) : spawn('python3', [new URL('./slowclient.py', import.meta.url).pathname, String(PORT), '127.0.60.1', file, String(ping), String(resume)], { env: { ...process.env, WSLOAD_TOKEN: tokenFor(0, 11) } });
  const lines = []; py.stdout.on('data', (d) => lines.push(...d.toString().split('\n').filter(Boolean)));
  let waited = 0; while (!NOV && !lines.length && waited++ < 100) await sleep(100);
  const hello = JSON.parse(lines[0] || '{}');
  const t0 = now(); const before = proc(); const samples = [];
  let i = 0, ok = 0, bad = 0; const period = 1000 / rate; let goneAt = null, lastState = null; const transitions = [];
  while (now() - t0 < dur * 1000) {
    const wait = t0 + i * period - now(); if (wait > 0) await sleep(wait);
    i++; w('s' + i, pad ? { type: 'updateNode', id: 'target', patch: { text: bigText + i } } : moveNode('target', i)).then((x) => { x.status === 200 ? ok++ : bad++; });
    const st = NOV ? '01' : tcpState(PORT, hello.localPort);
    if (st !== lastState) { transitions.push({ tS: +((now() - t0) / 1000).toFixed(2), state: STATES[st] || st || 'gone', serverSideOps: i }); lastState = st; }
    if (!NOV && st !== '01' && goneAt === null) goneAt = now();
    if (i % (rate * 5) === 0) samples.push({ tS: +((now() - t0) / 1000).toFixed(1), rssKB: proc().rssKB, fds: proc().fds, state: STATES[st] || st || 'gone', others: summary(r.conns) });
    if (goneAt && now() - goneAt > 20000) break;
  }
  while (py.exitCode === null && now() - t0 < (resume + 15) * 1000) await sleep(500);
  console.log(JSON.stringify({ scenario: 'slow', n, rate, ping, pad, victim: hello, serverSideSocketLeftEstablishedAfterS: goneAt ? +((goneAt - t0) / 1000).toFixed(1) : null, transitions, victimResult: lines[1] ? JSON.parse(lines[1]) : null,
    opsOk: ok, opsBad: bad, opsSent: i, othersAlive: summary(r.conns), othersDelivered: recv, othersResyncs: resyncs, serverBefore: before, serverEnd: proc(), samples }));
  closeAll(r.conns); py.kill(); process.exit(0);
}

function tcpExt() { const l = fs.readFileSync('/proc/net/netstat', 'utf8').split('\n'); const i = l.findIndex((x) => x.startsWith('TcpExt:')); const k = l[i].split(' '), v = l[i + 1].split(' '); const o = {}; k.forEach((n, x) => { if (['ListenOverflows', 'ListenDrops', 'TCPReqQFullDrop', 'TCPSynRetrans'].includes(n)) o[n] = +v[x]; }); try { const m = fs.readFileSync('/proc/net/snmp', 'utf8').split('\n'); const j = m.findIndex((x) => x.startsWith('Tcp:')); const kk = m[j].split(' '), vv = m[j + 1].split(' '); o.RetransSegs = +vv[kk.indexOf('RetransSegs')]; } catch {} return o; }
// storm: --n N --jitter MS --files F : N clients connect at the same instant.
async function storm() {
  const n = opt('n', 400), jitter = opt('jitter', 0), files = opt('files', 8);
  const before = proc(); const x0 = tcpExt();
  const r = await connectMany(n, files, { jitter, pace: 0, ipBase: 1, timeoutMs: 30000 });
  const subscribedMs = r.times;
  const byStatus = {}; r.fails.forEach((f) => { const k = f.status || f.error; byStatus[k] = (byStatus[k] || 0) + 1; });
  await sleep(2000);
  const after = proc();
  const x1 = tcpExt(); const kernelDelta = Object.fromEntries(Object.keys(x1).map((k) => [k, x1[k] - x0[k]]));
  const res = { scenario: 'storm', kernelDelta, n, jitter, files, single: SINGLE, connected: r.conns.length, failed: r.fails.length, failByStatusOrError: byStatus, failSample: r.fails.slice(0, 3),
    allDoneMs: Math.round(r.allMs), connectMs: { p50: pct(subscribedMs, 50), p90: pct(subscribedMs, 90), p99: pct(subscribedMs, 99), max: pct(subscribedMs, 100) }, subscribedAfter2s: summary(r.conns), serverBefore: before, serverAfter: after };
  closeAll(r.conns); console.log(JSON.stringify(res)); process.exit(0);
}

// limits: probes the caps.
async function limits() {
  const out = {};
  // 33rd from one address (one file, many files do not matter): 33 connections from the same source address.
  const same = []; const res33 = [];
  for (let i = 0; i < 34; i++) { const r = await openWs({ ip: '127.0.7.1', file: `meas_lim${i % 3}`, tok: tokenFor(0, i), timeoutMs: 4000 }); res33.push(r.ok ? 'ok' : (r.status || r.error)); if (r.ok) { r.ws.timer = setInterval(() => r.ws.ping(), 15000); same.push(r.ws); } }
  await sleep(300);
  out.perAddress = { attempts: 34, results: res33.join(','), openAfter: same.filter((c) => !c.dead).length, note: 'attempt k>32 from 127.0.7.1' };
  closeAll(same);
  await sleep(500);
  // 65th stream on one file: from 3 addresses, one file.
  const f65 = []; const r65 = [];
  for (let i = 0; i < 66; i++) { const r = await openWs({ ip: srcIp(i, 8), file: 'meas_cap64', tok: tokenFor(0, i), timeoutMs: 4000 }); r65.push(r.ok ? 'ok' : `${r.status}:${(r.body || '').slice(0, 160)}`); if (r.ok) { r.ws.timer = setInterval(() => r.ws.ping(), 15000); f65.push(r.ws); } }
  out.perFile = { attempts: 66, ok: r65.filter((x) => x === 'ok').length, refusals: r65.filter((x) => x !== 'ok').slice(0, 3), openAfter: f65.filter((c) => !c.dead).length };
  closeAll(f65); await sleep(500);
  console.log(JSON.stringify(out)); process.exit(0);
}

// cap512: fill the server to its 512-connection cap, then try 3 more and watch the accept queue; then free 3 slots.
import { execSync } from 'node:child_process';
function tcpRows() { const h = PORT.toString(16).toUpperCase().padStart(4, '0'); return fs.readFileSync('/proc/net/tcp', 'utf8').split('\n').slice(1).map((l) => l.trim().split(/\s+/)).filter((f) => f.length > 4 && f[1].endsWith(':' + h)); }
const listenQ = () => { const r = tcpRows().find((f) => f[3] === '0A'); return r ? `accept queue ${parseInt(r[4].split(':')[1], 16)}` : 'no listener'; };
const estab = () => tcpRows().filter((f) => f[3] === '01').length;
async function cap512() {
  const spread = opt('files', 16), extraN = opt('extra', 3);
  const before = proc(); const conns = []; const t0 = now();
  const res = [];
  for (let i = 0; i < 512; i++) {
    const j = i % spread;
    const r = await openWs({ ip: srcIp(i, 20), file: `meas_c${j}`, tok: tokenFor(j % 4, Math.floor(i / spread)), timeoutMs: 12000 });
    res.push(r.ok ? 'ok' : r.status || r.error);
    if (r.ok) { r.ws.timer = setInterval(() => r.ws.ping(), 15000); conns.push(r.ws); }
    if (i % 10 === 9) await sleep(200);
  }
  const counts = {}; res.forEach((x) => (counts[x] = (counts[x] || 0) + 1));
  const full = proc(); const qFull = listenQ(); const estabFull = estab();
  // 3 extra clients from fresh addresses, long timeout: they should wait in the accept queue, not be served.
  const extras = Array.from({ length: extraN }, (_, k) => { const t = now(); return openWs({ ip: `127.0.90.${1 + k}`, file: 'meas_c0', tok: tokenFor(0, 11 - k), timeoutMs: 40000 }).then((r) => ({ ...r, startedAt: t, waitedMs: Math.round(now() - t) })); });
  await sleep(6000);
  const qWait = listenQ(); const estabWait = estab(); const full2 = proc();
  let settledEarly = 0; const probe = await Promise.race([Promise.all(extras).then(() => 'settled'), sleep(1)]); if (probe === 'settled') settledEarly = 1;
  // free 3 connections: the waiting ones should now be accepted and served.
  const tFree = now(); conns.slice(0, extraN).forEach((c) => { clearInterval(c.timer); c.close(); });
  const done = await Promise.all(extras);
  console.log(JSON.stringify({ scenario: 'cap512', first512: counts, openAfterFill: conns.filter((c) => !c.dead).length, fillS: +((now() - t0) / 1000 - 6).toFixed(1), serverBefore: before, serverAtCap: full, listenQueueAtCap: qFull, establishedSocketsOnPortAtCap: estabFull,
    extrasSettledBeforeFree: !!settledEarly, listenQueueWith3Waiting: qWait, establishedSocketsWith3Waiting: estabWait, serverWith3Waiting: full2,
    extrasAfterFreeingThree: done.map((r) => ({ ok: r.ok, status: r.status, error: r.error, waitedMs: r.waitedMs, servedMsAfterFree: Math.round(r.waitedMs - (tFree - r.startedAt)) })), freedAtMsSinceExtrasStart: Math.round(tFree - t0) }));
  closeAll(conns); done.forEach((r) => r.ok && r.ws.close()); await sleep(500); process.exit(0);
}

// backlog: with the server full (512 served), raw TCP connects from fresh addresses; how many complete the kernel handshake.
async function backlog() {
  const extra = opt('extra', 1200), conns = [];
  for (let i = 0; i < 512; i++) { const j = i % 16; const r = await openWs({ ip: srcIp(i, 20), file: `meas_c${j}`, tok: tokenFor(j % 4, Math.floor(i / 16)), timeoutMs: 12000 }); if (r.ok) { r.ws.timer = setInterval(() => r.ws.ping(), 15000); conns.push(r.ws); } if (i % 10 === 9) await sleep(150); }
  const full = proc(); const raw = []; let connected = 0, failed = 0; const errs = {};
  await Promise.all(Array.from({ length: extra }, (_, i) => new Promise((res) => {
    const s = net.connect({ host: '127.0.0.1', port: PORT, localAddress: `127.0.${100 + Math.floor(i / 500)}.${1 + Math.floor((i % 500) / 30)}` });
    const tm = setTimeout(() => { failed++; errs.timeout = (errs.timeout || 0) + 1; s.destroy(); res(); }, 4000);
    s.on('connect', () => { connected++; clearTimeout(tm); raw.push(s); res(); }); s.on('error', (e) => { failed++; errs[e.code] = (errs[e.code] || 0) + 1; clearTimeout(tm); res(); });
  })));
  const q = listenQ(); const mid = proc();
  console.log(JSON.stringify({ scenario: 'backlog', served: conns.length, rawAttempts: extra, rawConnectedInKernel: connected, rawNoHandshakeIn4s: failed, errs, listenQueueAfter: q, serverAtCap: full, serverAfter: mid }));
  raw.forEach((s) => s.destroy()); closeAll(conns); await sleep(500); process.exit(0);
}

// storm-retry: --n N --jitter MS(start) --retry MS --rjit MS: refused (503) clients retry after retry+random*rjit; rounds until all are in.
async function stormRetry() {
  const n = opt('n', 400), jitter = opt('jitter', 0), retry = opt('retry', 1000), rjit = opt('rjit', 0), files = opt('files', 8);
  const t0 = now(); const times = [], attempts = [];
  await Promise.all(Array.from({ length: n }, async (_, i) => {
    if (jitter) await sleep(Math.random() * jitter);
    const j = i % files; let a = 0;
    for (;;) {
      a++; const r = await openWs({ ip: srcIp(i, 1), file: `meas_f${j}`, tok: tokenFor(j % 4, Math.floor(i / files) + j), timeoutMs: 30000 });
      if (r.ok) { times.push(now() - t0); attempts.push(a); r.ws.timer = setInterval(() => r.ws.ping(), 15000); (globalThis.__c ||= []).push(r.ws); return; }
      if (a >= 30) { times.push(Infinity); attempts.push(a); return; }
      await sleep(retry + Math.random() * rjit);
    }
  }));
  const hist = {}; attempts.forEach((a) => (hist[a] = (hist[a] || 0) + 1));
  console.log(JSON.stringify({ scenario: 'storm-retry', n, jitter, retry, rjit, allSubscribedMs: Math.round(Math.max(...times)), p50ms: pct(times, 50), p90ms: pct(times, 90), attemptsHistogram: hist, totalAttempts: attempts.reduce((a, b) => a + b, 0) }));
  (globalThis.__c || []).forEach((c) => c.sock.destroy()); process.exit(0);
}

const table = { idle, fanout, slow, storm, limits, cap512, 'storm-retry': stormRetry, backlog };
if (!table[scenario]) { console.error('scenario?', Object.keys(table)); process.exit(2); }
table[scenario]();
