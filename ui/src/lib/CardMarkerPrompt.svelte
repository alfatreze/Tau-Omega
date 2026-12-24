<script lang="ts">
  import { Button } from '@ui';
  import { cardMarkerStatus, setCardMarker } from './tau-api';
  import { errorMessage } from './backend';
  import type { MarkerStatus } from './types';
  /** The card folder currently open. */
  export let card = '';

  let status: MarkerStatus | null = null; let busy = false; let notice = '';
  let askedFor = '';
  $: if (card && card !== askedFor) { askedFor = card; void load(); }
  async function load() { try { status = await cardMarkerStatus(card); } catch { status = null; } }
  async function answer(setting: 'on' | 'off') {
    busy = true; notice = '';
    try { status = await setCardMarker(setting, card); }
    catch (error) { notice = `Could not save that: ${errorMessage(error)}`; }
    finally { busy = false; }
  }
</script>
{#if status && status.applies && status.is_card && status.setting === 'ask'}
  <div class="marker-bar" role="region" aria-label="Spotlight on this card">
    <span>macOS searches your card in the background, which slows copying and can block Eject. Tau Omega can stop that with one small, empty file on this card and on cards you write to later. The Pocket ignores it.</span>
    <span class="marker-actions"><Button variant="primary" size="sm" disabled={busy} on:click={() => answer('on')}>Stop it</Button><Button variant="ghost" size="sm" disabled={busy} on:click={() => answer('off')}>No thanks</Button></span>
    {#if notice}<span class="marker-error" role="alert">{notice}</span>{/if}
  </div>
{/if}
<style>
  .marker-bar{display:flex;flex-wrap:wrap;gap:10px 16px;align-items:center;justify-content:space-between;margin:12px 16px 14px;padding:12px 56px 12px 16px;border:1px solid var(--border-strong);border-radius:10px;background:var(--info-bg);color:var(--text);font-size:13px;line-height:1.5}
  .marker-actions{display:flex;gap:8px}.marker-error{flex-basis:100%;color:var(--danger-text)}
</style>
