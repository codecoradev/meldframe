// Puts the screens on the page: an element of their own beside the editor, the controller behind it, and the keyboard rules of a
// dialog (Escape closes it, Tab stays inside it, the focus goes to it when it opens and back to the button that opened it).

import { createApi } from './api';
import { createAccess, type Access, type Screen } from './controller';
import type { Safe } from './read';
import { CLOSE_KEY, OPENERS, accessView } from './shell';
import type { Actions } from './ui';
import { render } from './vnode';

const FOCUSABLE = 'button:not(:disabled), input:not(:disabled), [href], [tabindex]:not([tabindex="-1"])';

/** Keep Tab inside `dialog`: from the last control to the first, and from the first back to the last. */
function trap(e: KeyboardEvent, dialog: HTMLElement): void {
  const items = [...dialog.querySelectorAll<HTMLElement>(FOCUSABLE)];
  const first = items[0];
  const last = items[items.length - 1];
  if (!first || !last) return;
  const at = dialog.ownerDocument.activeElement;
  if (e.shiftKey && (at === first || !dialog.contains(at))) {
    e.preventDefault();
    last.focus();
  } else if (!e.shiftKey && (at === last || !dialog.contains(at))) {
    e.preventDefault();
    first.focus();
  }
}

/**
 * Draw the bar and its screens into a new element of `doc.body` and start asking the server. `gone` is what to do when the
 * server says this page is no longer signed in (the page loads again, and the gate is what it meets).
 */
export function mountAccess(doc: Document, get: typeof fetch, safe: Safe, gone: () => void): Access {
  const host = doc.createElement('div');
  host.id = 'access-root';
  doc.body.append(host);
  let shown: Screen = 'none';
  let opener: string | undefined;
  const focus = (key: string | undefined) => host.querySelector<HTMLElement>(`[data-key="${key}"]`)?.focus();

  function draw(): void {
    const v = access.view();
    render(host, accessView(v, act));
    if (v.screen === shown) {
      // The control that had the focus can leave with the answer (Approve once, a row that went): the focus then goes to Close, so
      // that Escape and Tab still work inside the screen.
      if (v.screen !== 'none' && !host.contains(doc.activeElement)) focus(CLOSE_KEY);
      return;
    }
    focus(v.screen === 'none' ? opener : CLOSE_KEY);
    shown = v.screen;
  }
  const access = createAccess({ api: createApi(get), safe, now: () => Date.now(), later: (fn, ms) => setTimeout(fn, ms), cancel: (t) => clearTimeout(t as ReturnType<typeof setTimeout>), gone, changed: draw });
  const act: Actions = {
    open: (s) => {
      opener = OPENERS[s];
      access.open(s);
    },
    close: () => access.close(),
    pick: (id, tier) => access.pick(id, tier),
    grant: (id, a) => access.grant(id, a),
    decide: (id, d) => access.decide(id, d),
    signOut: () => access.signOut(),
  };
  // No key typed on these controls reaches the editor's own key handlers (V, R, Delete and the others are the canvas's).
  host.addEventListener('keydown', (e) => {
    e.stopPropagation();
    const dialog = host.querySelector<HTMLElement>('[role="dialog"]');
    if (!dialog) return;
    if (e.key === 'Escape') access.close();
    else if (e.key === 'Tab') trap(e, dialog);
  });
  draw();
  access.start();
  return access;
}
