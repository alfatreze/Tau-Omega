<script lang="ts">
  /** The files the last scan saw and did not list, with why (D-042). Ones an import left out can be brought back, others can be given a system. */
  import { Badge, Button, Modal, Select } from '@ui';
  import { ALL_CATALOG_PLATFORMS } from './platformCatalog';
  import { errorMessage } from './backend';
  import { vaultBringBack, vaultSetSystem, vaultUnlisted, type UnlistedFiles } from './tau-api';
  import { startVaultScan } from './vaultScanStore';
  import type { LibrarySourceConfig, VaultItemRecord } from './generated';

  export let sources: LibrarySourceConfig[] = [];
  /** Read again whenever the library's files change. */
  export let items: VaultItemRecord[] = [];
  export let onChanged: () => Promise<void> | void = async () => {};

  const REASONS: Record<string, string> = {
    kept_out: 'You left it out when importing',
    document: 'Document, picture, save or playlist',
    audio: 'Audio',
    unused: 'No system or core uses this type',
    zip_no_game: 'ZIP with no game inside',
  };
  const SHOWN = 500;

  let lists: UnlistedFiles[] = [];
  let open = false;
  let busy = false;
  let failure = '';

  async function load() {
    lists = await vaultUnlisted().catch(() => []);
  }

  $: items, sources, void load();
  $: total = lists.reduce((sum, l) => sum + l.total, 0);
  $: nameOf = (id: string) => sources.find((s) => s.id === id)?.name ?? id;

  let choosing = '';
  let system = ALL_CATALOG_PLATFORMS[0]?.id ?? '';

  /** The user's word beats every rule (D-040), so the next scan lists the file. */
  const list = (sourceId: string, relPath: string) => change(sourceId, () => vaultSetSystem(sourceId, relPath, system));
  const bringBack = (sourceId: string, relPath: string) => change(sourceId, () => vaultBringBack(sourceId, relPath));

  async function change(sourceId: string, step: () => Promise<unknown>) {
    const source = sources.find((s) => s.id === sourceId);
    if (!source) return;
    busy = true;
    failure = '';
    try {
      await step();
      choosing = '';
      await startVaultScan(source, false, async () => await onChanged());
      await load();
    } catch (err) {
      failure = errorMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

{#if total}
  <p class="lun" data-testid="library-unlisted-count">
    <span>{total.toLocaleString()} other {total === 1 ? 'file' : 'files'} not listed.</span>
    <Button variant="ghost" size="xs" on:click={() => (open = true)}>Show why</Button>
  </p>
{/if}

{#if open}
  <Modal title="Files not listed" size="lg" {busy} onClose={() => (open = false)}>
    <div class="lun-body" data-testid="library-unlisted">
      <p>The last scan saw these and did not list them as games. Nothing has been moved or removed. If one is a game, say which system it is for.</p>
      {#if failure}<p role="alert">{failure}</p>{/if}
      {#each lists as entry (entry.source_id)}
        <h3>{nameOf(entry.source_id)}</h3>
        <ul>
          {#each entry.files.slice(0, SHOWN) as f (f.rel_path)}
            <li>
              <span class="mono">{f.rel_path}</span>
              <Badge tone="neutral" size="sm">{REASONS[f.why] ?? f.why}</Badge>
              {#if f.why === 'kept_out'}
                <Button variant="secondary" size="xs" disabled={busy} ariaLabel={`Bring back ${f.rel_path}`} on:click={() => bringBack(entry.source_id, f.rel_path)}>Bring back</Button>
              {:else if choosing === `${entry.source_id}:${f.rel_path}`}
                <Select ariaLabel={`System for ${f.rel_path}`} bind:value={system}>
                  {#each ALL_CATALOG_PLATFORMS as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
                </Select>
                <Button variant="primary" size="xs" disabled={busy} on:click={() => list(entry.source_id, f.rel_path)}>List it as a game</Button>
                <Button variant="ghost" size="xs" disabled={busy} on:click={() => (choosing = '')}>Cancel</Button>
              {:else}
                <Button variant="ghost" size="xs" disabled={busy} ariaLabel={`Choose a system for ${f.rel_path}`} on:click={() => (choosing = `${entry.source_id}:${f.rel_path}`)}>It is a game…</Button>
              {/if}
            </li>
          {/each}
        </ul>
        {#if entry.total > Math.min(SHOWN, entry.files.length)}<p><small>and {(entry.total - Math.min(SHOWN, entry.files.length)).toLocaleString()} more.</small></p>{/if}
      {/each}
    </div>
    <svelte:fragment slot="footer">
      <Button variant="primary" size="sm" disabled={busy} on:click={() => (open = false)}>Done</Button>
    </svelte:fragment>
  </Modal>
{/if}

<style>
  .lun { display: flex; gap: 8px; align-items: center; margin: 0; font-size: 12px; color: var(--text-muted); }
  .lun-body { display: grid; gap: 10px; font-size: 13px; line-height: 1.5; }
  .lun-body h3 { font-size: 13px; }
  .lun-body p, .lun-body h3 { margin: 0; }
  .lun-body ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; }
  .lun-body li { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .lun-body li span { overflow-wrap: anywhere; }
</style>
