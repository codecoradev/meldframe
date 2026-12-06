// What the screens share: the classes of a button, the one way a time is written, and the actions a screen can ask for.
// The classes are whole names from the token classes (never a literal), the focus ring and the disabled look are the chrome's.

import { ring, disabled as off } from '@meldframe/web-chrome/focus';
import type { ApprovalDecision, GrantAction, Tier } from './rules';
import { h, type VNode } from './vnode';

const base = `${ring} ${off} h-(--mf-size-control-md) shrink-0 rounded-md px-3 text-small font-medium`;
export const secondary = `${base} border border-border bg-surface text-text hov:bg-control act:bg-control`;
export const primary = `${base} bg-accent-strong text-on-accent hov:bg-accent-hover act:bg-accent-pressed`;
export const danger = `${base} bg-danger-strong text-on-accent hov:bg-danger-hover act:bg-danger-pressed`;

/** A time of the server, which counts milliseconds, as a person reads it: UTC, to the minute, so it reads the same everywhere. */
export function when(ms: number): string {
  const d = new Date(ms);
  return Number.isNaN(d.getTime()) ? '' : `${d.toISOString().slice(0, 16).replace('T', ' ')} UTC`;
}

/** What a person can do on either screen: the host turns each into a call and a redraw. */
export interface Actions {
  open(screen: 'agents' | 'approvals'): void;
  close(): void;
  pick(id: string, tier: Tier): void;
  grant(id: string, action: GrantAction): void;
  decide(id: string, decision: ApprovalDecision): void;
  signOut(): void;
}

/** A button whose name is its words and the name of what it is about ("Revoke Design Agent"). */
export function button(key: string, words: string, about: string, style: string, click: () => void): VNode {
  return h('button', { type: 'button', 'data-key': key, 'aria-label': about ? `${words} ${about}` : words, class: style, on: { click } }, words);
}
