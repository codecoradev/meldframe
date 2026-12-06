import { describe, expect, it } from 'vitest';
import type { Api, Reply } from './api';
import { POLL_MS, createAccess, type Access } from './controller';
import { UNREACHED, refusalWords } from './words';

const id = (c: string) => `gr_${c.repeat(20)}`;
const apr = (c: string) => `apr_${c.repeat(32)}`;
const grantRow = (over: Record<string, unknown> = {}) => ({ id: id('a'), label: 'Design Agent', state: 'pending', cap: ['read'], createdAt: 1000, lastUsedAt: null, revokedAt: null, revokeReason: null, idpRevoke: 'none', ...over });
const approvalRow = (over: Record<string, unknown> = {}) => ({ id: apr('a'), actor: 'agent:gr_x', file: 'file_a', kind: 'delete', nodeId: 'n1', state: 'pending', createdAt: 1000, expiresAt: 100_000, ...over });
const ok = (text: string): Reply => ({ kind: 'ok', text });

// A server in a variable: the lists it would answer with, a log of the calls, and a hold on each call so a test can look between
// the press and the answer.
function world() {
  const w = {
    grants: ok(JSON.stringify({ grants: [grantRow()] })) as Reply,
    approvals: ok(JSON.stringify({ approvals: [approvalRow()] })) as Reply,
    answer: ok('{}') as Reply,
    calls: [] as string[],
    held: [] as (() => void)[],
    hold: false,
    now: 1000,
    timers: [] as { fn: () => void; ms: number; live: boolean }[],
    gone: 0,
    changed: 0,
  };
  const reply = async (name: string): Promise<Reply> => {
    w.calls.push(name);
    if (w.hold) await new Promise<void>((resolve) => w.held.push(resolve));
    return w.answer;
  };
  const api: Api = {
    grants: async () => {
      w.calls.push('grants');
      return w.grants;
    },
    approvals: async () => {
      w.calls.push('approvals');
      return w.approvals;
    },
    approve: (i, cap) => reply(`approve ${i} ${cap.join(',')}`),
    allowAgain: (i, cap) => reply(`allowAgain ${i} ${cap.join(',')}`),
    deny: (i) => reply(`deny ${i}`),
    revoke: (i) => reply(`revoke ${i}`),
    retryRevoke: (i) => reply(`retryRevoke ${i}`),
    decide: (i, d) => reply(`decide ${i} ${d}`),
    signOut: () => reply('signOut'),
  };
  const access = createAccess({
    api,
    safe: (raw, max) => raw.slice(0, max),
    now: () => w.now,
    later: (fn, ms) => {
      const t = { fn: () => { t.live = false; fn(); }, ms, live: true };
      w.timers.push(t);
      return t;
    },
    cancel: (t) => {
      (t as { live: boolean }).live = false;
    },
    gone: () => {
      w.gone += 1;
    },
    changed: () => {
      w.changed += 1;
    },
  });
  const settle = async () => {
    for (let i = 0; i < 20; i++) await Promise.resolve();
  };
  const release = async () => {
    w.held.splice(0).forEach((f) => f());
    await settle();
  };
  const live = () => w.timers.filter((t) => t.live);
  return { w, access, settle, release, live };
}
const started = async (setup?: (w: ReturnType<typeof world>['w']) => void): Promise<ReturnType<typeof world>> => {
  const x = world();
  setup?.(x.w);
  x.access.start();
  await x.settle();
  return x;
};
const only = (a: Access) => a.view().grants[0]!;

