<script lang="ts">
  // The card's space and the effect of what is staged, in one place (docs/CAPACITY_BAR_SPEC.md):
  // a stacked bar of each Tau core's media, other data, what is being added or removed, and what
  // stays free, with a text legend (nothing depends on colour) and a Details button.
  import { Button } from '@ui';
  import type { CardBreakdown, SyncView } from './types';
  import { size } from './format';

  export let hasSpace = false;
  /** The card is still being read. */
  export let busy = false;
  export let total = 0;
  export let used = 0;
  export let addBytes = 0;
  export let removeBytes = 0;
  export let freeNow = 0;
  export let freeAfter = 0;
  export let margin = 0;
  export let overCapacity = false;
  export let breakdown: CardBreakdown | null = null;
  /** The per-core measurement is running in the background. */
  export let measuring = false;
  /** The platform folder the staged change belongs to (the core the Library is working with). */
  export let activePlatform = '';
  /** The name of the core the Library is working with: its media is one category of the bar, every other core's media another. */
  export let coreLabel = '';
  export let limitText = '';
  export let limitTitle = '';
  export let overLimit = false;
  export let nearLimit = false;
  export let onDetails: () => void = () => {};
  /** Start sync lives here, at the top, next to the numbers it affects. It only opens the review; nothing is written until the review is confirmed. */
  export let canStart = false;
  export let startReason = '';
  /** One line naming what is staged, read out with the button so a keyboard or screen-reader user hears what Start sync will review. */
  export let pendingSummary = '';
  export let onStart: () => void = () => {};
  /** Clear all lives next to Start sync, since the staged list itself is in the Details panel. */
  export let hasPending = false;
  export let clearDisabled = false;
  export let onClear: () => void = () => {};
  /** Short status lines that used to sit beside Start sync (slow link, will not fit, over the limit, disconnected). */
  export let notes: { text: string; bad: boolean }[] = [];

  /** While a sync runs the same card carries its progress: text area, bar and action area are reused. */
  export let sync: SyncView | null = null;
  export let onCancel: () => void = () => {};
  $: syncPercent = sync && sync.total ? Math.max(0, Math.min(100, (sync.done / sync.total) * 100)) : 0;

  let startButton: HTMLButtonElement;
  let detailsButton: HTMLButtonElement;
  /** After staging something, keyboard focus goes here: Start sync when it is allowed, else Details. */
  export function focusPrimary() {
    (startButton && !startButton.disabled ? startButton : detailsButton)?.focus();
  }

  const RAMP = ['#5b7f8f', '#6f9f9a', '#7f8fbf', '#9a86b8'];
  const pct = (n: number) => `${Math.max(0, Math.min(100, total ? (n / total) * 100 : 0))}%`;

  $: staged = addBytes > 0 || removeBytes > 0;
  // The bar shows the selected core against everything else, never one segment per build: the selected core's media, every other
  // core's media together, and other data. (With no selected core measured, all the cores' media is one category.)
  $: raw = breakdown?.segments ?? [];
  $: selectedRaw = raw.find((s) => s.platform === activePlatform);
  $: othersBytes = raw.filter((s) => s !== selectedRaw).reduce((n, s) => n + s.bytes_on_disk, 0);
  $: segs = [
    ...(selectedRaw ? [{ key: 'selected', label: coreLabel || (selectedRaw.shortnames[0] ?? selectedRaw.platform), shared: selectedRaw.core_ids.length > 1, bytes: selectedRaw.bytes_on_disk, color: RAMP[0], active: true }] : []),
    ...(othersBytes > 0 ? [{ key: 'others', label: selectedRaw ? 'Other cores’ media' : 'Cores’ media', shared: false, bytes: othersBytes, color: RAMP[2], active: false }] : []),
  ];
  $: activeFound = segs.some((s) => s.active);
  // A removal always sits at the end of the used part of the bar, just before the adding segment, so the
  // two changes read as one stack at the end: what goes, then what comes. The bytes still come out of the
  // active core's segment (or out of "other data" when that core is not measured), which therefore draws
  // at its size after the removal.
  $: activeBytes = segs.find((s) => s.active)?.bytes ?? 0;
  $: removeShown = activeFound ? Math.min(removeBytes, activeBytes) : Math.min(removeBytes, breakdown?.other_bytes ?? 0);
  $: kept = (s: { active: boolean; bytes: number }) => (s.active ? Math.max(0, s.bytes - removeShown) : s.bytes);
  $: otherKept = Math.max(0, (breakdown?.other_bytes ?? 0) - (activeFound ? 0 : removeShown));
  $: label = (() => {
    const parts = [`${size(used)} used`];
    if (breakdown) parts.push(`${segs.map((s) => `${s.label} ${size(s.bytes)}`).concat(`other data ${size(breakdown.other_bytes)}`).join(', ')}`);
    if (addBytes) parts.push(`about ${size(addBytes)} will be added`);
    if (removeBytes) parts.push(`about ${size(removeBytes)} will be removed`);
    parts.push(staged ? `${size(Math.max(freeAfter, 0))} free after sync` : `${size(Math.max(freeNow, 0))} free`);
    return parts.join('. ');
  })();
