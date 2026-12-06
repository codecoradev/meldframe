import { describe, expect, it } from 'vitest';
import { LOGIN_ERRORS, gateView, loginErrorText } from './gate';
import { findAll, textOf, type VNode } from './vnode';

const noop = { signIn: () => {}, retry: () => {} };
const button = (v: VNode) => findAll(v, (n) => n.tag === 'button')[0]!;
const AVOID = /\b(user|account|session|scope|permission|token|bot|assistant)\b/i;

describe('the sign-in gate', () => {
  it('is a main with an alert, a level 1 heading and one button, Sign in, that goes to the login route', () => {
    let went = 0;
    const v = gateView('signedOut', null, { signIn: () => (went += 1), retry: () => {} });
    expect(v.tag).toBe('main');
    expect(findAll(v, (n) => n.attrs.role === 'alert')).toHaveLength(1);
    expect(findAll(v, (n) => n.tag === 'h1').map(textOf)).toEqual(['Sign in to Meldframe']);
    expect(findAll(v, (n) => n.tag === 'button')).toHaveLength(1);
    expect(textOf(button(v))).toBe('Sign in');
    button(v).on.click!(new Event('click'));
    expect(went).toBe(1);
    expect(findAll(v, (n) => n.attrs['data-testid'] === 'sign-in-error')).toHaveLength(0);
  });

  it('says that the server could not be reached, and offers to try again, when the session could not be read', () => {
    let retried = 0;
    const v = gateView('unavailable', 'cancelled', { signIn: () => {}, retry: () => (retried += 1) });
    expect(findAll(v, (n) => n.tag === 'h1').map(textOf)).toEqual(['The server could not be reached']);
    expect(textOf(button(v))).toBe('Try again');
    button(v).on.click!(new Event('click'));
    expect(retried).toBe(1);
    // An outage is not a refused sign-in: a login_error left in the address is not shown beside it.
    expect(findAll(v, (n) => n.attrs['data-testid'] === 'sign-in-error')).toHaveLength(0);
  });

  it('words each of the eight codes of the server and a code that it does not know', () => {
    const codes = ['cancelled', 'expired', 'state', 'issuer', 'exchange', 'token', 'signup_closed', 'unavailable'];
    expect(Object.keys(LOGIN_ERRORS).sort()).toEqual([...codes].sort());
    for (const code of codes) {
      const v = gateView('signedOut', code, noop);
      expect(textOf(findAll(v, (n) => n.attrs['data-testid'] === 'sign-in-error')[0]!), code).toBe(LOGIN_ERRORS[code]);
    }
    const unknown = textOf(findAll(gateView('signedOut', 'made_up', noop), (n) => n.attrs['data-testid'] === 'sign-in-error')[0]!);
    expect(unknown).toBe('Sign-in did not work. Nothing was changed. Try again.');
  });

  it('never shows a code as it was sent: a hostile one is the general words, and the table has no inherited entry', () => {
    for (const code of ['__proto__', 'constructor', 'toString', '<b>x</b>', 'hasOwnProperty', '']) {
      expect(loginErrorText(code), code).toBe('Sign-in did not work. Nothing was changed. Try again.');
      if (code) expect(textOf(gateView('signedOut', code, noop))).not.toContain(code);
    }
  });

  it('uses the words of GLOSSARY.md: no user, account, session, scope, permission or token', () => {
    const all = [...Object.values(LOGIN_ERRORS), ...['signedOut', 'unavailable'].map((k) => textOf(gateView(k as 'signedOut' | 'unavailable', null, noop)))];
    for (const text of all) expect(text).not.toMatch(AVOID);
  });

  it('keeps the focus key of its button, so a redraw gives the focus back', () => {
    expect(button(gateView('signedOut', null, noop)).attrs['data-key']).toBe('gate-action');
  });
});
