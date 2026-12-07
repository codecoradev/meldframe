// The Connected agents screen: every agent that asked to work in the person's designs, as a row with its state, the three tier
// lines and the buttons its state allows (Approve and Deny, Revoke, Allow again, Retry). The cap is picked on the lines while a
// grant is pending or ended and shown, locked, while it is active, because it changes only by ending the grant.

import { grantButtons, statusWords, tierLines, type Grant, type GrantAction } from './rules';
import { button, danger, primary, secondary, when, type Actions } from './ui';
import { h, type VNode } from './vnode';

const WORDS: Record<GrantAction, [string, string]> = {
  approve: ['Approve', primary],
  deny: ['Deny', secondary],
  revoke: ['Revoke', danger],
  allowAgain: ['Allow again', primary],
  retryRevoke: ['Retry telling the sign-in provider', secondary],
};

function lines(g: Grant, act: Actions): VNode {
  return h(
    'fieldset',
    { class: 'm-0 flex min-w-0 flex-col gap-1 border-0 p-0' },
    h('legend', { class: 'p-0 pb-1 text-small font-medium text-text-secondary' }, g.status === 'active' ? 'What this agent may do' : 'What this agent may do, if you allow it'),
    ...tierLines(g).map((l) =>
      h(
        'label',
        { class: 'flex items-start gap-2 text-small text-text' },
        h('input', {
          type: 'checkbox',
          'data-key': `tier-${g.id}-${l.tier}`,
          'data-tier': l.tier,
          checked: l.granted,
          disabled: l.locked || g.busy,
          class: 'mt-0.5 shrink-0',
          on: { change: () => act.pick(g.id, l.tier) },
        }),
        h('span', {}, l.text),
      ),
    ),
  );
}

/** One agent. Its buttons are named for it, so a list of rows has a distinct name for each. */
export function grantRow(g: Grant, act: Actions): VNode {
  const times = [`Asked ${when(g.createdAt)}`, g.lastUsedAt === null ? '' : `Last used ${when(g.lastUsedAt)}`, g.revokedAt === null ? '' : `Ended ${when(g.revokedAt)}`].filter(Boolean);
  return h(
    'li',
    { 'data-key': `grant-${g.id}`, 'data-status': g.status, 'data-busy': g.busy, class: 'flex flex-col gap-2 rounded-md border border-border bg-surface p-3' },
    h('div', { class: 'flex items-baseline justify-between gap-3' }, h('span', { class: 'min-w-0 font-semibold wrap-anywhere text-text-strong' }, g.label), h('span', { 'data-testid': 'grant-state', class: 'shrink-0 text-small text-text-secondary' }, statusWords(g))),
    h('p', { class: 'm-0 text-caption text-text-muted' }, times.join(' · ')),
    lines(g, act),
    h(
      'div',
      { class: 'flex flex-wrap justify-end gap-2' },
      ...grantButtons(g).map((a) => button(`${a}-${g.id}`, WORDS[a][0], g.label, WORDS[a][1], () => act.grant(g.id, a))),
    ),
  );
}

/** The body of the screen for the rows, or the words for an empty or a failed list. */
export function agentsBody(rows: readonly Grant[], loaded: boolean, failed: boolean, act: Actions): VNode[] {
  return [
    h('p', { class: 'm-0 text-text-secondary' }, 'An agent asks before it works in your designs. It holds only what you allow, and you can end that at any time.'),
    failed && h('p', { 'data-testid': 'list-failed', class: 'm-0 text-small text-danger-text' }, 'The list could not be loaded. It is asked for again every few seconds.'),
    loaded && !failed && rows.length === 0 && h('p', { 'data-testid': 'list-empty', class: 'm-0 text-small text-text-muted' }, 'No agent has asked to work in your designs yet.'),
    rows.length > 0 && h('ul', { 'data-testid': 'grants', class: 'm-0 flex list-none flex-col gap-2 p-0' }, ...rows.map((g) => grantRow(g, act))),
  ].filter((n): n is VNode => n !== false);
}
