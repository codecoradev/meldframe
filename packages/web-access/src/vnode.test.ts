import { describe, expect, it } from 'vitest';
import { build, findAll, h, textOf, type Doc, type DomElement, type DomNode, type Handler } from './vnode';

// A fake document: enough to see what `build` makes. The real DOM is exercised by the browser script of this package.
class Text implements DomNode {
  constructor(readonly text: string) {}
  appendChild(): unknown {
    throw new Error('a text node has no children');
  }
}
class El implements DomElement {
  attrs: Record<string, string> = {};
  listeners: Record<string, Handler> = {};
  kids: (El | Text)[] = [];
  constructor(readonly tag: string) {}
  setAttribute(name: string, value: string) {
    this.attrs[name] = value;
  }
  addEventListener(type: string, handler: Handler) {
    this.listeners[type] = handler;
  }
  appendChild(child: DomNode) {
    this.kids.push(child as El | Text);
  }
}
const doc: Doc = { createElement: (tag) => new El(tag), createTextNode: (text) => new Text(text) };

describe('h', () => {
  it('keeps text, attributes and listeners apart, and leaves out what is false, null or undefined', () => {
    const click: Handler = () => {};
    const v = h('button', { type: 'button', disabled: true, hidden: false, title: undefined, tabindex: -1, on: { click } }, 'Save', false, null, undefined);
    expect(v.attrs).toEqual({ type: 'button', disabled: '', tabindex: '-1' });
    expect(v.on).toEqual({ click });
    expect(v.kids).toEqual(['Save']);
  });

  it('reads as a condition: `cond && h(...)` is a child or nothing', () => {
    const [no, yes] = [false as boolean, true as boolean];
    const v = h('div', {}, no && h('p'), yes && h('span', {}, 'x'));
    expect(v.kids.map((k) => (typeof k === 'string' ? k : k.tag))).toEqual(['span']);
  });
});

describe('build', () => {
  it('makes elements, attributes, listeners and text nodes', () => {
    const click: Handler = () => {};
    const el = build(h('div', { role: 'dialog', on: { click } }, h('p', {}, 'one'), 'two'), doc) as El;
    expect(el.tag).toBe('div');
    expect(el.attrs).toEqual({ role: 'dialog' });
    expect(el.listeners.click).toBe(click);
    expect((el.kids[0] as El).tag).toBe('p');
    expect(((el.kids[0] as El).kids[0] as Text).text).toBe('one');
    expect((el.kids[1] as Text).text).toBe('two');
  });

  it('never parses text as markup: a label with tags is one text node and no element', () => {
    const hostile = '<img src=x onerror=alert(1)><script>boom()</script>';
    const el = build(h('p', {}, hostile), doc) as El;
    expect(el.kids).toHaveLength(1);
    expect(el.kids[0]).toBeInstanceOf(Text);
    expect((el.kids[0] as Text).text).toBe(hostile);
    expect(Object.keys(el.attrs)).toEqual([]);
  });

  it('sets an attribute by its name only: a value that looks like a handler is text of the attribute', () => {
    const el = build(h('a', { href: 'javascript:alert(1)', title: 'onclick=boom()' }), doc) as El;
    expect(el.attrs.title).toBe('onclick=boom()');
    expect(el.listeners).toEqual({});
  });
});

describe('textOf and findAll', () => {
  const tree = h('section', {}, h('h2', {}, 'Agents'), h('ul', {}, h('li', { 'data-key': 'a' }, 'One', h('b', {}, 'x')), h('li', { 'data-key': 'b' }, 'Two')));

  it('reads the text in order, joined by single spaces', () => {
    expect(textOf(tree)).toBe('Agents One x Two');
    expect(textOf('plain')).toBe('plain');
  });

  it('finds elements in document order, through arrays too', () => {
    expect(findAll(tree, (n) => n.tag === 'li').map((n) => n.attrs['data-key'])).toEqual(['a', 'b']);
    expect(findAll([tree, h('li', { 'data-key': 'c' })], (n) => n.tag === 'li')).toHaveLength(3);
    expect(findAll('text', () => true)).toEqual([]);
  });
});
