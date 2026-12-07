import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { GENERAL, KNOWN_CODES, LOAD_FAILED, UNREACHED, refusalWords } from './words';

// The server's own table of codes (`docs/error-codes.md`) is what these words must follow.
const table = readFileSync(new URL('../../../docs/error-codes.md', import.meta.url), 'utf8');

describe('the words of a refusal', () => {
  it('have a sentence for every code listed, and the code is in the server\'s table', () => {
    expect(KNOWN_CODES.length).toBeGreaterThan(10);
    for (const code of KNOWN_CODES) {
      expect(table, code).toContain(`\`${code}\``);
      expect(refusalWords(code)).not.toBe(GENERAL);
    }
  });

  it('say what happened to the change in every sentence', () => {
    for (const code of KNOWN_CODES) expect(refusalWords(code), code).toMatch(/Nothing was changed|Ask |Remove one/);
  });

  it('are the general sentence for a code nobody listed, and for a name that only looks like a property', () => {
    for (const code of ['', 'nope', 'toString', '__proto__', 'constructor', 'hasOwnProperty', 'PERSON_REQUIRED']) expect(refusalWords(code), code).toBe(GENERAL);
  });

  it('never use a word the glossary avoids in what a person reads', () => {
    const avoided = /\b(user|users|account|accounts|session|sessions|scope|scopes|permission|permissions|token|tokens|bot|bots|assistant|team|organization)\b/i;
    for (const text of [...KNOWN_CODES.map(refusalWords), GENERAL, UNREACHED, LOAD_FAILED]) expect(text).not.toMatch(avoided);
  });
});