</script>

<div class="wb-cap" role={sync ? 'region' : 'group'} aria-label={sync ? 'Sync progress' : 'Storage on the Pocket'}>
  {#if sync}
    <div class="wb-cap-text">
      <span><b>{sync.title}</b></span>
      <span class="muted">{sync.phase}</span>
      <span class="wb-cap-free">{sync.line}</span>
    </div>
    <div class="wb-bar" role="progressbar" aria-label="Sync progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow={sync.total ? Math.round(syncPercent) : undefined}>
      <i class="seg k-add" class:indeterminate={!sync.total} style="width:{sync.total ? syncPercent : 40}%"></i>
    </div>
    {#if !sync.preparing}
    <div class="wb-legend">
      <span class="keep" role="note">{sync.note}</span>
      {#if sync.slow}<span role="note">{sync.slow}</span>{/if}
      <span class="wb-actions"><Button variant="ghost" size="xs" on:click={onCancel}>Cancel sync</Button></span>
    </div>
    {/if}
    <span class="sr-only" role="status">{sync.phase}</span>
  {:else if hasSpace}
    <div class="wb-cap-text">
      <span><b>{size(used)}</b> on Pocket</span>
      {#if limitText}<span class="wb-limit" class:bad={overLimit} class:warn={nearLimit} title={limitTitle}>{limitText}</span>{/if}
      {#if overCapacity}
        <span class="wb-cap-free bad">{size(Math.max(0, margin - freeAfter))} too much for this card</span>
      {:else if staged}
        <span class="wb-cap-free">{size(freeNow)} free, <b>{size(Math.max(freeAfter, 0))} after sync</b></span>
      {:else}
        <span class="wb-cap-free">{size(freeNow)} free of {size(total)}</span>
      {/if}
    </div>
    <div class="wb-bar" role="img" aria-label={label}>
      {#if breakdown}
        {#each segs as s (s.key)}
          <i class="seg" style="width:{pct(kept(s))};background:{s.color}"></i>
        {/each}
        <i class="seg k-other" style="width:{pct(otherKept)}"></i>{#if removeShown}<i class="seg k-rm" style="width:{pct(removeShown)}"></i>{/if}
      {:else}
        <i class="seg k-used" class:measuring style="width:{pct(Math.max(0, used - removeBytes))}"></i>{#if removeBytes}<i class="seg k-rm" style="width:{pct(removeBytes)}"></i>{/if}
      {/if}
      {#if addBytes}<i class="seg k-add" class:over={overCapacity} style="width:{pct(addBytes)}"></i>{/if}
    </div>
    <div class="wb-legend">
      {#if breakdown}
        {#each segs as s (s.key)}
          <span><i class="sw" style="background:{s.color}"></i>{s.label}{s.shared ? ' (media shared with other builds)' : ''} {size(s.bytes)}</span>
        {/each}
        <span title="Other cores, saves, screenshots and system files"><i class="sw k-other"></i>Other data {size(breakdown.other_bytes)}</span>
      {:else}
        <span><i class="sw k-used"></i>Used {size(used)}</span>
        {#if measuring}<span class="muted" role="status">Measuring what is on the card…</span>{/if}
      {/if}
      {#if removeBytes}<span><i class="sw k-rm"></i>Removing about {size(removeBytes)}</span>{/if}
      {#if addBytes}<span><i class="sw k-add" class:over={overCapacity}></i>Adding about {size(addBytes)}</span>{/if}
      <span class="wb-actions">
        <Button variant="ghost" ariaHaspopup="dialog" bind:el={detailsButton} on:click={onDetails}>Details</Button>
        <Button variant="ghost" disabled={clearDisabled || !hasPending} on:click={onClear}>Clear all</Button>
        <Button variant="primary" disabled={!canStart} title={canStart ? '' : startReason} aria-describedby="cap-start-desc" bind:el={startButton} on:click={onStart}>Start sync</Button>
        <span id="cap-start-desc" class="sr-only">{canStart ? `Opens the review of: ${pendingSummary}. Nothing is written until you confirm.` : startReason}</span>
      </span>
    </div>
    {#if notes.length}
      <div class="wb-notes">{#each notes as n}<span class:bad={n.bad} role={n.bad ? 'alert' : 'note'}>{n.text}</span>{/each}</div>
    {/if}
  {:else}
    <div class="wb-cap-text"><span>{busy ? 'Reading the card…' : 'Storage information is not available for this card.'}</span></div>
  {/if}
</div>

<style>
  .wb-cap{flex-shrink:0;background:var(--bg-surface);border:1px solid var(--border);border-radius:12px;padding:14px 16px}
  .wb-cap-text{display:flex;flex-wrap:wrap;gap:6px 18px;font-size:13px;color:var(--text-secondary);margin-bottom:10px}
  .wb-cap-text b{color:var(--text)}
  .wb-cap-free{margin-left:auto}.wb-cap-free.bad{color:var(--danger-text);font-weight:700}
  .wb-limit.bad{color:var(--danger-text);font-weight:700}.wb-limit.warn{color:var(--warn-text)}
  .wb-bar{display:flex;height:14px;border-radius:99px;background:var(--bg-hover);overflow:hidden}
  .seg{display:block;height:100%;min-width:0;transition:width .25s;border-right:1px solid var(--bg-surface)}
  .seg[style*="width:0%"]{display:none}
  .k-used{background:var(--text-faint)}.k-other{background:var(--bg-btn)}.k-add{background:var(--accent-solid)}.k-add.over{background:var(--danger-text)}
  .k-rm{background:repeating-linear-gradient(45deg,var(--danger-bg-strong),var(--danger-bg-strong) 4px,var(--danger-bg-strong) 4px,var(--danger-bg-strong) 8px)}
  .measuring{animation:cap-pulse 1.4s ease-in-out infinite}
  @keyframes cap-pulse{50%{opacity:.55}}
  @media (prefers-reduced-motion:reduce){.measuring{animation:none}.seg{transition:none}}
  .wb-legend{display:flex;flex-wrap:wrap;align-items:center;gap:6px 16px;margin-top:10px;font-size:12px;color:var(--text-secondary)}
  .wb-legend .sw{display:inline-block;width:10px;height:10px;border-radius:2px;margin-right:6px;vertical-align:-1px}
  .wb-legend .muted{color:var(--text-muted)}
  .keep{color:var(--warn-text)}
  .indeterminate{animation:cap-slide 1.3s ease-in-out infinite alternate}
  @keyframes cap-slide{from{margin-left:0}to{margin-left:60%}}
  @media (prefers-reduced-motion:reduce){.indeterminate{animation:none}}
  .wb-cap-text .muted{color:var(--text-muted)}
  .wb-notes{display:flex;flex-wrap:wrap;gap:4px 16px;margin-top:8px;font-size:12px;color:var(--warn-text)}
  .wb-notes .bad{color:var(--danger-text);font-weight:650}
  .wb-actions{margin-left:auto;display:flex;align-items:center;gap:8px}
  .wb-actions :global(button){font-size:12px;padding:5px 14px}
  .sr-only{position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0 0 0 0);white-space:nowrap}
</style>
