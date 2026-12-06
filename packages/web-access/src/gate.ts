// The sign-in gate: the page a person meets when there is no sign-in session, and the page for a server that could not say.
// It stands where the editor would, because the editor is not started without a person (nothing is loaded, no socket is
// opened). Every word is this package's: the server sends back a code (`login_error`) and never a sentence, and a code it does
// not know gets the general words.

import { ring, disabled as off } from '@meldframe/web-chrome/focus';
import { loginError, signInUrl } from './session';
import { h, render, type VNode } from './vnode';

export type GateKind = 'signedOut' | 'unavailable';

/** What each of the eight `login_error` codes of the server says to the person (ADR-0022). */
export const LOGIN_ERRORS: Record<string, string> = {
  cancelled: 'Sign-in was cancelled. Nothing was changed.',
  expired: 'That sign-in took too long or was already used. Start again.',
  state: 'The answer did not belong to this sign-in. Start again.',
  issuer: 'The answer came from a sign-in provider this server does not use. Nothing was changed.',
  exchange: 'The sign-in provider did not accept this sign-in. Start again.',
  token: 'The sign-in provider answered with something that could not be checked. Start again.',
  signup_closed: 'This server does not admit you: new sign-ups are closed, it is full, or you were disabled. Ask the owner.',
  unavailable: 'The sign-in provider or the server could not be reached. Nothing was changed. Try again in a moment.',
};
const GENERAL = 'Sign-in did not work. Nothing was changed. Try again.';

const primary = `${ring} ${off} h-(--mf-size-control-lg) rounded-md bg-accent-strong px-4 text-small font-semibold text-on-accent hov:bg-accent-hover act:bg-accent-pressed`;

export interface GateActions {
  /** Go to the server's sign-in route. */
  signIn: () => void;
  /** Ask again (the page loads again). */
  retry: () => void;
}

/** The words for a `login_error` code: the table's, or the general ones for a code it has not got. */
export const loginErrorText = (code: string): string => (Object.hasOwn(LOGIN_ERRORS, code) ? LOGIN_ERRORS[code]! : GENERAL);

/** The gate for `kind`, with the sentence for `error` (a `login_error` code) under the heading when there is one. */
export function gateView(kind: GateKind, error: string | null, actions: GateActions): VNode {
  const down = kind === 'unavailable';
  return h(
    'main',
    { 'data-testid': 'sign-in-gate', 'data-kind': kind, class: 'fixed inset-0 grid place-items-center overflow-auto bg-canvas p-8 font-sans text-body text-text' },
    h(
      'div',
      { class: 'flex w-full max-w-md flex-col gap-3 rounded-lg border border-border bg-surface p-6 shadow-float' },
      h(
        'div',
        { role: 'alert', class: 'flex flex-col gap-3' },
        h('h1', { id: 'gate-title', tabindex: -1, class: 'm-0 text-heading font-semibold text-text-strong outline-none' }, down ? 'The server could not be reached' : 'Sign in to Meldframe'),
        h('p', { class: 'm-0 text-text-secondary' }, down ? 'Nothing was changed. Try again in a moment.' : 'Sign in to open your designs and to decide which agents may work in them.'),
        !down && error !== null && h('p', { 'data-testid': 'sign-in-error', class: 'm-0 rounded-md bg-danger-bg p-3 text-small text-danger-text' }, loginErrorText(error)),
      ),
      h('div', { class: 'flex justify-end' }, h('button', { type: 'button', 'data-key': 'gate-action', class: primary, on: { click: down ? actions.retry : actions.signIn } }, down ? 'Try again' : 'Sign in')),
    ),
  );
}

/** Draw the gate in `root` and put the focus on its heading, as the error page does: this page replaces the editor. */
export function mountGate(root: HTMLElement, kind: GateKind, where: Location, go: { assign(url: string): void; reload(): void }): void {
  render(root, [gateView(kind, loginError(where.search), { signIn: () => go.assign(signInUrl(where)), retry: () => go.reload() })]);
  root.querySelector<HTMLElement>('#gate-title')?.focus();
}
