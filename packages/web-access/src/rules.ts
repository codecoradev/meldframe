// The rules of the two screens, as plain functions of plain data, so a test reads each one: what the three tier lines say, how a
// cap is picked, which buttons a row has, in which order the rows stand and when an approval is gone. They are the rules of the
// app layer's access screens (`meldframe-app-access`, ADR-0022 slice 18) written for the web client until it is replaced
// (E8.6): the words and the rules are the same, and the app layer's tests are the reference for each of them.

export type Tier = 'read' | 'change' | 'delete';
/** The tiers in their order, with the word each has on the wire. */
export const TIERS: readonly Tier[] = ['read', 'change', 'delete'];

export type GrantStatus = 'pending' | 'active' | 'revoked';
export type IdpRevoke = 'none' | 'queued' | 'confirmed' | 'failed' | 'cancelled';
export type RevokeReason = 'revoked' | 'denied' | 'person_disabled';
export type GrantAction = 'approve' | 'deny' | 'revoke' | 'allowAgain' | 'retryRevoke';
export type ApprovalDecision = 'approve' | 'deny';

/** An agent's grant as a row of the Connected agents screen. */
export interface Grant {
  id: string;
  /** The client's name, made safe; its id when it has none. */
  label: string;
  status: GrantStatus;
  /** What the grant holds (what an active grant shows). */
  cap: Tier[];
  /** What the person is picking for Approve or Allow again; Read only until they pick more. */
  chosen: Tier[];
  createdAt: number;
  lastUsedAt: number | null;
  revokedAt: number | null;
  reason: RevokeReason | null;
  idp: IdpRevoke;
  /** A decision on this row is out: it has no buttons until the answer comes. */
  busy: boolean;
}

/** One thing an agent waits for the person to allow. It never carries the command, a name or a text. */
export interface Approval {
  id: string;
  actor: string;
  file: string;
  kind: string;
  nodeId: string;
  createdAt: number;
  expiresAt: number;
  busy: boolean;
}

/** What each tier lets an agent do, in the order of the tiers. */
const LINES: Record<Tier, string> = {
  read: 'See your designs (Read)',
  change: 'Create and change designs; changes can be reverted (Change)',
  delete: 'Delete frames and large parts of a design; you are asked first unless you change that in Meldframe (Delete)',
};

export interface TierLine {
  tier: Tier;
  text: string;
  granted: boolean;
  /** The person cannot switch it: Read is always in, and the cap of an active grant changes only by ending it. */
  locked: boolean;
}

/** Whether the person picks the cap of a grant in this status (Approve and Allow again take it). */
export const choosable = (status: GrantStatus): boolean => status !== 'active';

/** The three lines of a grant, in the order of the tiers: the picked cap while it is being picked, else the cap it holds. */
export function tierLines(g: Pick<Grant, 'status' | 'cap' | 'chosen'>): TierLine[] {
  const pick = choosable(g.status);
  const view = pick ? g.chosen : g.cap;
  return TIERS.map((tier) => ({ tier, text: LINES[tier], granted: view.includes(tier), locked: !pick || tier === 'read' }));
}

/** The cap after the person switches `tier`: the tiers are independent (Delete does not need Change) and Read is always in. */
export function pickTier(chosen: readonly Tier[], tier: Tier): Tier[] {
  if (tier === 'read') return TIERS.filter((t) => chosen.includes(t) || t === 'read');
  const has = chosen.includes(tier);
  return TIERS.filter((t) => t === 'read' || (t === tier ? !has : chosen.includes(t)));
}

/** The buttons of a grant: Approve and Deny while pending, Revoke while active, Allow again (and Retry when the provider gave up) once ended; none while a decision is out. */
export function grantButtons(g: Pick<Grant, 'status' | 'idp' | 'busy'>): GrantAction[] {
  if (g.busy) return [];
  if (g.status === 'pending') return ['approve', 'deny'];
  if (g.status === 'active') return ['revoke'];
  return g.idp === 'failed' ? ['allowAgain', 'retryRevoke'] : ['allowAgain'];
}

/** The answers of an approval: Approve once and Deny, and no third; none while one is out. */
export const approvalButtons = (a: Pick<Approval, 'busy'>): ApprovalDecision[] => (a.busy ? [] : ['approve', 'deny']);

const rank = (s: GrantStatus): number => (s === 'pending' ? 0 : s === 'active' ? 1 : 2);

/** The order of the screen: pending, then active, then ended; the newest first in each, the id breaking a tie. */
export function orderGrants(rows: readonly Grant[]): Grant[] {
  return [...rows].sort((a, b) => rank(a.status) - rank(b.status) || b.createdAt - a.createdAt || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
}

/** An approval is shown until its time, whether the server has said it ran out or not. */
export const approvalLive = (a: Pick<Approval, 'expiresAt'>, now: number): boolean => a.expiresAt > now;

/** The approvals to show at `now`: the live ones, oldest first. */
export function liveApprovals(rows: readonly Approval[], now: number): Approval[] {
  return rows.filter((a) => approvalLive(a, now)).sort((a, b) => a.createdAt - b.createdAt || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
}

/** The words of a grant's state for the row. */
export function statusWords(g: Pick<Grant, 'status' | 'reason' | 'idp'>): string {
  if (g.status === 'pending') return 'Waiting for you';
  if (g.status === 'active') return 'Allowed';
  const how = g.reason === 'denied' ? 'Denied' : g.reason === 'person_disabled' ? 'Ended: the person was disabled' : 'Revoked';
  const idp = g.idp === 'queued' ? ' The sign-in provider is still being told.' : g.idp === 'failed' ? ' The sign-in provider could not be told; try again.' : '';
  return how + '.' + idp;
}
