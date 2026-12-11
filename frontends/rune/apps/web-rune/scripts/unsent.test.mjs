// The rule by which the gate reads what a sign-out cost (`web/unsent.js`), and that the app and the page spell the key the same way.
// Node only, no browser: the storage is a made-up object.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { CAP, KEY, take, words } from '../web/unsent.js';

const storage = (held, fail) => {
    const m = new Map(held === undefined ? [] : [[KEY, held]]);
    return {
        m,
        getItem: (k) => {
            if (fail) throw new Error('blocked');
            return m.has(k) ? m.get(k) : null;
        },
        removeItem: (k) => m.delete(k),
    };
};

test('a stored number is read once and the key is cleared', () => {
    const s = storage('3');
    assert.equal(take(s), 3);
    assert.equal(s.m.has(KEY), false);
    assert.equal(take(s), 0);
});

test('anything but a plain whole number is nothing, and is cleared', () => {
    for (const raw of ['', '0', '-1', '1.5', '1e3', ' 2', '2 ', '0x10', 'three', '<b>3</b>', '1234567890', '٣']) {
        const s = storage(raw);
        const got = take(s);
        assert.equal(s.m.has(KEY), false, `cleared: ${raw}`);
        assert.equal(got, 0, `read as nothing: ${JSON.stringify(raw)}`);
    }
});

test('a storage that cannot be read is nothing, not an error', () => {
    assert.equal(take(storage('3', true)), 0);
});

test('the number is capped and the words are fixed', () => {
    assert.equal(take(storage('999999999')), CAP + 1);
    assert.equal(words(0), null);
    assert.equal(words(-2), null);
    assert.equal(words(1.5), null);
    assert.equal(words('3'), null);
    assert.equal(words(1), 'You were signed out. 1 unsent change was not saved.');
    assert.equal(words(2), 'You were signed out. 2 unsent changes were not saved.');
    assert.equal(words(CAP), `You were signed out. ${CAP} unsent changes were not saved.`);
    assert.equal(words(CAP + 1), `You were signed out. More than ${CAP} unsent changes were not saved.`);
});

test('the app and the gate spell the key the same way, and boot.js shows the line only at the gate', () => {
    const rust = readFileSync(new URL('../src/live.rs', import.meta.url), 'utf8');
    assert.match(rust, new RegExp(`UNSENT_KEY: &str = "${KEY.replace('.', '\\.')}"`));
    const boot = readFileSync(new URL('../web/boot.js', import.meta.url), 'utf8');
    assert.match(boot, /unsent\.take\(window\.sessionStorage\)/);
    assert.match(boot, /lost,\n\s*\);/);
});
