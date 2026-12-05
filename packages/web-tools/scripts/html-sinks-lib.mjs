// The rule of the web client about markup built from text (ADR-0022, slice 13b): no front-end package puts a string into the page as
// HTML. Agent-written text (names, notes) is shown in the editor, and a script that ran in the page could call the approvals route as the
// person, so the page's defences are the Content-Security-Policy of the server, Svelte's and React's escaping, canvas text drawn by Pixi
// and not as HTML, and this rule: the ways to turn a string into markup are not used. They are the raw-HTML tag of Svelte, React's
// `dangerouslySetInnerHTML`, an assignment to `innerHTML` or `outerHTML`, `insertAdjacentHTML` and `document.write`. This is the pure
// part; `html-sinks.test.mjs` runs it on the tree and on a fixture that breaks it on purpose.

/** The sinks, each with the name a finding gives it. A line counts once however many it holds. */
export const SINKS = [
  { name: 'the raw-HTML tag of Svelte', pattern: /\{\s*@html\b/ },
  { name: "React's dangerouslySetInnerHTML", pattern: /\bdangerouslySetInnerHTML\b/ },
  { name: 'an assignment to innerHTML or outerHTML', pattern: /\.\s*(?:inner|outer)HTML\s*\+?=(?![=>])/ },
  { name: 'an assignment to innerHTML or outerHTML by name', pattern: /\[\s*['"`](?:inner|outer)HTML['"`]\s*\]\s*\+?=(?![=>])/ },
  { name: 'insertAdjacentHTML', pattern: /\binsertAdjacentHTML\s*\(/ },
  { name: 'document.write', pattern: /\bdocument\s*\.\s*write(?:ln)?\s*\(/ },
];

/**
 * The 1-based lines of `text` that use a sink, with its name. Comments are not blanked: a comment that holds the tag is a literal too
 * (a Svelte file would parse it), and it should name the tag in words instead, as the other rules of the web client do.
 */
export function sinkLines(text) {
  const found = [];
  text.split('\n').forEach((line, i) => {
    const sink = SINKS.find((s) => s.pattern.test(line));
    if (sink) found.push({ line: i + 1, name: sink.name });
  });
  return found;
}

/**
 * The findings of a set of files, after the allow-list (`[{ file, count, reason }]`): one message for each line of a file that is not
 * allowed, an error for an entry that does not equal its count, and an error for an entry whose file is clean (entries only go down).
 */
export function checkSinks(files, allow) {
  const found = new Map();
  for (const f of files) {
    const lines = sinkLines(f.text);
    if (lines.length) found.set(f.path, lines);
  }
  const problems = [];
  const allowed = new Map(allow.map((a) => [a.file, a]));
  for (const [path, lines] of found) {
    const entry = allowed.get(path);
    if (!entry) problems.push(...lines.map(({ line, name }) => `${path}:${line}: ${name}: the page does not turn a string into markup (ADR-0022, the editor is served under a policy; text from an agent is shown here)`));
    else if (entry.count !== lines.length) problems.push(`${path}: the allow-list says ${entry.count} and the file has ${lines.length}: an entry must equal the count and only goes down`);
  }
  for (const entry of allow) {
    if (!found.has(entry.file)) problems.push(`${entry.file}: allowed but clean: delete the entry`);
  }
  return problems;
}
