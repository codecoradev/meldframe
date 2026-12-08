<!--
  The placement of a node inside an auto layout parent as the Fill-and-layout board draws it: its margin on each side,
  and whether it leaves the flow (absolute). Shown in an auto layout parent, and elsewhere only while the node has a
  margin or is absolute (the notes say they do nothing there, and these fields clear them). In a grid parent the Cell
  group sits beside the margin: where the child sits (column and row, from one) and its spans; clearing the column and
  the row makes it auto again.
  It draws the document and reports input as actions (see layout.ts); it holds no state of its own.
-->
<script lang="ts">
  import type { Action, Properties } from '@meldframe/protocol';
  import Button from '@meldframe/web-chrome/Button.svelte';
  import Checkbox from '@meldframe/web-chrome/Checkbox.svelte';
  import Field from '@meldframe/web-chrome/Field.svelte';
  import Section from '@meldframe/web-chrome/Section.svelte';
  import { absoluteAction, setCellAction, SIDES } from '@meldframe/web-document/layout';
  import { textAction } from '@meldframe/web-document/properties';
  import { sender } from './fields';

  interface Props {
    properties: Properties;
    dispatch: (a: Action) => void;
  }
  let { properties: p, dispatch }: Props = $props();
  const send = $derived(sender(dispatch));
  const cell = $derived(p.cell ?? undefined);
  const span = (v: number | undefined) => String(v ?? 1);

  const setCell = (col: number | null, row: number | null, colSpan: number, rowSpan: number) =>
    send(setCellAction(p, { col, row, colSpan, rowSpan }));
</script>

<Section title="Margin">
  {#if p.parentGrid}
    <div class="grid grid-cols-2 gap-2">
      <Field label="Cell column" mono value={cell ? String(cell.col ?? '') : ''} placeholder={cell ? undefined : 'auto'} onCommit={(raw) => { const v = Number(raw); setCell(Number.isNaN(v) || raw === '' ? null : v, cell?.row ?? null, cell?.colSpan ?? 1, cell?.rowSpan ?? 1); }} testId="prop-cell-col" />
      <Field label="Cell row" mono value={cell ? String(cell.row ?? '') : ''} placeholder={cell ? undefined : 'auto'} onCommit={(raw) => { const v = Number(raw); setCell(cell?.col ?? null, Number.isNaN(v) || raw === '' ? null : v, cell?.colSpan ?? 1, cell?.rowSpan ?? 1); }} testId="prop-cell-row" />
      <Field label="Column span" mono value={span(cell?.colSpan)} onCommit={(raw) => { const v = Number(raw); if (!Number.isNaN(v)) setCell(cell?.col ?? null, cell?.row ?? null, Math.max(1, v), cell?.rowSpan ?? 1); }} testId="prop-cell-colspan" />
      <Field label="Row span" mono value={span(cell?.rowSpan)} onCommit={(raw) => { const v = Number(raw); if (!Number.isNaN(v)) setCell(cell?.col ?? null, cell?.row ?? null, cell?.colSpan ?? 1, Math.max(1, v)); }} testId="prop-cell-rowspan" />
    </div>
    {#if cell}
      <Button size="sm" onclick={() => setCell(null, null, 1, 1)} data-testid="prop-cell-clear">Clear cell</Button>
    {/if}
  {/if}
  <div class="grid grid-cols-2 gap-2">
    {#each SIDES as s (s.side)}
      <Field label="Margin {s.label.toLowerCase()}" prefix={s.label[0]} mono value={String(p.margin[s.side])} onCommit={(raw) => send(textAction(p, { type: 'margin', side: s.side }, raw))} testId="prop-margin-{s.side}" />
    {/each}
  </div>
  <Checkbox label="Absolute position" checked={p.absolute} onChange={(c) => send(absoluteAction(p, c))} data-testid="prop-absolute" />
</Section>
