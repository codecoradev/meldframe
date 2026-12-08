<!--
  The Layout section of a frame as the Properties and Fill-and-layout boards draw it: free, row, column or grid; for a
  row or a column the gap, where the children sit across and along it, and the padding (one value for all sides, and each
  side); for a grid the two lists of tracks (one row per track, its kind and its value, a remove button, and an Add
  button at the limit) beside the same gap and padding. It draws the document and reports input as actions (see
  layout.ts); it holds no state of its own.
-->
<script lang="ts">
  import type { Action, Axis, Properties, Track, TrackKind } from '@meldframe/protocol';
  import Button from '@meldframe/web-chrome/Button.svelte';
  import Field from '@meldframe/web-chrome/Field.svelte';
  import IconButton from '@meldframe/web-chrome/IconButton.svelte';
  import Section from '@meldframe/web-chrome/Section.svelte';
  import Segmented from '@meldframe/web-chrome/Segmented.svelte';
  import {
    addTrackAction,
    ALIGNS,
    alignAction,
    JUSTIFIES,
    justifyAction,
    LAYOUT_MODES,
    layoutAction,
    removeTrackAction,
    setTrackAction,
    SIDES,
    trackAction,
    tracksOf,
  } from '@meldframe/web-document/layout';
  import { textAction } from '@meldframe/web-document/properties';
  import { round2, sender } from './fields';

  interface Props {
    properties: Properties;
    dispatch: (a: Action) => void;
  }
  let { properties: p, dispatch }: Props = $props();
  const send = $derived(sender(dispatch));
  // The app layer says the value the four sides share; when they differ the field is empty and says Mixed.
  const all = $derived(p.paddingUniform);
  const isGrid = $derived(p.layout === 'grid');
  const trackAxes: Axis[] = ['width', 'height'];
  // In a grid the two axes are the columns and the rows: the labels say which list is which.
  const axisLabel = (axis: Axis) => (axis === 'width' ? 'Columns' : 'Rows');
  const gridAligns = $derived(ALIGNS);
  const gridJustifies = $derived(JUSTIFIES.filter((j) => j.value !== 'between'));

  const kindLabel: Record<TrackKind, string> = { fixed: 'Fixed', fill: 'Fill', hug: 'Hug' };
  const TRACK_KINDS: TrackKind[] = ['fixed', 'fill', 'hug'];

  const trackSize = (kind: TrackKind, size: number | undefined) =>
    kind === 'hug' ? '' : String(size ?? (kind === 'fill' ? 1 : 0));

  const onKind = (axis: Axis, i: number, t: Track, kind: TrackKind) => {
    const size = kind === 'fixed' ? (t.kind === 'fixed' ? t.size : undefined) : t.kind === 'fill' ? t.size : undefined;
    send(trackAction(p, axis, i, kind, kind === 'fixed' ? (size ?? 0) : size));
  };
  const onSize = (axis: Axis, i: number, t: Track, raw: string) => {
    const v = Number(raw);
    if (Number.isNaN(v)) return;
    send(trackAction(p, axis, i, t.kind, v));
  };
</script>

<Section title="Layout">
  <Segmented label="Layout direction" options={LAYOUT_MODES} value={p.layout} onChange={(v) => send(layoutAction(p, v as typeof p.layout))} data-testid="prop-layout" />
  {#if isGrid}
    {#each trackAxes as axis (axis)}
      <span class="text-text-muted">{axisLabel(axis)}</span>
      {#each tracksOf(p, axis) as t, i (i)}
        <div class="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-2" data-testid="prop-track">
          <Field label="{axisLabel(axis)} {i + 1} kind" value={kindLabel[t.kind]} onCommit={(raw) => { const k = raw.trim().toLowerCase() as TrackKind; if (TRACK_KINDS.includes(k)) onKind(axis, i, t, k); }} testId="prop-track-kind" />
          {#if t.kind !== 'hug'}
            <Field label="{axisLabel(axis)} {i + 1} {t.kind === 'fixed' ? 'size' : 'share'}" suffix={t.kind === 'fixed' ? 'px' : 'fr'} mono value={trackSize(t.kind, t.size)} onCommit={(raw) => onSize(axis, i, t, raw)} testId="prop-track-size" />
          {/if}
          <IconButton label="Remove {axisLabel(axis).toLowerCase()} track {i + 1}" icon="minus" size={24} disabled={axis === 'width' && tracksOf(p, axis).length === 1} onclick={() => send(removeTrackAction(p, axis, i))} data-testid="prop-track-remove" />
        </div>
      {/each}
      <div class="flex">
        <Button size="sm" disabled={tracksOf(p, axis).length >= p.maxTracks} onclick={() => send(addTrackAction(p, axis))} data-testid="prop-track-add">
          Add {axisLabel(axis).toLowerCase().replace(/s$/, '')}
        </Button>
      </div>
    {/each}
    <div class="grid grid-cols-2 gap-2">
      <Field label="Gap" prefix="Gap" suffix="px" mono value={String(p.gap)} onCommit={(raw) => send(textAction(p, { type: 'gap' }, raw))} testId="prop-gap" />
      <Field label="Padding, all sides" prefix="Pad" suffix="px" mono value={all === undefined ? '' : String(all)} placeholder={all === undefined ? 'Mixed' : undefined} onCommit={(raw) => send(textAction(p, { type: 'paddingAll' }, raw))} testId="prop-padding" />
    </div>
    <span class="text-text-muted">Align, vertical</span>
    <Segmented label="Align children (vertical)" options={gridAligns} value={p.align} onChange={(v) => send(alignAction(p, v as typeof p.align))} data-testid="prop-align" />
    <span class="text-text-muted">Justify, horizontal</span>
    <Segmented label="Justify children (horizontal)" options={gridJustifies} value={p.justify} onChange={(v) => send(justifyAction(p, v as typeof p.justify))} data-testid="prop-justify" />
  {:else if p.layout !== 'none'}
    <div class="grid grid-cols-2 gap-2">
      <Field label="Gap" prefix="Gap" suffix="px" mono value={String(p.gap)} onCommit={(raw) => send(textAction(p, { type: 'gap' }, raw))} testId="prop-gap" />
      <Field label="Padding, all sides" prefix="Pad" suffix="px" mono value={all === undefined ? '' : String(all)} placeholder={all === undefined ? 'Mixed' : undefined} onCommit={(raw) => send(textAction(p, { type: 'paddingAll' }, raw))} testId="prop-padding" />
    </div>
    <div class="grid grid-cols-2 gap-2">
      {#each SIDES as s (s.side)}
        <Field label="Padding {s.label.toLowerCase()}" prefix={s.label[0]} mono value={String(p.padding[s.side])} onCommit={(raw) => send(textAction(p, { type: 'padding', side: s.side }, raw))} testId="prop-padding-{s.side}" />
      {/each}
    </div>
    <span class="text-text-muted">Align</span>
    <Segmented label="Align children" options={ALIGNS} value={p.align} onChange={(v) => send(alignAction(p, v as typeof p.align))} data-testid="prop-align" />
    <span class="text-text-muted">Justify</span>
    <Segmented label="Justify children" options={JUSTIFIES} value={p.justify} onChange={(v) => send(justifyAction(p, v as typeof p.justify))} data-testid="prop-justify" />
  {/if}
</Section>
