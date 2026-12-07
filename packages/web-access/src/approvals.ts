// The approvals panel: what an agent is waiting for the person to allow. A row says who, in which file, what kind of change
// and what it is about, and offers two answers, Approve once and Deny. There is no third: nothing here lets an agent do more
// than the one thing it asked for, and an answer is for that one thing only.

import { approvalButtons, type Approval } from './rules';
import { button, primary, secondary, when, type Actions } from './ui';
import { h, type VNode } from './vnode';

/** One request. The buttons are named for the agent and the thing, so a list of rows has a distinct name for each. */
export function approvalRow(a: Approval, act: Actions): VNode {
  const about = `${a.actor}: ${a.kind} ${a.nodeId}`;
  return h(
    'li',
    { 'data-key': `approval-${a.id}`, 'data-busy': a.busy, class: 'flex flex-col gap-2 rounded-md border border-border bg-surface p-3' },
    h('p', { class: 'm-0 wrap-anywhere text-text' }, h('span', { class: 'font-semibold text-text-strong' }, a.actor), ' asks to do this in ', h('span', { class: 'font-semibold text-text-strong' }, a.file), ':'),
    h('p', { class: 'm-0 wrap-anywhere text-small text-text-secondary' }, `${a.kind} ${a.nodeId}`),
    h('p', { class: 'm-0 text-caption text-text-muted' }, `Asked ${when(a.createdAt)} · runs out ${when(a.expiresAt)}`),
    h(
      'div',
      { class: 'flex flex-wrap justify-end gap-2' },
      ...approvalButtons(a).map((d) => (d === 'approve' ? button(`approve-${a.id}`, 'Approve once', about, primary, () => act.decide(a.id, 'approve')) : button(`deny-${a.id}`, 'Deny', about, secondary, () => act.decide(a.id, 'deny')))),
    ),
  );
}

/** The body of the panel for the live rows. */
export function approvalsBody(rows: readonly Approval[], loaded: boolean, failed: boolean, act: Actions): VNode[] {
  return [
    h('p', { class: 'm-0 text-text-secondary' }, 'These agents were stopped before something that needs your answer. Approve once lets the agent do that one thing; Deny keeps it refused.'),
    failed && h('p', { 'data-testid': 'list-failed', class: 'm-0 text-small text-danger-text' }, 'The list could not be loaded. It is asked for again every few seconds.'),
    loaded && !failed && rows.length === 0 && h('p', { 'data-testid': 'list-empty', class: 'm-0 text-small text-text-muted' }, 'Nothing is waiting for you.'),
    rows.length > 0 && h('ul', { 'data-testid': 'approvals', class: 'm-0 flex list-none flex-col gap-2 p-0' }, ...rows.map((a) => approvalRow(a, act))),
  ].filter((n): n is VNode => n !== false);
}
