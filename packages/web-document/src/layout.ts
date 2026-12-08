// The layout fields of the inspector: what a click sends, and the words of a note. The rules (what each field does, the
// parse and the range of a typed length, which settings have no effect where the node is, and whether the Margin section
// shows: `Properties.sections`) are the app layer's; a typed text goes to it as typed (`textAction`) and these functions
// turn a click into the action to send, or into nothing when there is nothing to send. Pure.
import type { Action, Align, Axis, Justify, LayoutMode, LayoutNote, Properties, Side, SizeMode, Track, TrackKind } from '@meldframe/protocol';

type Prop = Extract<Action, { type: 'setProperty' }>['property'];
const set = (p: Properties, property: Prop): Action => ({ type: 'setProperty', id: p.id, property });

export const LAYOUT_MODES: { value: LayoutMode; label: string }[] = [
  { value: 'none', label: 'Free' },
  { value: 'row', label: 'Row' },
  { value: 'column', label: 'Column' },
  { value: 'grid', label: 'Grid' },
];
export const ALIGNS: { value: Align; label: string }[] = [
  { value: 'start', label: 'Start' },
  { value: 'center', label: 'Center' },
  { value: 'end', label: 'End' },
];
export const JUSTIFIES: { value: Justify; label: string }[] = [...ALIGNS, { value: 'between', label: 'Between' }];
export const SIZE_MODES: { value: SizeMode; label: string }[] = [
  { value: 'fixed', label: 'Fixed' },
  { value: 'hug', label: 'Hug' },
  { value: 'fill', label: 'Fill' },
];
export const SIDES: { side: Side; label: string }[] = [
  { side: 'top', label: 'Top' },
  { side: 'right', label: 'Right' },
  { side: 'bottom', label: 'Bottom' },
  { side: 'left', label: 'Left' },
];

export const layoutAction = (p: Properties, mode: LayoutMode): Action | null => (mode === p.layout ? null : set(p, { property: 'layout', value: mode }));
export const alignAction = (p: Properties, a: Align): Action | null => (a === p.align ? null : set(p, { property: 'align', value: a }));
export const justifyAction = (p: Properties, j: Justify): Action | null => (j === p.justify ? null : set(p, { property: 'justify', value: j }));
export const sizingAction = (p: Properties, axis: Axis, mode: SizeMode): Action | null => ((axis === 'width' ? p.sw : p.sh) === mode ? null : set(p, { property: 'sizing', value: { axis, mode } }));
export const absoluteAction = (p: Properties, v: boolean): Action | null => (v === p.absolute ? null : set(p, { property: 'absolute', value: v }));

/** The tracks of one axis of a grid frame (a frame that is not a grid has none). */
export const tracksOf = (p: Properties, axis: Axis): Track[] => (axis === 'width' ? p.columns : p.rows);

/** Replace one track: nothing when the index is past the end (the app layer refuses it as not_found anyway, but a
 *  dead button is better than a refused call). */
export const setTrackAction = (p: Properties, axis: Axis, index: number, track: Track): Action | null => {
  const now = tracksOf(p, axis)[index];
  if (index >= tracksOf(p, axis).length) return null;
  const same = now && now.kind === track.kind && (now.size ?? undefined) === (track.size ?? undefined);
  return same ? null : set(p, { property: 'setTrack', value: { axis, index, track } });
};

/** Append a fill track, or nothing at the limit the app layer gives (`Properties.maxTracks`). */
export const addTrackAction = (p: Properties, axis: Axis): Action | null =>
  tracksOf(p, axis).length >= p.maxTracks ? null : set(p, { property: 'addTrack', value: { axis } });

/** Remove one track; the app layer keeps one column (`min_tracks`). */
export const removeTrackAction = (p: Properties, axis: Axis, index: number): Action | null =>
  index >= tracksOf(p, axis).length ? null : set(p, { property: 'removeTrack', value: { axis, index } });

/** The kind and the share-or-size of a track as the two fields of a row edit them. A typed size goes to the app
 *  layer as typed? No: a track is one object and the two fields of the row are one edit, so the row sends the whole
 *  track with the other field kept. */
export const trackAction = (p: Properties, axis: Axis, index: number, kind: TrackKind, size: number | undefined): Action | null =>
  setTrackAction(p, axis, index, { kind, size: kind === 'fixed' ? size : kind === 'fill' ? size : undefined });

/** Set or clear the cell of a child of a grid frame: col and row together or not at all. */
export const setCellAction = (
  p: Properties,
  cell: { col: number | null; row: number | null; colSpan: number; rowSpan: number },
): Action | null => {
  const same =
    (cell.col ?? null) === (p.cell?.col ?? null) &&
    (cell.row ?? null) === (p.cell?.row ?? null) &&
    cell.colSpan === (p.cell?.colSpan ?? 1) &&
    cell.rowSpan === (p.cell?.rowSpan ?? 1);
  return same
    ? null
    : set(p, {
        property: 'setCell',
        value: { col: cell.col, row: cell.row, col_span: cell.colSpan, row_span: cell.rowSpan },
      });
};

const axisWord = (a: Axis): string => (a === 'width' ? 'width' : 'height');

/** What a note says to the person. */
export function noteText(n: LayoutNote): string {
  switch (n.note) {
    case 'fillUnderHug':
      return `Fill ${axisWord(n.axis)} needs a parent with auto layout that does not hug: the export keeps this ${axisWord(n.axis)}.`;
    case 'absoluteFillIgnored':
      return `Fill ${axisWord(n.axis)} has no effect on an absolute node: it keeps its own ${axisWord(n.axis)}.`;
    case 'hugIgnored':
      return `Hug ${axisWord(n.axis)} only applies to text and to a frame with auto layout: this ${axisWord(n.axis)} stays fixed.`;
    case 'marginIgnored':
      return 'The margin takes no room here: this node is not in the flow of an auto layout parent (there is none, or the node is absolute), so it sits where its position says.';
    case 'absoluteIgnored':
      return 'Absolute has no effect here: the parent has no auto layout, so every child sits at its own position.';
    case 'cellOnFlowParent':
      return 'A cell names a place in a grid frame: this parent has no grid, so the cell is not read.';
    case 'betweenIgnoredInGrid':
      return 'Between has no meaning in a grid: it counts as start.';
    case 'fillChildFixedInHugTrack':
      return `Fill ${axisWord(n.axis)} spans a hug track: the grid and the export keep this ${axisWord(n.axis)} at its own size.`;
  }
}
