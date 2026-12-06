import { describe, expect, it } from 'vitest';
import { approvalButtons, approvalLive, grantButtons, liveApprovals, orderGrants, pickTier, statusWords, tierLines, type Approval, type Grant, type Tier } from './rules';

const grant = (over: Partial<Grant> = {}): Grant => ({
  id: 'gr_aaaaaaaaaaaaaaaaaaaa',
  label: 'Design Agent',
  status: 'pending',
  cap: ['read'],
  chosen: ['read'],
  createdAt: 1000,
  lastUsedAt: null,
  revokedAt: null,
  reason: null,
  idp: 'none',
  busy: false,
  ...over,
});
const approval = (over: Partial<Approval> = {}): Approval => ({ id: 'apr_' + '0'.repeat(32), actor: 'agent:gr_x', file: 'file_a', kind: 'delete', nodeId: 'n1', createdAt: 1000, expiresAt: 5000, busy: false, ...over });

describe('the three tier lines', () => {
  it('say what each tier lets an agent do, in the order Read, Change, Delete', () => {
    const lines = tierLines(grant());
    expect(lines.map((l) => l.tier)).toEqual(['read', 'change', 'delete']);
    expect(lines.map((l) => l.text)).toEqual([
      'See your designs (Read)',
      'Create and change designs; changes can be reverted (Change)',
      'Delete frames and large parts of a design; you are asked first unless you change that in Meldframe (Delete)',
    ]);
  });

  it('show the cap being picked while a grant is pending or ended, with Read always in and locked', () => {
    for (const status of ['pending', 'revoked'] as const) {
      const lines = tierLines(grant({ status, chosen: ['read', 'delete'], cap: ['read', 'change'] }));
      expect(lines.map((l) => l.granted)).toEqual([true, false, true]);
      expect(lines.map((l) => l.locked)).toEqual([true, false, false]);
    }
  });

  it('show the cap an active grant holds, every line locked: the cap changes only by ending the grant', () => {
    const lines = tierLines(grant({ status: 'active', cap: ['read', 'change'], chosen: ['read', 'delete'] }));
    expect(lines.map((l) => l.granted)).toEqual([true, true, false]);
    expect(lines.every((l) => l.locked)).toBe(true);
  });
});

describe('pickTier', () => {
  it('switches a tier on and off on its own: Delete does not need Change', () => {
    expect(pickTier(['read'], 'delete')).toEqual(['read', 'delete']);
    expect(pickTier(['read', 'delete'], 'delete')).toEqual(['read']);
    expect(pickTier(['read'], 'change')).toEqual(['read', 'change']);
    expect(pickTier(['read', 'change', 'delete'], 'change')).toEqual(['read', 'delete']);
  });

  it('keeps Read in, whatever is asked, and keeps the tiers in their order', () => {
    expect(pickTier(['read', 'change'], 'read')).toEqual(['read', 'change']);
    expect(pickTier([], 'read')).toEqual(['read']);
    expect(pickTier(['delete'] as Tier[], 'change')).toEqual(['read', 'change', 'delete']);
  });
});

describe('the buttons', () => {
  it('are Approve and Deny while pending, Revoke while active, Allow again once ended', () => {
    expect(grantButtons(grant({ status: 'pending' }))).toEqual(['approve', 'deny']);
    expect(grantButtons(grant({ status: 'active' }))).toEqual(['revoke']);
    expect(grantButtons(grant({ status: 'revoked' }))).toEqual(['allowAgain']);
  });

  it('add Retry only when the sign-in provider could not be told', () => {
    for (const idp of ['none', 'queued', 'confirmed', 'cancelled'] as const) expect(grantButtons(grant({ status: 'revoked', idp }))).toEqual(['allowAgain']);
    expect(grantButtons(grant({ status: 'revoked', idp: 'failed' }))).toEqual(['allowAgain', 'retryRevoke']);
    expect(grantButtons(grant({ status: 'active', idp: 'failed' }))).toEqual(['revoke']);
  });

  it('are none while a decision is out, for a grant and for an approval', () => {
    for (const status of ['pending', 'active', 'revoked'] as const) expect(grantButtons(grant({ status, busy: true }))).toEqual([]);
    expect(approvalButtons(approval({ busy: true }))).toEqual([]);
  });

  it('are Approve once and Deny for an approval, and no third', () => {
    expect(approvalButtons(approval())).toEqual(['approve', 'deny']);
  });
});

describe('the order of the rows', () => {
  it('is pending, then active, then ended, the newest first in each, the id breaking a tie', () => {
    const rows = [
      grant({ id: 'gr_bbbbbbbbbbbbbbbbbbbb', status: 'revoked', createdAt: 900 }),
      grant({ id: 'gr_cccccccccccccccccccc', status: 'active', createdAt: 100 }),
      grant({ id: 'gr_dddddddddddddddddddd', status: 'pending', createdAt: 1 }),
      grant({ id: 'gr_eeeeeeeeeeeeeeeeeeee', status: 'active', createdAt: 200 }),
      grant({ id: 'gr_ffffffffffffffffffff', status: 'pending', createdAt: 1 }),
    ];
    expect(orderGrants(rows).map((g) => g.id[3])).toEqual(['d', 'f', 'e', 'c', 'b']);
  });

  it('does not change the list it was given', () => {
    const rows = [grant({ status: 'revoked' }), grant({ id: 'gr_bbbbbbbbbbbbbbbbbbbb', status: 'pending' })];
    orderGrants(rows);
    expect(rows[0]!.status).toBe('revoked');
  });
});

describe('approvals over time', () => {
  it('are live until their time and not at it, whether or not the server said they ran out', () => {
    expect(approvalLive(approval({ expiresAt: 5000 }), 4999)).toBe(true);
    expect(approvalLive(approval({ expiresAt: 5000 }), 5000)).toBe(false);
    expect(approvalLive(approval({ expiresAt: 5000 }), 9000)).toBe(false);
  });

  it('are shown oldest first, and only the live ones', () => {
    const rows = [approval({ id: 'apr_' + 'b'.repeat(32), createdAt: 20 }), approval({ id: 'apr_' + 'a'.repeat(32), createdAt: 10, expiresAt: 100 }), approval({ id: 'apr_' + 'c'.repeat(32), createdAt: 10 })];
    expect(liveApprovals(rows, 150).map((a) => a.id[4])).toEqual(['c', 'b']);
  });
});

describe('the words of a state', () => {
  it('say who decided and what is still owed to the sign-in provider', () => {
    expect(statusWords(grant({ status: 'pending' }))).toBe('Waiting for you');
    expect(statusWords(grant({ status: 'active' }))).toBe('Allowed');
    expect(statusWords(grant({ status: 'revoked', reason: 'denied' }))).toBe('Denied.');
    expect(statusWords(grant({ status: 'revoked', reason: 'revoked' }))).toBe('Revoked.');
    expect(statusWords(grant({ status: 'revoked', reason: 'person_disabled' }))).toBe('Ended: the person was disabled.');
    expect(statusWords(grant({ status: 'revoked', reason: 'revoked', idp: 'queued' }))).toContain('still being told');
    expect(statusWords(grant({ status: 'revoked', reason: 'revoked', idp: 'failed' }))).toContain('try again');
  });
});
