// What a refusal says to the person. The server sends a stable code and a sentence for a developer (`docs/error-codes.md`); only
// the code is read here and the sentence is never shown, so every word on the screen is this file's and a code the page does not
// know gets the general words. Each sentence says what happened to the change, as the error pages of the editor do.

const WORDS: Record<string, string> = {
  person_required: 'Only a signed-in person decides this. Nothing was changed.',
  person_disabled: 'You were disabled on this server, so you cannot decide this. Ask the owner.',
  origin_not_allowed: 'That did not come from this page. Nothing was changed. Reload the page and try again.',
  grant_not_found: 'That agent is no longer listed. Nothing was changed.',
  grant_wrong_state: 'That agent changed since you looked. Nothing was changed.',
  revoke_not_retryable: 'Nothing is left to tell the sign-in provider. Nothing was changed.',
  cap_not_allowed: 'You cannot give an agent more than you hold yourself. Nothing was changed.',
  grant_limit: 'Too many agents are listed. Remove one you no longer use, then try again.',
  approval_not_found: 'That request is gone. Nothing was changed.',
  approval_not_pending: 'That request was answered or ran out before you did. Nothing was changed.',
  approval_own_request: 'You cannot answer a request made by your own name. Ask another person.',
  rate_limited: 'Too many requests. Nothing was changed. Wait a moment and try again.',
  request_timeout: 'The request took too long to arrive. Nothing was changed. Try again.',
  unavailable: 'The server could not do that right now. Nothing was changed. Try again in a moment.',
};
export const GENERAL = 'That did not work. Nothing was changed. Try again.';
export const UNREACHED = 'The server could not be reached. Nothing was changed. Try again in a moment.';
export const LOAD_FAILED = 'The list could not be loaded. Try again in a moment.';

/** The words for a refusal code of the server. A code that is not in the table, and anything that only looks like one, is the general sentence. */
export const refusalWords = (code: string): string => (Object.hasOwn(WORDS, code) ? WORDS[code]! : GENERAL);

/** The codes this file has words for (the test compares it with the table of the server's codes). */
export const KNOWN_CODES: readonly string[] = Object.keys(WORDS);
