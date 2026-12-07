import { describe, expect, it } from 'vitest';
import { agentsBody } from './agents';
import { approvalsBody } from './approvals';
import type { View } from './controller';
import type { Approval, Grant } from './rules';
import { CLOSE_KEY, OPENERS, accessView, barView, dialogView } from './shell';
import { when, type Actions } from './ui';
import { findAll, textOf, type VNode } from './vnode';

const grant = (over: Partial<Grant> = {}): Grant => ({ id: 'gr_aaaaaaaaaaaaaaaaaaaa', label: 'Design Agent', status: 'pending', cap: ['read'], chosen: ['read'], createdAt: 1_700_000_000_000, lastUsedAt: null, revokedAt: null, reason: null, idp: 'none', busy: false, ...over });
const approval = (over: Partial<Approval> = {}): Approval => ({ id: 'apr_' + '0'.repeat(32), actor: 'agent:gr_x', file: 'file_a', kind: 'delete', nodeId: 'n1', createdAt: 1_700_000_000_000, expiresAt: 1_700_000_300_000, busy: false, ...over });
const view = (over: Partial<View> = {}): View => ({ screen: 'none', grants: [], approvals: [], loaded: true, failed: false, notice: '', signingOut: false, available: true, ...over });

function actions() {
  const log: string[] = [];
  const act: Actions = {
    open: (s) => log.push(`open ${s}`),
    close: () => log.push('close'),
    pick: (id, t) => log.push(`pick ${id} ${t}`),
    grant: (id, a) => log.push(`grant ${id} ${a}`),
    decide: (id, d) => log.push(`decide ${id} ${d}`),
    signOut: () => log.push('signOut'),
  };
  return { act, log };
}
const buttons = (n: VNode | readonly VNode[]) => findAll(n, (x) => x.tag === 'button');
const names = (n: VNode | readonly VNode[]) => buttons(n).map((b) => b.attrs['aria-label'] ?? textOf(b));
const press = (b: VNode) => b.on.click!(new Event('click'));

describe('the bar', () => {
  it('has the two screens and Sign out, in a navigation named Access', () => {
    const { act } = actions();
    const bar = barView(view(), act);
    expect(bar.tag).toBe('nav');
    expect(bar.attrs['aria-label']).toBe('Access');
    expect(names(bar)).toEqual(['Approvals', 'Connected agents', 'Sign out']);
  });

  it('counts what waits for the person: approvals and agents that asked', () => {
    const { act } = actions();
    const bar = barView(view({ approvals: [approval(), approval({ id: 'apr_' + '1'.repeat(32) })], grants: [grant(), grant({ id: 'gr_bbbbbbbbbbbbbbbbbbbb', status: 'active' })] }), act);
    expect(names(bar)).toEqual(['Approvals (2)', 'Connected agents (1 waiting)', 'Sign out']);
  });

  it('opens each screen, signs out, and turns Sign out off while it is out', () => {
    const { act, log } = actions();
    const bs = buttons(barView(view(), act));
    bs.forEach(press);
    expect(log).toEqual(['open approvals', 'open agents', 'signOut']);
    expect(buttons(barView(view({ signingOut: true }), act)).at(-1)!.attrs.disabled).toBe('');
    expect(bs.map((b) => b.attrs['data-key'])).toEqual([OPENERS.approvals, OPENERS.agents, 'sign-out']);
  });
});

