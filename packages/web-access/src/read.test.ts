import { describe, expect, it } from 'vitest';
import { MAX_APPROVALS, MAX_GRANTS, readApprovals, readGrants, type Safe } from './read';
import type { Grant } from './rules';

// Stands in for the app layer's text helper: cuts, and leaves nothing of a text that is only hidden characters.
const safe: Safe = (raw, max) => raw.replace(/[<>]/g, '').slice(0, max).trim();
const id = (c: string) => `gr_${c.repeat(20)}`;
const apr = (c: string) => `apr_${c.repeat(32)}`;
const g = (over: Record<string, unknown> = {}) => ({ id: id('a'), actor: 'agent:' + id('a'), label: 'Design Agent', state: 'pending', cap: ['read'], createdAt: 1000, lastUsedAt: null, revokedAt: null, revokeReason: null, idpRevoke: 'none', confirmedAt: null, idpAttempts: 0, idpNextAttemptAt: null, ...over });
const body = (rows: unknown[], key = 'grants') => JSON.stringify({ [key]: rows, total: rows.length });
const a = (over: Record<string, unknown> = {}) => ({ id: apr('a'), actor: 'agent:gr_x', file: 'file_a', kind: 'delete', nodeId: 'n1', state: 'pending', createdAt: 1000, expiresAt: 5000, ...over });

describe('readGrants', () => {
  it('reads the rows of the server by its own field names', () => {
    const rows = readGrants(body([g({ cap: ['read', 'change'], lastUsedAt: 1500, state: 'active' })]), [], safe)!;
    expect(rows).toHaveLength(1);
    expect(rows[0]).toMatchObject({ id: id('a'), label: 'Design Agent', status: 'active', cap: ['read', 'change'], createdAt: 1000, lastUsedAt: 1500, revokedAt: null, reason: null, idp: 'none', busy: false, chosen: ['read'] });
  });

  it('accepts the bare list as well as the object', () => {
    expect(readGrants(JSON.stringify([g()]), [], safe)).toHaveLength(1);
  });

  it('puts the rows in the order of the screen', () => {
    const rows = readGrants(body([g({ id: id('b'), state: 'revoked', createdAt: 9 }), g({ id: id('c'), state: 'pending', createdAt: 1 }), g({ id: id('d'), state: 'active', createdAt: 5 })]), [], safe)!;
    expect(rows.map((r) => r.status)).toEqual(['pending', 'active', 'revoked']);
  });

  it('reads an ended grant with its reason and the state of the call to the sign-in provider', () => {
    const [r] = readGrants(body([g({ state: 'revoked', revokedAt: 2000, revokeReason: 'denied', idpRevoke: 'failed' })]), [], safe)!;
    expect(r).toMatchObject({ status: 'revoked', reason: 'denied', idp: 'failed', revokedAt: 2000 });
    const [plain] = readGrants(body([g({ state: 'revoked', revokeReason: null })]), [], safe)!;
    expect(plain).toMatchObject({ reason: 'revoked', idp: 'none' });
    // A word nobody here knows reads as the one that offers no button.
    const [odd] = readGrants(body([g({ state: 'revoked', revokeReason: 'x', idpRevoke: 'y' })]), [], safe)!;
    expect(odd).toMatchObject({ reason: 'revoked', idp: 'none' });
  });

  it('gives an agent that has no name its id, and cleans a name that has hidden or markup characters', () => {
    expect(readGrants(body([g({ label: null })]), [], safe)![0]!.label).toBe(id('a'));
    expect(readGrants(body([g({ label: '<b>x</b>' })]), [], safe)![0]!.label).toBe('bx/b');
    expect(readGrants(body([g({ label: '<>' })]), [], safe)![0]!.label).toBe(id('a'));
  });

  it('grants nothing extra: an unknown tier counts for nothing and an empty cap is Read only', () => {
    expect(readGrants(body([g({ cap: ['admin', 'delete'] })]), [], safe)![0]!.cap).toEqual(['delete']);
    expect(readGrants(body([g({ cap: [] })]), [], safe)![0]!.cap).toEqual(['read']);
    expect(readGrants(body([g({ cap: ['admin'] })]), [], safe)![0]!.cap).toEqual(['read']);
  });

  it('leaves out a row whose state it does not know, and a repeated id', () => {
    expect(readGrants(body([g({ state: 'weird' })]), [], safe)).toEqual([]);
    expect(readGrants(body([g(), g({ label: 'Again' })]), [], safe)).toHaveLength(1);
  });

  it('fails the whole read for a body that is not the server\'s', () => {
    const bad: unknown[] = [
      g({ id: 'gr_short' }),
      g({ id: id('A') }),
      g({ id: id('1') }),
      g({ state: 5 }),
      g({ cap: 'read' }),
      g({ cap: [1] }),
      g({ createdAt: -1 }),
      g({ createdAt: 1.5 }),
      g({ createdAt: '1000' }),
      g({ createdAt: 2 ** 53 }),
      g({ lastUsedAt: 'x' }),
      g({ revokedAt: 2 ** 53 }),
      g({ label: 7 }),
      g({ revokeReason: 7 }),
      g({ idpRevoke: {} }),
      'text',
      null,
    ];
    for (const row of bad) expect(readGrants(body([g(), row]), [], safe), JSON.stringify(row)).toBeNull();
    for (const text of ['', '{', 'nope', '{"grants":5}', '{}', '[1]', 'null']) expect(readGrants(text, [], safe), text).toBeNull();
  });

  it('refuses more rows than the server keeps', () => {
    // Valid, distinct ids: base 26 in the letters a to z.
    const gid = (i: number) => 'gr_' + [...i.toString(26).padStart(20, '0')].map((c) => String.fromCharCode(97 + parseInt(c, 26))).join('');
    const rows = (n: number) => Array.from({ length: n }, (_, i) => g({ id: gid(i) }));
    expect(readGrants(body(rows(MAX_GRANTS)), [], safe)).toHaveLength(MAX_GRANTS);
    expect(readGrants(body(rows(MAX_GRANTS + 1)), [], safe)).toBeNull();
  });

  it('carries over what the person was picking and a decision that is out, for a row that is still one whose cap is picked', () => {
    const old: Grant[] = [{ ...readGrants(body([g()]), [], safe)![0]!, chosen: ['read', 'delete'], busy: true }];
    const [again] = readGrants(body([g()]), old, safe)!;
    expect(again).toMatchObject({ chosen: ['read', 'delete'], busy: true });
    // Once it is active the choice is no longer shown and starts again if it ends.
    const [active] = readGrants(body([g({ state: 'active' })]), old, safe)!;
    expect(active!.chosen).toEqual(['read']);
    const [ended] = readGrants(body([g({ state: 'revoked' })]), [{ ...old[0]!, status: 'active' }], safe)!;
    expect(ended!.chosen).toEqual(['read']);
  });
});

