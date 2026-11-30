<script lang="ts">
  // Advanced sync option: Skip silence. Whether silence at the start and end of tracks is measured at sync (and the limits that decide what counts), and
  // the way into adjusting the tracks already on the card. Saved straight to the preferences every sync reads. docs/SKIP_SILENCE.md.
  import { onMount } from 'svelte';
  import SkipSilenceSheet from './SkipSilenceSheet.svelte';
  import { Button, Modal, ToggleSwitch } from '@ui';
  import { errorMessage } from './backend';
  import { getPrefs, setPrefs } from './tau-api';
  import type { PrefsView, TrimSettings } from './types';
  export let card = ''; export let mediaRoot = ''; export let close: () => void;
  let prefs: PrefsView | null = null; let notice = ''; let adjusting = false;
  onMount(async () => { try { prefs = await getPrefs(); } catch (e) { notice = `Could not read preferences: ${errorMessage(e)}`; } });
  async function changeTrim(part: Partial<TrimSettings>, message = 'Saved.') {
    if (!prefs) return;
    try { prefs = await setPrefs({ ...prefs, trim: { ...prefs.trim, ...part } }); notice = message; }
    catch (error) { notice = `Could not save: ${errorMessage(error)}`; }
  }
  const DB_CHOICES = [-80, -75, -70, -65, -60, -55, -50, -45, -40];
  const LEAD_CHOICES = [0, 100, 200, 500, 1000];
  const TAIL_CHOICES = [0, 250, 500, 1000, 2000];
  const MIN_CHOICES = [1000, 2000, 3000, 5000, 10000];
  const secs = (ms: number) => (ms < 1000 ? `${ms} ms` : `${ms / 1000} s`);
</script>
<Modal
  eyebrow="ADVANCED SYNC OPTION"
  title="Skip silence"
  titleId="so-title"
  size="lg"
  busy={adjusting}
  closeLabel="Done"
  autofocusClose={true}
  on:close={close}
>
  {#if prefs}
    {@const t = prefs.trim}
          <div class="ss-row"><div><b>Skip silence</b><small>Measured when you sync and saved as a small <code>tau-skip.bin</code> file in each album folder; your music files are never changed. The player skips the silence when its own Skip silence switch is on (a player version that supports it, MP3 first).</small></div>
        <div><ToggleSwitch checked={t.enabled} label="Skip silence" on:click={() => changeTrim({ enabled: !t.enabled }, t.enabled ? 'Silence will not be measured.' : 'Silence will be measured at the next sync.')} /></div></div>
      {#if t.enabled}
        <div class="ss-row"><div><b>Counts as silence below</b><small>-60 dB is quiet enough to be inaudible on headphones in a normal room. Lower catches only digital silence; higher also trims soft room noise and fade tails.</small></div>
          <select aria-label="Silence level" value={t.threshold_db10} on:change={(e) => changeTrim({ threshold_db10: Number(e.currentTarget.value) })}>{#each DB_CHOICES as d}<option value={d * 10}>{d} dB{d === -60 ? ' (default)' : ''}</option>{/each}</select></div>
        <div class="ss-row"><div><b>Silence left before the first sound</b><small>A natural attack is not silence, so the track starts a little before it.</small></div>
          <select aria-label="Silence kept at the start" value={t.lead_margin_ms} on:change={(e) => changeTrim({ lead_margin_ms: Number(e.currentTarget.value) })}>{#each LEAD_CHOICES as k}<option value={k}>{secs(k)}{k === 200 ? ' (default)' : ''}</option>{/each}</select></div>
        <div class="ss-row"><div><b>Silence left after the last sound</b><small>A natural decay is not silence, so the track ends a little after it.</small></div>
          <select aria-label="Silence kept at the end" value={t.tail_margin_ms} on:change={(e) => changeTrim({ tail_margin_ms: Number(e.currentTarget.value) })}>{#each TAIL_CHOICES as k}<option value={k}>{secs(k)}{k === 500 ? ' (default)' : ''}</option>{/each}</select></div>
        <div class="ss-row"><div><b>Only skip silences of at least</b><small>Shorter ones are left alone, so normal gaps stay. Silence in the middle of a track is never skipped.</small></div>
          <select aria-label="Smallest silence" value={t.min_ms} on:change={(e) => changeTrim({ min_ms: Number(e.currentTarget.value) })}>{#each MIN_CHOICES as k}<option value={k}>{secs(k)}{k === 2000 ? ' (default)' : ''}</option>{/each}</select></div>
      {/if}
    <div class="ss-row"><div><b>Adjust tracks already on the card</b><small>See what is skipped on each track, change it by hand, or mark a track as never skipped. Works on what the card holds now, without syncing.{mediaRoot ? '' : ' Open a card with a music player core first.'}</small></div>
      <div><Button variant="secondary" size="sm" disabled={!mediaRoot} on:click={() => (adjusting = true)}>Adjust tracks…</Button></div></div>
    {#if adjusting}<SkipSilenceSheet {card} {mediaRoot} close={() => (adjusting = false)} />{/if}
    <p class="ss-notice" role="status">{notice}</p>
  {:else}<p class="ss-notice">{notice || 'Loading…'}</p>{/if}
</Modal>
<style>
  .ss-row{display:flex;justify-content:space-between;align-items:center;gap:16px;padding:10px 0;border-top:1px solid var(--border)}
  .ss-row > div:first-child{display:flex;flex-direction:column;gap:2px;min-width:0}.ss-row small{color:var(--text-muted);font-size:12px}
  .ss-row select{background:var(--bg-app);color:var(--text);border:1px solid var(--border);border-radius:8px;padding:8px 10px;font-size:13px}
  .ss-notice{min-height:1.2em;font-size:12px;color:var(--text-muted);margin:8px 0 0}
</style>
