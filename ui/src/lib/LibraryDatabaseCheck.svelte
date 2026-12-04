<script lang="ts">
  /** Checking a folder's files against game databases (D-041): what would be downloaded, then what was found. */
  import { onMount } from 'svelte';
  import { Badge, Button, Icon, Modal } from '@ui';
  import { errorMessage } from './backend';
  import { resolvePlatformMeta } from './platformCatalog';
  import {
    gameDatabaseCheck,
    gameDatabasePlan,
    vaultEnricherConfigGet,
    vaultEnricherConfigSet,
    type DatabasePlan,
    type DatabaseReport,
  } from './tau-api';

  export let sourceId = '';
  /** What is checked: a library folder, unless told otherwise (an import review checks its own files). */
  export let loadPlan: () => Promise<DatabasePlan> = () => gameDatabasePlan(sourceId);
  export let runCheck: (refresh: boolean) => Promise<DatabaseReport> = (refresh) => gameDatabaseCheck(sourceId, refresh);
  export let nothing = 'There is nothing new to check in this folder.';
  export let onClose: () => void;
  export let onChanged: () => Promise<void> | void = async () => {};

  let plan: DatabasePlan | null = null;
  let report: DatabaseReport | null = null;
  let refresh = false;
  let busy = false;
  let failure = '';

  $: toDownload = plan ? plan.databases.filter((d) => refresh || !d.downloaded) : [];
  $: downloadKb = toDownload.reduce((sum, d) => sum + d.approx_kb, 0);

  const size = (kb: number) => (kb >= 1024 ? `${(kb / 1024).toFixed(1)} MB` : `${kb} KB`);
  const files = (n: number) => `${n} ${n === 1 ? 'file' : 'files'}`;

  async function work(step: () => Promise<void>) {
    busy = true;
    failure = '';
    try {
      await step();
    } catch (err) {
      failure = errorMessage(err);
    } finally {
      busy = false;
    }
  }

  const load = async () => {
    plan = await loadPlan();
  };

  const turnOn = () =>
    work(async () => {
      await vaultEnricherConfigSet({ ...(await vaultEnricherConfigGet()), use_game_databases: true });
      await load();
    });

  const check = () =>
    work(async () => {
      report = await runCheck(refresh);
      await onChanged();
    });

  onMount(() => void work(load));
</script>

<Modal title="Check against game databases" size="lg" {busy} {onClose}>
  <div class="ldc" data-testid="library-database-check">
    {#if failure}
      <p class="ldc-warn" role="alert">{failure}</p>
    {/if}
    {#if report}
      <p role="status">
        Checked {files(report.checked)}: {report.matched} matched, {report.refiled} moved to another system.
        {#if report.unsure}{files(report.unsure)} listed under more than one system and left as before.{/if}
      </p>
      {#if report.failed.length}
        <ul class="ldc-warn">
          {#each report.failed as line}<li>{line}</li>{/each}
        </ul>
      {/if}
      {#if report.matches.length}
        <ul class="ldc-list" data-testid="ldc-matches">
          {#each report.matches as m (m.rel_path)}
            <li>
              <span><strong>{m.title}</strong><small>{m.rel_path}</small></span>
              <Badge tone="neutral" size="sm">{resolvePlatformMeta(m.platform_id).name} · {m.set}</Badge>
            </li>
          {/each}
        </ul>
      {/if}
    {:else if plan}
      <p>
        Omega can compare your files with published lists of exact game copies, to give them the right system and name.
        The comparison happens on this computer. Downloading a list shows GitHub which list you asked for, and nothing
        about your files.
      </p>
      <p class="ldc-note">Only exact copies match. Hacks, translations and your own conversions usually will not.</p>
      {#if !plan.files}
        <p role="status">{nothing}</p>
      {:else}
        <p>
          {files(plan.files)} to check{#if plan.without_database}; {files(plan.without_database)} of a kind no list covers{/if}.
        </p>
        <ul class="ldc-list" data-testid="ldc-databases">
          {#each plan.databases as d (d.set + d.name)}
            <li>
              <span><strong>{d.name}</strong><small>{d.set}</small></span>
              <Badge tone={d.downloaded && !refresh ? 'accent' : 'neutral'} size="sm">
                {d.downloaded && !refresh ? 'Saved' : size(d.approx_kb)}
              </Badge>
            </li>
          {/each}
        </ul>
        {#if plan.databases.some((d) => d.downloaded)}
          <label class="ldc-chk">
            <input type="checkbox" bind:checked={refresh} />
            <span>Download saved lists again</span>
          </label>
        {/if}
      {/if}
      <p class="ldc-note">Lists: libretro-database (CC BY-SA 4.0), built from No-Intro and TOSEC.</p>
    {:else if busy}
      <p role="status">Looking at your files…</p>
    {/if}
  </div>
  <svelte:fragment slot="footer">
    <Button variant="ghost" size="sm" disabled={busy} on:click={onClose}>{report ? 'Done' : 'Cancel'}</Button>
    {#if plan && !report}
      {#if !plan.enabled}
        <Button variant="primary" size="sm" disabled={busy} on:click={turnOn}>Turn on game databases</Button>
      {:else}
        <Button variant="primary" size="sm" disabled={busy || !plan.files} on:click={check}>
          <Icon name="magnifying-glass" size={13} />
          {#if busy}Checking…{:else if toDownload.length}Download about {size(downloadKb)} and check{:else}Check files{/if}
        </Button>
      {/if}
    {/if}
  </svelte:fragment>
</Modal>

<style>
  .ldc { display: grid; gap: 10px; }
  .ldc p { margin: 0; }
  .ldc-note { color: var(--text-muted); font-size: 12px; }
  .ldc-warn { color: var(--warn-text); margin: 0; }
  .ldc-list { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; max-height: 260px; overflow: auto; }
  .ldc-list li { display: flex; justify-content: space-between; align-items: center; gap: 10px; }
  .ldc-list span { display: grid; min-width: 0; }
  .ldc-list small { color: var(--text-muted); overflow-wrap: anywhere; }
  .ldc-chk { display: flex; gap: 8px; align-items: center; }
</style>
