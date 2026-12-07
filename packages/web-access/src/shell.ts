// How the screens meet the editor: a small bar of three buttons in a corner of the page (Approvals with the number waiting,
// Connected agents, Sign out) and, while one screen is open, a dialog above the page with that screen in it. The editor itself
// is not touched: the bar is drawn into an element of its own beside the editor's.

import { approvalsBody } from './approvals';
import { agentsBody } from './agents';
import type { View } from './controller';
import { button, secondary, type Actions } from './ui';
import { h, type VNode } from './vnode';

export const OPENERS = { agents: 'open-agents', approvals: 'open-approvals' } as const;
export const CLOSE_KEY = 'access-close';
const TITLE = { agents: 'Connected agents', approvals: 'Approvals' } as const;

const notice = (text: string): VNode => h('div', { role: 'status', 'aria-live': 'polite', 'data-testid': 'access-notice', class: text ? 'rounded-md bg-danger-bg p-3 text-small text-danger-text' : 'hidden' }, text);

/** The bar: the way into each screen, and out. */
export function barView(v: View, act: Actions): VNode {
  const waiting = v.approvals.length;
  const asking = v.grants.filter((g) => g.status === 'pending').length;
  return h(
    'nav',
    { 'aria-label': 'Access', 'data-testid': 'access-bar', class: 'fixed bottom-3 left-3 z-30 flex items-center gap-2 rounded-lg border border-border bg-surface-raised p-1 font-sans shadow-float' },
    button(OPENERS.approvals, waiting > 0 ? `Approvals (${waiting})` : 'Approvals', '', secondary, () => act.open('approvals')),
    button(OPENERS.agents, asking > 0 ? `Connected agents (${asking} waiting)` : 'Connected agents', '', secondary, () => act.open('agents')),
    h('button', { type: 'button', 'data-key': 'sign-out', disabled: v.signingOut, class: secondary, on: { click: act.signOut } }, 'Sign out'),
  );
}

/** The open screen as a dialog, or nothing. */
export function dialogView(v: View, act: Actions): VNode[] {
  if (v.screen === 'none') return [];
  const body = v.screen === 'agents' ? agentsBody(v.grants, v.loaded, v.failed, act) : approvalsBody(v.approvals, v.loaded, v.failed, act);
  return [
    h('div', { class: 'fixed inset-0 z-40 bg-scrim', on: { click: act.close } }),
    h(
      'div',
      { class: 'pointer-events-none fixed inset-0 z-50 grid place-items-center p-8' },
      h(
        'section',
        {
          role: 'dialog',
          'aria-modal': true,
          'aria-labelledby': 'access-title',
          'data-testid': `screen-${v.screen}`,
          class: 'pointer-events-auto flex max-h-full w-full max-w-xl flex-col gap-3 overflow-auto rounded-lg border border-border bg-surface-raised p-5 font-sans text-body text-text shadow-popover',
        },
        h('div', { class: 'flex items-center justify-between gap-3' }, h('h2', { id: 'access-title', class: 'm-0 text-heading font-semibold text-text-strong' }, TITLE[v.screen]), button(CLOSE_KEY, 'Close', '', secondary, act.close)),
        notice(v.notice),
        ...body,
      ),
    ),
  ];
}

/** Everything the host draws: the bar, and the dialog when a screen is open (the notice of a failed sign-out stands over the bar). */
export function accessView(v: View, act: Actions): VNode[] {
  if (!v.available) return [];
  return [...(v.screen === 'none' && v.notice ? [notice(v.notice)] : []), barView(v, act), ...dialogView(v, act)];
}
