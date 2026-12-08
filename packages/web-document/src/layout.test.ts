import type { LayoutNote, Properties } from '@meldframe/protocol';
import { describe, expect, it } from 'vitest';
import {
  absoluteAction,
  addTrackAction,
  alignAction,
  justifyAction,
  LAYOUT_MODES,
  layoutAction,
  noteText,
  removeTrackAction,
  setCellAction,
  setTrackAction,
  sizingAction,
} from './layout';

const sides = { top: 1, right: 2, bottom: 3, left: 4 };
const p: Properties = { id: 'n', name: 'Box', kind: 'frame', x: 0, y: 0, w: 10, h: 10, fill: '#112233', fillKind: 'solid', gradientAllowed: true, imageAllowed: true, minStops: 2, maxStops: 8, border: { width: 0, color: '#000000', position: 'inside' }, shadows: [], maxShadows: 4, columns: [], rows: [], cell: undefined, maxTracks: 24, parentGrid: false, radius: 0, layout: 'row', gap: 8, padding: sides, margin: { top: 0, right: 0, bottom: 0, left: 0 }, sw: 'fixed', sh: 'hug', align: 'start', justify: 'start', absolute: false, inLayout: true, positionLocked: false, notes: [], sections: { radius: true, clip: false, fontSize: false, layout: false, placement: false }, text: '', fontSize: 16, opacity: 1, clip: true, bound: [], bindings: [] };
const prop = (property: object) => ({ type: 'setProperty', id: 'n', property });

describe('the choices', () => {
  it('send a value that differs and nothing for the one the node has', () => {
    expect(layoutAction(p, 'column')).toEqual(prop({ property: 'layout', value: 'column' }));
    expect(layoutAction(p, 'row')).toBeNull();
    expect(alignAction(p, 'center')).toEqual(prop({ property: 'align', value: 'center' }));
    expect(alignAction(p, 'start')).toBeNull();
    expect(justifyAction(p, 'between')).toEqual(prop({ property: 'justify', value: 'between' }));
    expect(absoluteAction(p, true)).toEqual(prop({ property: 'absolute', value: true }));
    expect(absoluteAction(p, false)).toBeNull();
  });
  it('size one axis at a time', () => {
    expect(sizingAction(p, 'width', 'fill')).toEqual(prop({ property: 'sizing', value: { axis: 'width', mode: 'fill' } }));
    expect(sizingAction(p, 'height', 'hug')).toBeNull();
    expect(sizingAction(p, 'width', 'hug')).not.toBeNull();
  });
});

describe('the notes', () => {
  it('say in words what has no effect, naming the axis', () => {
    const notes: LayoutNote[] = [{ note: 'fillUnderHug', axis: 'width' }, { note: 'hugIgnored', axis: 'height' }, { note: 'marginIgnored' }, { note: 'absoluteIgnored' }, { note: 'absoluteFillIgnored', axis: 'height' }];
    const text = notes.map(noteText);
    expect(text[0]).toMatch(/Fill width/);
    expect(text[1]).toMatch(/Hug height/);
    expect(text[2]).toMatch(/margin/i);
    expect(text[2]).toMatch(/absolute/);
    expect(text[3]).toMatch(/Absolute/);
    expect(text[4]).toMatch(/Fill height has no effect on an absolute node/);
    expect(new Set(text).size).toBe(5);
  });
});

describe('the grid tracks and the cell', () => {
  const grid: Properties = {
    ...p,
    layout: 'row',
    columns: [
      { kind: 'fixed', size: 100 },
      { kind: 'fill', size: 1 },
    ],
    rows: [],
    maxTracks: 4,
    parentGrid: false,
  };
  const child: Properties = { ...p, parentGrid: true, cell: { col: 1, row: 1, colSpan: 1, rowSpan: 1 } };

  it('grid is a layout mode now', () => {
    expect(LAYOUT_MODES.map((m) => m.value)).toContain('grid');
    expect(layoutAction(grid, 'grid')?.type).toBe('setProperty');
    expect(layoutAction({ ...grid, layout: 'grid' }, 'grid')).toBeNull();
  });

  it('a track is replaced by index and nothing past the end', () => {
    const a = setTrackAction(grid, 'width', 1, { kind: 'fixed', size: 80 });
    expect(a).toEqual({ type: 'setProperty', id: 'n', property: { property: 'setTrack', value: { axis: 'width', index: 1, track: { kind: 'fixed', size: 80 } } } });
    expect(setTrackAction(grid, 'width', 9, { kind: 'fixed', size: 80 })).toBeNull();
    expect(setTrackAction(grid, 'width', 1, { kind: 'fill', size: 1 })).toBeNull();
    // the same values are no change
    expect(setTrackAction(grid, 'width', 0, { kind: 'fixed', size: 100 })).toBeNull();
  });

  it('add appends a fill track and stops at the limit', () => {
    expect(addTrackAction(grid, 'width')).toEqual({ type: 'setProperty', id: 'n', property: { property: 'addTrack', value: { axis: 'width' } } });
    expect(addTrackAction({ ...grid, maxTracks: 2 }, 'width')).toBeNull();
    expect(addTrackAction(grid, 'height')).not.toBeNull();
  });

  it('remove takes a track away; the app layer keeps one column', () => {
    expect(removeTrackAction(grid, 'width', 0)?.type).toBe('setProperty');
    expect(removeTrackAction(grid, 'width', 9)).toBeNull();
  });

  it('the cell of a child is set and cleared, and col follows row', () => {
    expect(setCellAction(child, { col: 2, row: 1, colSpan: 1, rowSpan: 1 })?.type).toBe('setProperty');
    expect(setCellAction(child, { col: 1, row: 1, colSpan: 1, rowSpan: 1 })).toBeNull();
    expect(setCellAction({ ...child, cell: undefined }, { col: null, row: null, colSpan: 1, rowSpan: 1 })).toBeNull();
    const cleared = setCellAction(child, { col: null, row: null, colSpan: 1, rowSpan: 1 });
    expect(cleared).toEqual({ type: 'setProperty', id: 'n', property: { property: 'setCell', value: { col: null, row: null, col_span: 1, row_span: 1 } } });
  });
});