describe('the dialog', () => {
  it('is nothing while no screen is open', () => {
    expect(dialogView(view(), actions().act)).toEqual([]);
    expect(accessView(view(), actions().act)).toHaveLength(1);
  });

  it('is a modal dialog named by its heading, with a Close button and a status for the notice', () => {
    const { act, log } = actions();
    for (const screen of ['agents', 'approvals'] as const) {
      const nodes = dialogView(view({ screen, notice: 'It did not work.' }), act);
      const [dialog] = findAll(nodes, (n) => n.attrs.role === 'dialog');
      expect(dialog!.attrs['aria-modal']).toBe('');
      const labelled = findAll(nodes, (n) => n.attrs.id === dialog!.attrs['aria-labelledby']);
      expect(textOf(labelled[0]!)).toBe(screen === 'agents' ? 'Connected agents' : 'Approvals');
      const [status] = findAll(nodes, (n) => n.attrs.role === 'status');
      expect(status!.attrs['aria-live']).toBe('polite');
      expect(textOf(status!)).toBe('It did not work.');
      const close = buttons(nodes).find((b) => b.attrs['data-key'] === CLOSE_KEY)!;
      press(close);
      expect(log.pop()).toBe('close');
    }
  });

  it('closes on a press on the scrim', () => {
    const { act, log } = actions();
    const [scrim] = dialogView(view({ screen: 'agents' }), act);
    scrim!.on.click!(new Event('click'));
    expect(log).toEqual(['close']);
  });

  it('draws nothing at all once the server has said these screens are not for this credential', () => {
    expect(accessView(view({ available: false, screen: 'agents', notice: 'x' }), actions().act)).toEqual([]);
  });

  it('shows the notice of a failed sign-out over the bar when no screen is open', () => {
    const nodes = accessView(view({ notice: 'The server could not be reached.' }), actions().act);
    expect(textOf(nodes[0]!)).toBe('The server could not be reached.');
  });
});

describe('the Connected agents screen', () => {
  it('says so when there is no agent and the list was read, and not before', () => {
    const { act } = actions();
    expect(textOf(agentsBody([], true, false, act))).toContain('No agent has asked');
    expect(textOf(agentsBody([], false, false, act))).not.toContain('No agent has asked');
    expect(textOf(agentsBody([], true, true, act))).not.toContain('No agent has asked');
    expect(textOf(agentsBody([], true, true, act))).toContain('could not be loaded');
  });

  it('keeps showing the rows it has when the last read failed', () => {
    const body = agentsBody([grant()], true, true, actions().act);
    expect(textOf(body)).toContain('Design Agent');
    expect(textOf(body)).toContain('could not be loaded');
  });

  it('gives a pending agent the three tier lines, Read in and locked, and Approve and Deny named for it', () => {
    const { act, log } = actions();
    const body = agentsBody([grant()], true, false, act);
    const boxes = findAll(body, (n) => n.tag === 'input');
    expect(boxes.map((b) => b.attrs['data-tier'])).toEqual(['read', 'change', 'delete']);
    expect(boxes.map((b) => 'checked' in b.attrs)).toEqual([true, false, false]);
    expect(boxes.map((b) => 'disabled' in b.attrs)).toEqual([true, false, false]);
    expect(names(body)).toEqual(['Approve Design Agent', 'Deny Design Agent']);
    boxes[2]!.on.change!(new Event('change'));
    buttons(body).forEach(press);
    expect(log).toEqual(['pick gr_aaaaaaaaaaaaaaaaaaaa delete', 'grant gr_aaaaaaaaaaaaaaaaaaaa approve', 'grant gr_aaaaaaaaaaaaaaaaaaaa deny']);
  });

  it('shows what an active agent holds with every line locked, and offers Revoke only', () => {
    const body = agentsBody([grant({ status: 'active', cap: ['read', 'delete'], chosen: ['read'] })], true, false, actions().act);
    const boxes = findAll(body, (n) => n.tag === 'input');
    expect(boxes.map((b) => 'checked' in b.attrs)).toEqual([true, false, true]);
    expect(boxes.every((b) => 'disabled' in b.attrs)).toBe(true);
    expect(names(body)).toEqual(['Revoke Design Agent']);
  });

  it('offers Allow again for an ended agent, Retry too when the provider could not be told, and nothing while a decision is out', () => {
    const { act } = actions();
    expect(names(agentsBody([grant({ status: 'revoked' })], true, false, act))).toEqual(['Allow again Design Agent']);
    expect(names(agentsBody([grant({ status: 'revoked', idp: 'failed' })], true, false, act))).toEqual(['Allow again Design Agent', 'Retry telling the sign-in provider Design Agent']);
    const busy = agentsBody([grant({ busy: true })], true, false, act);
    expect(buttons(busy)).toEqual([]);
    expect(findAll(busy, (n) => n.tag === 'input').every((b) => 'disabled' in b.attrs)).toBe(true);
  });

  it('gives each row its own key and names, so two agents with one label are told apart by their buttons\' keys', () => {
    const body = agentsBody([grant(), grant({ id: 'gr_bbbbbbbbbbbbbbbbbbbb' })], true, false, actions().act);
    const keys = findAll(body, (n) => 'data-key' in n.attrs).map((n) => n.attrs['data-key']);
    expect(new Set(keys).size).toBe(keys.length);
  });

  it('writes times in UTC to the minute', () => {
    expect(when(1_700_000_000_000)).toBe('2023-11-14 22:13 UTC');
    expect(when(Number.NaN)).toBe('');
    expect(textOf(agentsBody([grant({ lastUsedAt: 1_700_000_060_000 })], true, false, actions().act))).toContain('Last used 2023-11-14 22:14 UTC');
  });
});