describe('reading the lists', () => {
  it('asks for both lists at once when it starts, and has both when they arrive', async () => {
    const { w, access } = await started();
    expect(w.calls).toEqual(['grants', 'approvals']);
    const v = access.view();
    expect(v.loaded).toBe(true);
    expect(v.failed).toBe(false);
    expect(v.grants.map((g) => g.id)).toEqual([id('a')]);
    expect(v.approvals.map((a) => a.id)).toEqual([apr('a')]);
  });

  it('asks again every five seconds, one timer at a time, and stops when it is stopped', async () => {
    const { w, access, settle, live } = await started();
    expect(live().map((t) => t.ms)).toEqual([POLL_MS]);
    live()[0]!.fn();
    await settle();
    expect(w.calls).toEqual(['grants', 'approvals', 'grants', 'approvals']);
    expect(live()).toHaveLength(1);
    access.stop();
    expect(live()).toHaveLength(0);
    access.stop();
  });

  it('does not start twice', async () => {
    const { w, access, settle } = await started();
    access.start();
    await settle();
    expect(w.calls).toEqual(['grants', 'approvals']);
  });

  it('says a list failed when either did, keeps the rows it had, and recovers by itself', async () => {
    const { w, access, settle, live } = await started();
    w.grants = { kind: 'unavailable' };
    live()[0]!.fn();
    await settle();
    expect(access.view().failed).toBe(true);
    expect(access.view().grants).toHaveLength(1);
    w.grants = ok(JSON.stringify({ grants: [grantRow(), grantRow({ id: id('b') })] }));
    live().at(-1)!.fn();
    await settle();
    expect(access.view().failed).toBe(false);
    expect(access.view().grants).toHaveLength(2);
  });

  it('treats a body that is not the server\'s as a failed list, and keeps the rows it had', async () => {
    const { w, access, settle, live } = await started();
    w.approvals = ok('{"approvals":[{"id":"no"}]}');
    live()[0]!.fn();
    await settle();
    expect(access.view().failed).toBe(true);
    expect(access.view().approvals).toHaveLength(1);
  });

  it('says failed and loaded when the very first read fails, so the screen can tell empty from unknown', async () => {
    const { access } = await started((w) => {
      w.grants = { kind: 'unavailable' };
      w.approvals = { kind: 'refused', code: 'rate_limited' };
    });
    expect(access.view()).toMatchObject({ loaded: true, failed: true, grants: [], approvals: [] });
  });

  it('shows an approval only until its time, at the clock of the moment, with no new answer from the server', async () => {
    const { w, access } = await started();
    expect(access.view().approvals).toHaveLength(1);
    w.now = 100_000;
    expect(access.view().approvals).toHaveLength(0);
  });
});

describe('a 401', () => {
  it('ends everything at once: the page is told, the timer is gone, nothing more is asked', async () => {
    const { w, access, settle, live } = await started();
    w.approvals = { kind: 'signedOut' };
    live()[0]!.fn();
    await settle();
    expect(w.gone).toBe(1);
    expect(live()).toHaveLength(0);
    const before = w.calls.length;
    await access.refresh();
    expect(w.calls.length).toBe(before);
  });

  it('from a decision, also ends everything and does not read the lists again', async () => {
    const { w, access, settle } = await started();
    w.answer = { kind: 'signedOut' };
    access.grant(id('a'), 'deny');
    await settle();
    expect(w.gone).toBe(1);
    expect(w.calls.filter((c) => c === 'grants')).toHaveLength(1);
  });
});

describe('a credential that is not a person\'s', () => {
  it('is told so by the server on the first read: the screens go, and nothing more is asked', async () => {
    const { w, access, live } = await started((x) => {
      x.grants = { kind: 'refused', code: 'person_required' };
      x.approvals = { kind: 'refused', code: 'person_required' };
    });
    expect(access.view().available).toBe(false);
    expect(live()).toHaveLength(0);
    expect(w.calls).toEqual(['grants', 'approvals']);
    expect(w.gone).toBe(0);
  });

  it('is not the same as any other refusal, which only fails the list and goes on asking', async () => {
    const { access, live } = await started((x) => {
      x.grants = { kind: 'refused', code: 'rate_limited' };
    });
    expect(access.view()).toMatchObject({ available: true, failed: true });
    expect(live()).toHaveLength(1);
  });
});

describe('a decision on an agent', () => {
  it('Approve sends the cap that was picked, once, and reads the lists again', async () => {
    const { w, access, settle } = await started();
    access.pick(id('a'), 'delete');
    access.grant(id('a'), 'approve');
    await settle();
    expect(w.calls).toContain(`approve ${id('a')} read,delete`);
    expect(w.calls.slice(-2)).toEqual(['grants', 'approvals']);
  });

  it('leaves the row with no buttons while the answer is out, ignores a second press, and gives them back after', async () => {
    const x = await started();
    const { w, access, release } = x;
    w.hold = true;
    access.grant(id('a'), 'approve');
    access.grant(id('a'), 'approve');
    access.grant(id('a'), 'deny');
    await x.settle();
    expect(w.calls.filter((c) => c.startsWith('approve') || c.startsWith('deny'))).toHaveLength(1);
    expect(only(access).busy).toBe(true);
    w.hold = false;
    await release();
    expect(only(access).busy).toBe(false);
  });

  it('keeps the row busy through a poll that arrives while the answer is out', async () => {
    const x = await started();
    x.w.hold = true;
    x.access.grant(id('a'), 'approve');
    await x.settle();
    x.live().at(-1)!.fn();
    await x.settle();
    expect(only(x.access).busy).toBe(true);
    x.w.hold = false;
    await x.release();
    expect(only(x.access).busy).toBe(false);
  });

  it('says the server\'s refusal in the words of this page, not the server\'s', async () => {
    const { w, access, settle } = await started();
    w.answer = { kind: 'refused', code: 'grant_wrong_state' };
    access.grant(id('a'), 'approve');
    await settle();
    expect(access.view().notice).toBe(refusalWords('grant_wrong_state'));
  });

  it('says the server could not be reached for a lost answer, and says nothing for a good one; a new press clears the old words', async () => {
    const { w, access, settle } = await started();
    w.answer = { kind: 'unavailable' };
    access.grant(id('a'), 'deny');
    await settle();
    expect(access.view().notice).toBe(UNREACHED);
    w.answer = ok('{}');
    access.grant(id('a'), 'deny');
    await settle();
    expect(access.view().notice).toBe('');
  });

  it('sends each action to its own call', async () => {
    const { w, access, settle } = await started();
    for (const a of ['deny', 'revoke', 'retryRevoke', 'allowAgain'] as const) {
      access.grant(id('a'), a);
      await settle();
    }
    expect(w.calls.filter((c) => !['grants', 'approvals'].includes(c))).toEqual([`deny ${id('a')}`, `revoke ${id('a')}`, `retryRevoke ${id('a')}`, `allowAgain ${id('a')} read`]);
  });

  it('does nothing for an agent that is not listed any more', async () => {
    const { w, access, settle } = await started();
    access.grant(id('z'), 'revoke');
    access.pick(id('z'), 'change');
    await settle();
    expect(w.calls).toEqual(['grants', 'approvals']);
  });
});

