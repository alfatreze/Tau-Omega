<script lang="ts">
  // Meter Lab: one workspace. Pick a meter, see it drawn by Tau Alpha's real meter code (a pinned lab drop), and edit the presets it offers
  // on your Pocket; every change shows in the preview as you make it. The meter list and the controls are Omega's own; the lab only draws.
  import MeterPresets from './MeterPresets.svelte';

  export let mediaRoot = '';
  export let cardLabel = '';
  export let card = '';
  export let embedded = false;
</script>
<section class="page" class:embedded aria-labelledby={embedded ? undefined : 'meters-title'} aria-label={embedded ? 'Meter Lab' : undefined}>
  {#if embedded}
    <p class="lede embedded-lede">See each meter drawn by the real Pocket code and shape the presets it offers on your Pocket.</p>
  {:else}
    <header><div><p class="eyebrow">METER LAB</p><h1 id="meters-title">Meter Lab</h1><p class="lede">See each meter drawn by the real Pocket code and shape the presets it offers on your Pocket.</p></div></header>
  {/if}

  <MeterPresets {mediaRoot} {cardLabel} {card} />
</section>
<style>
  /* A workspace (meter list, preview, controls side by side), so it may use more of the window than a text page. */
  .page{max-width:1480px;padding-right:clamp(64px,7vw,96px)}   /* keeps the content clear of the floating help button */
  .page.embedded{max-width:none;padding:4px 0 16px;margin:0}
  .embedded-lede{margin:0 0 14px;font-size:13.5px}
</style>
