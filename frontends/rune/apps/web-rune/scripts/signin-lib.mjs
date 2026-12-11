// What `signin-e2e.mjs` shares with its tests (E8.4.2, the Rune page against the real sign-in stack): the pure rules that judge what a
// page, its console and its network showed, so that each rule is tested without a browser (`signin-lib.test.mjs`), and the small
// helpers that start the stack (`scripts/dev-signin.sh`) and drive the elements the app publishes in `globalThis.__meldframeTree`.
// Playwright is the machine's, so nothing here imports it.
import { spawn } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';

/**
 * The one violation of the page's policy that is known and not fixed: Rune's own browser glue adds a `<style>` element for its print
 * rule when the app starts, and the server's policy (no `style-src`, so `default-src 'self'`) refuses it (see `csp-page.mjs`).
 */
export const KNOWN_VIOLATION = /^style-src-elem blocked inline \(enforce\) at \S*\/snippets\/rune-[0-9a-f]+\/src\/platform\/web\/bridge\.js:\d+$/;
/** The console line the browser writes for that violation. */
export const KNOWN_CONSOLE = /^Applying inline style violates the following Content Security Policy directive 'default-src 'self''/;

/** How a violation event is told: the directive, what was blocked and where (as `csp-page.mjs` tells it). */
export const describeViolation = (v) => `${v.effectiveDirective} blocked ${v.blockedURI === '' ? 'inline' : String(v.blockedURI).slice(0, 80)} (${v.disposition}) at ${v.sourceFile || 'the page'}:${v.lineNumber}`;

/**
 * The verdict on the violations of the documents that booted the app. `perBoot` is, for each document that started the app (not
 * the sign-in gate, which starts nothing), the list of violations it reported. The known one must be there once in each boot (so a
 * fix in Rune fails this and the entry goes) and nothing else may be.
 */
export function judgeViolations(perBoot) {
    const unknown = perBoot.flatMap((list) => list.filter((v) => !KNOWN_VIOLATION.test(v)));
    const wrongCount = perBoot.map((list, i) => [i, list.filter((v) => KNOWN_VIOLATION.test(v)).length]).filter(([, n]) => n !== 1);
    return { unknown, wrongCount, ok: unknown.length === 0 && wrongCount.length === 0 && perBoot.length > 0 };
}

/**
 * The directives the page's policy must carry and the ones it must not: a script only from the page's own origin (and wasm), a
 * connection only to it, nothing inline, no frame, no object, no base.
 */
export function judgePolicy(csp) {
    const missing = ["script-src 'self' 'wasm-unsafe-eval'", "connect-src 'self'", "default-src 'self'", "object-src 'none'", "base-uri 'none'", "frame-ancestors 'none'"].filter((d) => !String(csp).includes(d));
    const weak = ["'unsafe-inline'", "'unsafe-eval'", 'data:', 'blob:', '*'].filter((w) => String(csp).split(/[ ;]/).includes(w));
    return { missing, weak, ok: missing.length === 0 && weak.length === 0 };
}

/** The headers every answer of the site must carry, as `[name, value]`, and the ones it lacks. */
export function judgeSiteHeaders(headers) {
    const want = [
        ['x-content-type-options', 'nosniff'],
        ['referrer-policy', 'no-referrer'],
    ];
    return want.filter(([k, v]) => headers[k] !== v).map(([k]) => k);
}

const JWT = /eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\./;

/**
 * Where a credential was seen. `secrets` are cookie values, `texts` everything a person or a log could read (console lines, request
 * addresses, response bodies, storage, the page, the output of the stack), `headers` the request headers the page set. Returns the
 * problems, none when clean: a secret in a text, a token-shaped text, a request that carried an Authorization header.
 */
export function judgeCredentials({ secrets, texts, headers }) {
    const problems = [];
    for (const s of secrets) if (s && texts.some((t) => String(t).includes(s))) problems.push('a cookie value is in a text the page, the console or the output shows');
    if (texts.some((t) => JWT.test(String(t)))) problems.push('a token-shaped text is in the console, a response, storage, the page or the output');
    if (headers.some((h) => Object.keys(h).some((k) => k.toLowerCase() === 'authorization'))) problems.push('a request of the page carried an Authorization header');
    return problems;
}

/**
 * The failed requests (`<status> <path>`) the page may meet on this stack, each for a reason: the gate and the access screens ask who
 * is signed in (401 `/v1/session`, `/v1/grants`, `/v1/approvals`: how the page learns a session ended), the app reads the Activity
 * lists of its file again after each subscribe (`checkpoints_connected`; 401 `/v1/files/file_dev/batches` and `.../checkpoints`: a read of the
 * moments between the end of a sign-in and the page loading itself again, with the cookie already dead; the app's reconnect and the
 * end of the sign-in race, so the read is there in some runs and not in others), and a file the server does not know yet is a 404.
 */
export const EXPECTED_FAILED = [/^401 \/v1\/(session|grants|approvals)$/, /^401 \/v1\/files\/file_dev\/(batches|checkpoints)$/, /^404 \/v1\/files\/file_dev$/];
export const unexpectedFailed = (failed) => failed.filter((f) => !EXPECTED_FAILED.some((re) => re.test(f)));

/** A PKCE pair (RFC 7636, S256): the verifier and its challenge. */
export function pkce() {
    const verifier = randomBytes(32).toString('base64url');
    return { verifier, challenge: createHash('sha256').update(verifier).digest('base64url') };
}

/** The elements of a tree whose key starts with `prefix`, in order. */
export const keyed = (tree, prefix) => tree.elements.filter((e) => typeof e.key === 'string' && e.key.startsWith(prefix));

/** The text of the first element under `parentKey` that has a text (`text` role), or ''. */
export function textUnder(tree, parentKey) {
    const i = tree.elements.findIndex((e) => e.key === parentKey);
    return i < 0 ? '' : (tree.elements.find((e) => e.parent === i && e.role === 'text')?.text ?? '');
}

/** The lines a process printed, with the secrets it was given: the ones that print one. */
export function linesWith(lines, secrets) {
    return lines.filter((l) => secrets.some((s) => s && l.includes(s)));
}

/** Starts a command in a group of its own (so that it and what it starts end together); its output lines are collected. */
export function start(command, args, options) {
    const child = spawn(command, args, { ...options, detached: true, stdio: ['ignore', 'pipe', 'pipe'] });
    const lines = [];
    const take = (d) => lines.push(...String(d).split('\n').filter(Boolean));
    child.stdout.on('data', take);
    child.stderr.on('data', take);
    return { child, lines };
}

/** Ends the group of a started command. */
export function stop(started) {
    try {
        process.kill(-started.child.pid, 'SIGTERM');
    } catch {
        // Already gone.
    }
}