describe('picking the cap', () => {
  it('changes what is sent, keeps Read, carries over a poll, and only while the grant is pending or ended', async () => {
    const { w, access, settle, live } = await started();
    access.pick(id('a'), 'change');
    access.pick(id('a'), 'read');
    expect(only(access).chosen).toEqual(['read', 'change']);
    live()[0]!.fn();
    await settle();
    expect(only(access).chosen).toEqual(['read', 'change']);
    w.grants = ok(JSON.stringify({ grants: [grantRow({ state: 'active', cap: ['read', 'change'] })] }));
    live().at(-1)!.fn();
    await settle();
    access.pick(id('a'), 'delete');
    expect(only(access).chosen).toEqual(['read']);
  });

  it('is not changed while a decision is out', async () => {
    const x = await started();
    x.w.hold = true;
    x.access.grant(id('a'), 'approve');
    await x.settle();
    x.access.pick(id('a'), 'delete');
    expect(only(x.access).chosen).toEqual(['read']);
    x.w.hold = false;
    await x.release();
  });
});

describe('a decision on an approval', () => {
  it('sends the one answer once, with the row busy meanwhile, and reads the lists again', async () => {
    const x = await started();
    x.w.hold = true;
    x.access.decide(apr('a'), 'approve');
    x.access.decide(apr('a'), 'deny');
    await x.settle();
    expect(x.w.calls.filter((c) => c.startsWith('decide'))).toEqual([`decide ${apr('a')} approve`]);
    expect(x.access.view().approvals[0]!.busy).toBe(true);
    x.w.hold = false;
    x.w.approvals = ok(JSON.stringify({ approvals: [] }));
    await x.release();
    expect(x.access.view().approvals).toEqual([]);
  });

  it('says the refusal, and does nothing for an approval that is not listed', async () => {
    const { w, access, settle } = await started();
    w.answer = { kind: 'refused', code: 'approval_own_request' };
    access.decide(apr('a'), 'approve');
    await settle();
    expect(access.view().notice).toBe(refusalWords('approval_own_request'));
    const before = w.calls.length;
    access.decide(apr('z'), 'deny');
    await settle();
    expect(w.calls.length).toBe(before);
  });
});

describe('the screens and signing out', () => {
  it('opens and closes a screen and tells the page each time', async () => {
    const { w, access } = await started();
    const before = w.changed;
    access.open('approvals');
    expect(access.view().screen).toBe('approvals');
    access.close();
    expect(access.view().screen).toBe('none');
    expect(w.changed).toBe(before + 2);
  });

  it('signs out once; on ok or on a 401 the page is told and the polling ends', async () => {
    const { w, access, settle, live } = await started();
    access.signOut();
    access.signOut();
    await settle();
    expect(w.calls.filter((c) => c === 'signOut')).toHaveLength(1);
    expect(w.gone).toBe(1);
    expect(live()).toHaveLength(0);
  });

  it('says a failed sign-out and lets the person try again', async () => {
    const { w, access, settle } = await started();
    w.answer = { kind: 'unavailable' };
    access.signOut();
    expect(access.view().signingOut).toBe(true);
    await settle();
    expect(access.view()).toMatchObject({ signingOut: false, notice: UNREACHED });
    expect(w.gone).toBe(0);
    w.answer = ok('');
    access.signOut();
    await settle();
    expect(w.gone).toBe(1);
  });
});