describe('readApprovals', () => {
  it('reads the rows of the server', () => {
    const rows = readApprovals(body([a()], 'approvals'), 0, [], safe)!;
    expect(rows).toEqual([{ id: apr('a'), actor: 'agent:gr_x', file: 'file_a', kind: 'delete', nodeId: 'n1', createdAt: 1000, expiresAt: 5000, busy: false }]);
  });

  it('shows what is pending and has not run out, oldest first', () => {
    const rows = readApprovals(body([a({ id: apr('b'), createdAt: 20 }), a({ id: apr('c'), state: 'approved' }), a({ id: apr('d'), state: 'denied' }), a({ id: apr('e'), expiresAt: 100 }), a({ id: apr('f'), createdAt: 10 })], 'approvals'), 100, [], safe)!;
    expect(rows.map((r) => r.id[4])).toEqual(['f', 'b']);
  });

  it('drops an approval at its time, at the clock the answer came with, not when the server says so', () => {
    expect(readApprovals(body([a({ expiresAt: 5000 })], 'approvals'), 4999, [], safe)).toHaveLength(1);
    expect(readApprovals(body([a({ expiresAt: 5000 })], 'approvals'), 5000, [], safe)).toHaveLength(0);
  });

  it('leaves out a row that cleans to nothing, and keeps the others', () => {
    const rows = readApprovals(body([a({ file: '<>' }), a({ id: apr('b'), actor: '' })], 'approvals'), 0, [], safe)!;
    expect(rows).toEqual([]);
    expect(readApprovals(body([a({ file: '<>' }), a({ id: apr('b') })], 'approvals'), 0, [], safe)!.map((r) => r.id)).toEqual([apr('b')]);
  });

  it('fails the whole read for a body that is not the server\'s', () => {
    const bad: unknown[] = [a({ id: 'apr_x' }), a({ id: apr('A') }), a({ actor: 7 }), a({ kind: null }), a({ nodeId: undefined }), a({ state: 7 }), a({ createdAt: -1 }), a({ expiresAt: 2 ** 53 }), a({ expiresAt: 'x' }), 5];
    for (const row of bad) expect(readApprovals(body([a(), row], 'approvals'), 0, [], safe), JSON.stringify(row)).toBeNull();
    for (const text of ['', '{', '{"approvals":{}}', '7']) expect(readApprovals(text, 0, [], safe), text).toBeNull();
  });

  it('refuses more than the server lists, and counts a bad row beyond the list as a bad body', () => {
    const rows = (n: number) => Array.from({ length: n }, (_, i) => a({ id: `apr_${i.toString(16).padStart(32, '0')}` }));
    expect(readApprovals(body(rows(MAX_APPROVALS), 'approvals'), 0, [], safe)).toHaveLength(MAX_APPROVALS);
    expect(readApprovals(body(rows(MAX_APPROVALS + 1), 'approvals'), 0, [], safe)).toBeNull();
  });

  it('keeps a decision that is out across a read', () => {
    const [first] = readApprovals(body([a()], 'approvals'), 0, [], safe)!;
    const [second] = readApprovals(body([a()], 'approvals'), 0, [{ ...first!, busy: true }], safe)!;
    expect(second!.busy).toBe(true);
  });

  it('never keeps a field the server did not name for it: a command, a name or a text stays out', () => {
    const [row] = readApprovals(body([a({ command: { type: 'delete' }, name: 'secret', text: 'x', key: 'k' })], 'approvals'), 0, [], safe)!;
    expect(Object.keys(row!).sort()).toEqual(['actor', 'busy', 'createdAt', 'expiresAt', 'file', 'id', 'kind', 'nodeId']);
  });
});
