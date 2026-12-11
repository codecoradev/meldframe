// What the gate says about the changes a sign-out cost (E8.4.2). When a signed-in person is signed out, the page loads itself again, and
// what the app held that the server had not confirmed is gone with it; the app leaves the number of those ops in the session storage,
// under one key, a whole number and nothing else (`src/live.rs` `UNSENT_KEY`), and the gate reads it once and says it in fixed words.
// A file beside `boot.js` and not an inline script, because the page's Content-Security-Policy has no `unsafe-inline`.
export const KEY = 'meldframe.unsent';
// A number past this is said as "more than" it: the line stays short whatever the storage holds.
export const CAP = 999;

// Read the key and remove it, whatever it held. The number of changes, or 0 for nothing, an absent key, a value that is not a plain
// whole number (digits only, at most nine of them: the storage is the page's own, but it is never trusted to hold text to show), or a
// storage that cannot be read.
export function take(storage) {
    try {
        const raw = storage.getItem(KEY);
        storage.removeItem(KEY);
        if (raw === null || !/^[0-9]{1,9}$/.test(raw)) return 0;
        return Math.min(Number(raw), CAP + 1);
    } catch {
        return 0;
    }
}

// The line the gate shows, or null for nothing to say. No word of it comes from the server or the storage but the number.
export function words(count) {
    if (!Number.isInteger(count) || count < 1) return null;
    if (count > CAP) return `You were signed out. More than ${CAP} unsent changes were not saved.`;
    return count === 1
        ? 'You were signed out. 1 unsent change was not saved.'
        : `You were signed out. ${count} unsent changes were not saved.`;
}
