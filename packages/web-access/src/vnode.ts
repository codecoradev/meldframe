// A small tree and the one function that turns it into DOM. The screens of this package are written as functions from a model
// to a tree, so a test reads the tree (names, roles, disabled states, what a press does) in Node with no DOM, and `render` is
// the only code that touches the page. Text is always a text node, never markup: nothing a server sent is parsed as HTML.

export type Handler = (e: Event) => void;
export interface Props {
  on?: Record<string, Handler>;
  [name: string]: string | number | boolean | undefined | Record<string, Handler>;
}
export interface VNode {
  tag: string;
  attrs: Record<string, string>;
  on: Record<string, Handler>;
  kids: (VNode | string)[];
}
export type Child = VNode | string | false | null | undefined;

/**
 * An element. `true` sets a boolean attribute, `false` and `undefined` leave it out, a number is its text; `on` names the
 * listeners. A child that is `false`, `null` or `undefined` is left out, so `cond && h(...)` reads as it should.
 */
export function h(tag: string, props: Props = {}, ...kids: Child[]): VNode {
  const attrs: Record<string, string> = {};
  for (const [name, value] of Object.entries(props)) {
    if (name === 'on' || value === undefined || value === false || typeof value === 'object') continue;
    attrs[name] = value === true ? '' : String(value);
  }
  return { tag, attrs, on: props.on ?? {}, kids: kids.filter((k): k is VNode | string => k !== false && k !== null && k !== undefined) };
}

/** What `build` needs of a document, so a test can give it a small fake. */
export interface DomNode {
  appendChild(child: DomNode): unknown;
}
export interface DomElement extends DomNode {
  setAttribute(name: string, value: string): void;
  addEventListener(type: string, handler: Handler): void;
}
export interface Doc {
  createElement(tag: string): DomElement;
  createTextNode(text: string): DomNode;
}

export function build(v: VNode | string, doc: Doc): DomNode {
  if (typeof v === 'string') return doc.createTextNode(v);
  const el = doc.createElement(v.tag);
  for (const [name, value] of Object.entries(v.attrs)) el.setAttribute(name, value);
  for (const [type, handler] of Object.entries(v.on)) el.addEventListener(type, handler);
  for (const kid of v.kids) el.appendChild(build(kid, doc));
  return el;
}

/**
 * Put `nodes` in `host`, in place of what was there. The element that had the focus keeps it when the new tree has an
 * element with the same `data-key` (a poll that changes nothing a person is using must not take the focus away).
 */
export function render(host: HTMLElement, nodes: readonly VNode[]): void {
  const doc = host.ownerDocument;
  const active = doc.activeElement instanceof HTMLElement && host.contains(doc.activeElement) ? doc.activeElement.dataset.key : undefined;
  host.replaceChildren(...nodes.map((n) => build(n, doc) as Node));
  if (active === undefined) return;
  for (const el of host.querySelectorAll<HTMLElement>('[data-key]')) {
    if (el.dataset.key === active) return el.focus();
  }
}

/** The text of a tree, as a reader meets it: the text nodes in order, joined by single spaces. */
export function textOf(v: VNode | string | readonly (VNode | string)[]): string {
  const parts = typeof v === 'string' ? [v] : Array.isArray(v) ? (v as readonly (VNode | string)[]).map(textOf) : (v as VNode).kids.map(textOf);
  return parts.join(' ').replace(/\s+/g, ' ').trim();
}

/** Every element of the tree that `test` says yes to, in document order. */
export function findAll(v: VNode | string | readonly (VNode | string)[], test: (n: VNode) => boolean): VNode[] {
  if (typeof v === 'string') return [];
  if (Array.isArray(v)) return v.flatMap((k) => findAll(k, test));
  const n = v as VNode;
  return [...(test(n) ? [n] : []), ...n.kids.flatMap((k) => findAll(k, test))];
}
