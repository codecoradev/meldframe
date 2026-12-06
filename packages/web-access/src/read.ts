// What the two list routes answer, read strictly into the rows of the screens. A body that is not the server's (a field of the
// wrong type, an id of the wrong shape, a time past 2^53 - 1, more rows than the server keeps) is a failed read and nothing of it
// is kept; a row the page does not understand grants nothing extra and shows nothing (an unknown state leaves it out, an unknown
// tier word counts for nothing, a cap with none is Read only). Every text of the server is made safe and cut here, once, by the
// helper the page gives (the app layer's `displayText`): nothing later draws a raw text.
//
// The field names are the server's (`meldframe-http-grants` `wire.rs`, `meldframe-http-approvals` `wire.rs`): `cap`, `createdAt`,
// `lastUsedAt`, `revokedAt` for a grant. The app layer's reader of slice 18 expects other names for them (`tierCap`,
// `createdAtMs`, `lastUsedMs`, `revokedAtMs`), which do not match what the routes send.

import { approvalLive, orderGrants, type Approval, type Grant, type GrantStatus, type IdpRevoke, type RevokeReason, type Tier, TIERS } from './rules';

/** Makes a text of the server safe to show and at most `max` characters; an empty answer means nothing was left to show. */
export type Safe = (raw: string, max: number) => string;

export const MAX_GRANTS = 200;
export const MAX_APPROVALS = 100;
const MAX_SAFE = Number.MAX_SAFE_INTEGER;
const GRANT_ID = /^gr_[a-z2-7]{20}$/;
const APPROVAL_ID = /^apr_[0-9a-f]{32}$/;
const STATUSES: readonly GrantStatus[] = ['pending', 'active', 'revoked'];
const IDP: readonly IdpRevoke[] = ['queued', 'confirmed', 'failed', 'cancelled'];
const REASONS: readonly RevokeReason[] = ['denied', 'person_disabled'];

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === 'object' && v !== null && !Array.isArray(v);
const word = <T extends string>(list: readonly T[], v: unknown): T | undefined => list.find((w) => w === v);

/** A required whole number from 0 to 2^53 - 1, or undefined. */
const time = (v: unknown): number | undefined => (typeof v === 'number' && Number.isInteger(v) && v >= 0 && v <= MAX_SAFE ? v : undefined);
/** An optional time: absent or null is null, a bad one is undefined. */
const maybeTime = (v: unknown): number | null | undefined => (v === undefined || v === null ? null : time(v));

function rowsOf(text: string, key: string, max: number): Obj[] | null {
  let body: unknown;
  try {
    body = JSON.parse(text);
  } catch {
    return null;
  }
  const list = Array.isArray(body) ? body : isObj(body) ? body[key] : undefined;
  return Array.isArray(list) && list.length <= max && list.every(isObj) ? (list as Obj[]) : null;
}

/** The tiers a cap names, in their order; a word that is no tier counts for nothing, and none at all is Read only. */
function capOf(v: unknown): Tier[] | null {
  if (!Array.isArray(v) || !v.every((w) => typeof w === 'string')) return null;
  const tiers = TIERS.filter((t) => v.includes(t));
  return tiers.length ? tiers : ['read'];
}

/** The rows of a 200 body of `GET /v1/grants` in the order of the screen, carrying over what the person was picking and the decisions still out from `old`. Null for a body that is not the server's. */
export function readGrants(text: string, old: readonly Grant[], safe: Safe): Grant[] | null {
  const items = rowsOf(text, 'grants', MAX_GRANTS);
  if (!items) return null;
  const rows: Grant[] = [];
  for (const o of items) {
    const { id, state, label } = o;
    const created = time(o.createdAt);
    const used = maybeTime(o.lastUsedAt);
    const revoked = maybeTime(o.revokedAt);
    const cap = capOf(o.cap);
    if (typeof id !== 'string' || !GRANT_ID.test(id) || typeof state !== 'string' || created === undefined || used === undefined || revoked === undefined || !cap) return null;
    if (label !== undefined && label !== null && typeof label !== 'string') return null;
    if (o.revokeReason !== undefined && o.revokeReason !== null && typeof o.revokeReason !== 'string') return null;
    if (o.idpRevoke !== undefined && o.idpRevoke !== null && typeof o.idpRevoke !== 'string') return null;
    const status = word(STATUSES, state);
    if (!status || rows.some((r) => r.id === id)) continue;
    const before = old.find((r) => r.id === id);
    const named = typeof label === 'string' ? safe(label, 128) : '';
    rows.push({
      id,
      label: named || id,
      status,
      cap,
      // What the person was picking stays while the row is one whose cap is picked; otherwise Read only.
      chosen: before && status !== 'active' && before.status !== 'active' ? before.chosen : ['read'],
      createdAt: created,
      lastUsedAt: used,
      revokedAt: revoked,
      reason: status === 'revoked' ? (word(REASONS, o.revokeReason) ?? 'revoked') : null,
      idp: status === 'revoked' ? (word(IDP, o.idpRevoke) ?? 'none') : 'none',
      busy: before?.busy ?? false,
    });
  }
  return orderGrants(rows);
}

/** The rows to show for a 200 body of `GET /v1/approvals` at `now`: pending, not yet run out, oldest first. Null for a body that is not the server's. */
export function readApprovals(text: string, now: number, old: readonly Approval[], safe: Safe): Approval[] | null {
  const items = rowsOf(text, 'approvals', MAX_APPROVALS);
  if (!items) return null;
  const rows: Approval[] = [];
  for (const o of items) {
    const { id, actor, file, kind, nodeId, state } = o;
    const created = time(o.createdAt);
    const expires = time(o.expiresAt);
    if (typeof id !== 'string' || !APPROVAL_ID.test(id) || created === undefined || expires === undefined) return null;
    if (typeof actor !== 'string' || typeof file !== 'string' || typeof kind !== 'string' || typeof nodeId !== 'string' || typeof state !== 'string') return null;
    if (state !== 'pending' || !approvalLive({ expiresAt: expires }, now) || rows.some((r) => r.id === id)) continue;
    const row = { actor: safe(actor, 128), file: safe(file, 128), kind: safe(kind, 64), nodeId: safe(nodeId, 128) };
    // A row that cleans to nothing cannot be shown safely, so it is not shown.
    if (Object.values(row).some((t) => t === '')) continue;
    rows.push({ id, ...row, createdAt: created, expiresAt: expires, busy: old.some((r) => r.id === id && r.busy) });
  }
  return rows.sort((a, b) => a.createdAt - b.createdAt || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
}
