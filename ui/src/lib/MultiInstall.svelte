<script lang="ts">
  // Install several catalog cores in one reviewed step: each zip is downloaded and vetted in turn, then all of them go to the same install plan
  // (UpdatePlanView for Pocket, or gamebubPlanInstall/Execute for Game Bub). Nothing is written to the card before the plan is confirmed.
  import { onMount } from 'svelte';
  import UpdatePlanView from './UpdatePlanView.svelte';
  import { Button, Modal } from '@ui';
  import { errorMessage } from './backend';
  import { size } from './marketplace';
  import { gamebubDownloadCore, gamebubExecuteInstall, gamebubPlanInstall, marketplaceDownload } from './tau-api';
  import type { DeviceKind, GameBubInstallPlan } from './types';
  export let card = ''; export let device: DeviceKind = 'analogue_pocket'; export let cores: { id: string; name: string }[] = []; export let close: () => void; export let installed: () => void = () => {};

  type Row = { id: string; name: string; state: 'waiting' | 'downloading' | 'ok' | 'failed'; note: string; path: string; sha256?: string; plan?: GameBubInstallPlan };
  let rows: Row[] = cores.map((c) => ({ id: c.id, name: c.name, state: 'waiting', note: '', path: '' }));
  let reviewing = false; let done = false; let gbBusy = false; let gbError = '';
  $: ready = rows.filter((r) => r.state === 'ok');
  $: finished = rows.every((r) => r.state === 'ok' || r.state === 'failed');
  const cardName = (c: string) => c.split('/').filter(Boolean).pop() ?? c;

  onMount(async () => {
    for (const r of rows) {
      r.state = 'downloading'; rows = rows;
      try {
        if (device === 'game_bub') {
          const d = await gamebubDownloadCore(r.id);
          const plan = await gamebubPlanInstall(card, d.path, r.id, d.sha256);
          r.path = d.path; r.sha256 = d.sha256; r.plan = plan; r.state = 'ok';
          r.note = `${size(d.bytes)} · checksum verified`;
        } else {
          const d = await marketplaceDownload(r.id, null);
          r.path = d.download.path; r.state = 'ok';
          r.note = `${size(d.download.bytes)} · ${d.download.checksum === 'Verified' ? 'checksum verified' : 'no checksum published'}`;
        }
      } catch (e) { r.state = 'failed'; r.note = errorMessage(e); }
      rows = rows;
    }
  });
  const onInstalled = () => { done = true; installed(); };

  async function runGameBubInstalls() {
    gbBusy = true; gbError = '';
    try {
      for (const r of ready) {
        if (!r.plan) continue;
        await gamebubExecuteInstall(card, r.path, r.id, r.sha256 ?? null, r.plan.id);
      }
      onInstalled();
    } catch (e) {
      gbError = errorMessage(e);
    } finally {
      gbBusy = false;
    }
  }
</script>
<Modal
  eyebrow="INSTALL TOGETHER"
  title={`${cores.length} cores on ${cardName(card)}`}
  titleId="mi-title"
  size="lg"
  closeLabel={done ? 'Done' : 'Cancel'}
  autofocusClose={true}
  on:close={close}
>
  {#if !reviewing}
    <p class="mi-note">Omega downloads each core, checks it, and then shows one plan for all of them. Nothing is written yet.</p>
    <ul class="mi-list" aria-label="Cores to install">
      {#each rows as r}<li><b>{r.name}</b><span class:bad={r.state === 'failed'} class:ok={r.state === 'ok'}>{r.state === 'waiting' ? 'Waiting' : r.state === 'downloading' ? 'Downloading and checking…' : r.state === 'ok' ? `Ready · ${r.note}` : `Left out: ${r.note}`}</span></li>{/each}
    </ul>
  {:else if device === 'game_bub'}
    <p class="mi-note">Writes {ready.reduce((n, r) => n + (r.plan?.files_to_write.length ?? 0), 0)} file(s) into <code>/cores/</code> on {cardName(card)}. Existing files are backed up outside the card first.</p>
    {#if gbError}<p class="bad">{gbError}</p>{/if}
    {#if done}<p class="ok">Installed {ready.length} Game Bub {ready.length === 1 ? 'core' : 'cores'}.</p>{/if}
  {:else}
    <UpdatePlanView zips={ready.map((r) => r.path)} cardPath={card} on:installed={onInstalled} />
  {/if}
  <svelte:fragment slot="footer">
    {#if !reviewing}
      <Button variant="primary" size="md" disabled={!finished || !ready.length} on:click={() => (reviewing = true)}>{finished ? (ready.length ? `Review ${ready.length === 1 ? 'the install' : `${ready.length} installs`}` : 'Nothing could be downloaded') : 'Downloading…'}</Button>
    {:else if device === 'game_bub' && !done}
      <Button variant="primary" size="md" disabled={gbBusy} on:click={runGameBubInstalls}>{gbBusy ? 'Installing…' : `Install ${ready.length} to card`}</Button>
    {/if}
  </svelte:fragment>
</Modal>
<style>
  .mi-note{font-size:12.5px;color:var(--text-muted);line-height:1.55}.mi-list{list-style:none;margin:10px 0;padding:0;border:1px solid var(--border);border-radius:10px}
  .mi-list li{display:flex;justify-content:space-between;gap:12px;padding:9px 12px;border-bottom:1px solid var(--bg-hover);font-size:13px}.mi-list li:last-child{border:0}
  .mi-list span{color:var(--text-muted);text-align:right}.mi-list span.ok,.ok{color:var(--accent-soft-text)}.mi-list span.bad,.bad{color:var(--danger-text)}
</style>
