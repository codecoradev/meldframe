// What the page uses of this package. `signedIn` is the first thing the page does: it asks who is signed in, and without a
// person it draws the gate where the editor would be and says no. `mountAccess` is what it does for a person once the editor
// has started: the bar and the two screens.

import type { SessionInfo } from '@meldframe/protocol';
import { mountGate } from './gate';
import { mountAccess } from './mount';
import type { Safe } from './read';
import { isPerson, readSession } from './session';

export { mountAccess } from './mount';
export { isPerson, readSession, type SessionState } from './session';

/** The signed-in session of the page, or null after the gate (sign-in, or "the server could not be reached") was drawn in `root`. */
export async function signedIn(root: HTMLElement, get: typeof fetch, where: Location): Promise<SessionInfo | null> {
  const session = await readSession(get);
  if (session.state === 'signedIn') return session.info;
  mountGate(root, session.state, where, where);
  return null;
}

/**
 * Draw the bar and the screens for `info` when it is a person's (a development token is an agent's and gets none), on the page's own
 * `fetch`; `safe` is the page's text helper, which may throw, and a text it cannot clean is shown as nothing. A 401 loads the page again.
 */
export function startAccess(info: SessionInfo, safe: Safe): void {
  if (!isPerson(info)) return;
  mountAccess(document, fetch, (text, max) => { try { return safe(text, max); } catch { return ''; } }, () => location.reload());
}
