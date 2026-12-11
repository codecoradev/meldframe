// The boot code of the Rune web page: the support check (E8.4.3), the sign-in gate (E2.1) and the entry points of the app.
// It is a file beside `index.html`, not an inline script, because the editor server's Content-Security-Policy has no
// `unsafe-inline` (`script-src 'self' 'wasm-unsafe-eval'`) and the page would not start under it. The imports below are
// relative to this file, which sits beside `support.js` and `app.js`.
const status = document.querySelector('#status');
// The support check (E8.4.3) is a courtesy: if it cannot be loaded or throws, the app starts, and the console says so.
let support = null;
try {
    support = (await import('./support.js')).check(window);
    console.info('meldframe-web-rune: ' + support.reason);
} catch (error) {
    console.warn('meldframe-web-rune: the support check did not run, starting the app: ' + error);
}
try {
    // A refused browser is sent to its page here, before the glue, the wasm or the scene is fetched; its query goes with it
    // (so `?live=1` survives the redirect and the "open anyway" link).
    if (support?.page) {
        location.replace(support.page + location.search);
        await new Promise(() => {}); // the browser is leaving this page: nothing below runs
    }
    // `?live=1` opens the live file through the dev proxy; the scene file stays the default.
    const params = new URLSearchParams(location.search);
    const live = params.get('live') === '1';
    // The editor is what opens; `?root=bar` opens the bar of Move and Undo, which the scripts that test the transport ask for.
    const bar = params.get('root') === 'bar';
    const { default: init, open, open_live, open_live_actor } = await import('./app.js');
    if (live) {
        // The sign-in gate (E2.1): the file lives behind the credential of the page's own origin. Only a 401 is
        // the gate (a person without a session is sent to the sign-in, which returns here); a server that is
        // away or answers something else is not "signed out", and a server with no sign-in routes (404: the
        // development token behind the proxy) opens the file as before.
        const say = (words, label, href, extra) => {
            status.textContent = words;
            if (extra) {
                status.appendChild(document.createElement('br'));
                status.appendChild(document.createTextNode(extra));
            }
            const link = document.createElement('a');
            link.href = href;
            link.textContent = label;
            status.appendChild(document.createElement('br'));
            status.appendChild(link);
        };
        // The code of a failed sign-in is one of eight closed words (docs/error-codes.md); any other text in
        // the query is never shown.
        const FAILED = {
            cancelled: 'The sign-in was cancelled.',
            expired: 'The sign-in took too long.',
            state: 'The sign-in did not match this page.',
            issuer: 'The sign-in came from an unexpected provider.',
            exchange: 'The sign-in was refused.',
            token: 'The sign-in could not be checked.',
            signup_closed: 'This account is not admitted.',
            unavailable: 'The sign-in could not be completed right now.',
        };
        const failed = Object.hasOwn(FAILED, params.get('login_error')) ? FAILED[params.get('login_error')] : null;
        let session = null;
        let who = null;
        // A server that accepts the connection and never answers must not leave the page on Loading for ever: after 20 s (the limit of the
        // app's own requests, `meldframe-net-web` `fetch.rs`) the request is given up and the page says it cannot reach the server. The
        // timer runs until the body of a 200 has been read as well, because a body that stalls is the same silence.
        const giveUp = new AbortController();
        const timer = setTimeout(() => giveUp.abort(), 20000);
        try {
            session = await fetch('/v1/session', { credentials: 'same-origin', signal: giveUp.signal });
            if (session.status === 200) {
                try {
                    who = await session.json();
                } catch (error) {
                    console.warn('meldframe-web-rune: /v1/session did not answer JSON: ' + error);
                    if (giveUp.signal.aborted) session = null; // the body stalled: no answer
                }
            }
        } catch (error) {
            console.warn('meldframe-web-rune: /v1/session: ' + error);
        } finally {
            clearTimeout(timer);
        }
        if (session === null || (session.status !== 200 && session.status !== 401 && session.status !== 404)) {
            say('The server could not be reached.', 'Try again', location.pathname + location.search);
            await new Promise(() => {}); // the person is on this page: nothing below runs
        }
        // What a sign-out cost: the app left a number in the session storage before this page loaded itself again. It is read and cleared
        // here whatever the answer is, so it is said once, at the gate, and never later on a page that opened the editor.
        let lost = null;
        try {
            const unsent = await import('./unsent.js');
            lost = unsent.words(unsent.take(window.sessionStorage));
        } catch (error) {
            console.warn('meldframe-web-rune: the unsent count was not read: ' + error);
        }
        if (session.status === 401) {
            const back = new URLSearchParams(location.search);
            back.delete('login_error');
            const rest = back.toString();
            const here = location.pathname + (rest ? '?' + rest : '');
            say(
                failed ? failed + ' You can start again.' : 'Sign in to open your designs and to decide which agents may work in them.',
                'Sign in',
                '/v1/auth/login?return_to=' + encodeURIComponent(here),
                lost,
            );
            await new Promise(() => {}); // the person is on the gate: nothing below runs
        }
        await init();
        if (session.status === 404) {
            open_live(bar); // no sign-in on this server: the actor is the query's or the development token's
        } else {
            // The app marks its own ops by actor: a cookie session knows it from /v1/session (the server reads
            // the credential, never the query). A ?actor= still wins, for the scripts that test the transport.
            if (typeof who?.actor !== 'string') throw new Error('The server did not say who you are.');
            open_live_actor(bar, who.actor);
        }
    } else {
        const scene = await fetch('scene.json');
        if (!scene.ok) throw new Error('scene.json: ' + scene.status);
        await init();
        open(await scene.text(), bar);
    }
    status.remove();
} catch (error) {
    status.textContent = String(error);
    console.error(error);
}