describe('the approvals screen', () => {
  it('offers Approve once and Deny, named for the agent and the thing, and no third answer', () => {
    const { act, log } = actions();
    const body = approvalsBody([approval()], true, false, act);
    expect(names(body)).toEqual(['Approve once agent:gr_x: delete n1', 'Deny agent:gr_x: delete n1']);
    buttons(body).forEach(press);
    expect(log).toEqual([`decide apr_${'0'.repeat(32)} approve`, `decide apr_${'0'.repeat(32)} deny`]);
  });

  it('says who, where and what, and when it runs out, and shows no command', () => {
    const text = textOf(approvalsBody([approval()], true, false, actions().act));
    expect(text).toContain('agent:gr_x asks to do this in file_a');
    expect(text).toContain('delete n1');
    expect(text).toContain('runs out 2023-11-14 22:18 UTC');
  });

  it('has no buttons for a row whose answer is out, and says when nothing waits', () => {
    expect(buttons(approvalsBody([approval({ busy: true })], true, false, actions().act))).toEqual([]);
    expect(textOf(approvalsBody([], true, false, actions().act))).toContain('Nothing is waiting for you.');
    expect(textOf(approvalsBody([], false, false, actions().act))).not.toContain('Nothing is waiting');
  });
});

describe('what comes from a server stays text', () => {
  const hostile = '<img src=x onerror=alert(1)>';
  it('is only ever a text node or an attribute value, never an element or an attribute name', () => {
    const { act } = actions();
    const tree = [...agentsBody([grant({ label: hostile })], true, false, act), ...approvalsBody([approval({ actor: hostile, file: hostile, kind: hostile, nodeId: hostile })], true, false, act)];
    const tags = new Set(findAll(tree, () => true).map((n) => n.tag));
    expect([...tags].sort()).toEqual(['button', 'div', 'fieldset', 'input', 'label', 'legend', 'li', 'p', 'span', 'ul']);
    for (const n of findAll(tree, () => true)) for (const name of Object.keys(n.attrs)) expect(name).toMatch(/^[a-z-]+$/);
    expect(textOf(tree)).toContain('<img src=x onerror=alert(1)>');
  });
});

describe('the words on the screens', () => {
  it('use none of the words the glossary avoids', () => {
    const { act } = actions();
    const all = [
      ...accessView(view({ approvals: [approval()], grants: [grant()] }), act),
      ...dialogView(view({ screen: 'agents', grants: [grant(), grant({ id: 'gr_bbbbbbbbbbbbbbbbbbbb', status: 'active' }), grant({ id: 'gr_cccccccccccccccccccc', status: 'revoked', idp: 'failed', reason: 'person_disabled' })], notice: '' }), act),
      ...dialogView(view({ screen: 'approvals', approvals: [approval()] }), act),
      ...dialogView(view({ screen: 'agents', failed: true }), act),
      ...dialogView(view({ screen: 'approvals', loaded: true }), act),
    ];
    const texts = [textOf(all), ...findAll(all, (n) => 'aria-label' in n.attrs).map((n) => n.attrs['aria-label']!)].join(' ');
    // `person_disabled` reads "the person was disabled"; none of these are a word a person reads on a screen of this product.
    for (const word of ['user', 'users', 'account', 'accounts', 'session', 'sessions', 'scope', 'scopes', 'permission', 'permissions', 'token', 'tokens', 'bot', 'bots', 'assistant', 'team', 'organization']) {
      expect(texts, word).not.toMatch(new RegExp(`\\b${word}\\b`, 'i'));
    }
  });
});
