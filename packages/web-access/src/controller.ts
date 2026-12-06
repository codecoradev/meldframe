// What the screens hold and what a press comes to. The rows come from the two list routes, asked again every `POLL_MS` (the
// server pushes nothing for these), and every change the person makes is a call to the server followed by a fresh list: the
// page keeps no answer of its own. A 401 from any call is "signed out" and ends everything; a decision that is out leaves its
// row with no buttons until the answer comes, so it is never sent twice; what the person was picking carries over a poll.

import type { Api, Reply } from './api';
import { readApprovals, readGrants, type Safe } from './read';
import { liveApprovals, pickTier, choosable, type Approval, type ApprovalDecision, type Grant, type GrantAction, type Tier } from './rules';
import { UNREACHED, refusalWords } from './words';

/** How often the lists are asked for again (the rule of the app layer's screens). */
export const POLL_MS = 5000;

export type Screen = 'none' | 'agents' | 'approvals';

export interface View {
  screen: Screen;
  grants: Grant[];
  /** The approvals still to show at this moment. */
  approvals: Approval[];
  /** A list has been read at least once. */
  loaded: boolean;
  /** The last read of a list failed. */
  failed: boolean;
  /** What the last refused or lost change said, until the next one. */
  notice: string;
  signingOut: boolean;
  /** False once the server has said this credential is not a person's (`person_required`): the screens are not for it and are not drawn. */
  available: boolean;
}

export interface Deps {
  api: Api;
  safe: Safe;
  now: () => number;
  /** A timer: `later(fn, ms)` returns what `cancel` takes. */
  later: (fn: () => void, ms: number) => unknown;
  cancel: (timer: unknown) => void;
  /** The server said this page is no longer signed in (or the person signed out). */
  gone: () => void;
  /** Something the view shows changed. */
  changed: () => void;
}

export interface Access {
  view(): View;
  start(): void;
  stop(): void;
  open(screen: 'agents' | 'approvals'): void;
  close(): void;
  pick(id: string, tier: Tier): void;
  grant(id: string, action: GrantAction): void;
  decide(id: string, decision: ApprovalDecision): void;
  signOut(): void;
  refresh(): Promise<void>;
}

export function createAccess(d: Deps): Access {
  let screen: Screen = 'none';
  let grants: Grant[] = [];
  let approvals: Approval[] = [];
  let loaded = false;
  let failed = false;
  let notice = '';
  let signingOut = false;
  let available = true;
  let timer: unknown;
  let running = false;

  const view = (): View => ({ screen, grants, approvals: liveApprovals(approvals, d.now()), loaded, failed, notice, signingOut, available });

  function gone() {
    access.stop();
    d.gone();
  }

  async function refresh(): Promise<void> {
    if (!running) return;
    const [g, a] = await Promise.all([d.api.grants(), d.api.approvals()]);
    if (!running) return;
    if (g.kind === 'signedOut' || a.kind === 'signedOut') return gone();
    // The server's own word that these routes are a person's and this credential is not: nothing here is for it, so stop asking.
    const notPerson = (r: Reply) => r.kind === 'refused' && r.code === 'person_required';
    if (notPerson(g) || notPerson(a)) {
      access.stop();
      available = false;
      return d.changed();
    }
    const gotGrants = g.kind === 'ok' ? readGrants(g.text, grants, d.safe) : null;
    const gotApprovals = a.kind === 'ok' ? readApprovals(a.text, d.now(), approvals, d.safe) : null;
    if (gotGrants) grants = gotGrants;
    if (gotApprovals) approvals = gotApprovals;
    failed = !gotGrants || !gotApprovals;
    loaded = true;
    d.changed();
  }

  function loop() {
    if (!running) return;
    void refresh().finally(() => {
      if (running) timer = d.later(loop, POLL_MS);
    });
  }

  /** Mark a row as having a decision out, make the call, say what came of it, and read the lists again. */
  async function decision(mark: (busy: boolean) => void, call: () => Promise<Reply>): Promise<void> {
    mark(true);
    notice = '';
    d.changed();
    const r = await call();
    mark(false);
    if (!running) return;
    if (r.kind === 'signedOut') return gone();
    notice = r.kind === 'refused' ? refusalWords(r.code) : r.kind === 'unavailable' ? UNREACHED : '';
    await refresh();
  }

  const mine = (id: string) => grants.find((g) => g.id === id);

  const access: Access = {
    view,
    refresh,
    start() {
      if (running) return;
      running = true;
      loop();
    },
    stop() {
      running = false;
      if (timer !== undefined) d.cancel(timer);
      timer = undefined;
    },
    open(s) {
      screen = s;
      d.changed();
    },
    close() {
      screen = 'none';
      d.changed();
    },
    pick(id, tier) {
      const g = mine(id);
      if (!g || g.busy || !choosable(g.status)) return;
      g.chosen = pickTier(g.chosen, tier);
      d.changed();
    },
    grant(id, action) {
      const g = mine(id);
      if (!g || g.busy) return;
      const call = (): Promise<Reply> => {
        switch (action) {
          case 'approve':
            return d.api.approve(id, g.chosen);
          case 'allowAgain':
            return d.api.allowAgain(id, g.chosen);
          case 'deny':
            return d.api.deny(id);
          case 'revoke':
            return d.api.revoke(id);
          case 'retryRevoke':
            return d.api.retryRevoke(id);
        }
      };
      void decision((b) => { const now = mine(id); if (now) now.busy = b; }, call);
    },
    decide(id, choice) {
      const a = approvals.find((x) => x.id === id);
      if (!a || a.busy) return;
      void decision((b) => { const now = approvals.find((x) => x.id === id); if (now) now.busy = b; }, () => d.api.decide(id, choice));
    },
    signOut() {
      if (signingOut) return;
      signingOut = true;
      notice = '';
      d.changed();
      void d.api.signOut().then((r) => {
        if (r.kind === 'ok' || r.kind === 'signedOut') return gone();
        signingOut = false;
        notice = r.kind === 'refused' ? refusalWords(r.code) : UNREACHED;
        d.changed();
      });
    },
  };
  return access;
}
