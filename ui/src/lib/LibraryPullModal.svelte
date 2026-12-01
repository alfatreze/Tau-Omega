<script lang="ts">
  // On-demand Sync / Pull modal letting a Core or Game view inspect and pull new ROMs from the Library.
  import { onMount } from 'svelte';
  import { Badge, Button, Modal } from '@ui';
  import { errorMessage } from './backend';
  import { size } from './coresFormat';
  import { matchesGameGroup, type GameGroup } from './gameVariants';
  import {
    librarySourcesList,
    offlineIntentExecute,
    offlineIntentQueue,
    offlineIntentReconcile,
    vaultListItems,
  } from './tau-api';
  import { refreshOfflineReconcile } from './systemStore';
  import type { LibrarySourceConfig, VaultItemRecord } from './generated';

  export let card = '';
  export let cardLabel = '';
  export let hardwareId = 'analogue_pocket';
  export let platformId = '';
  export let destFolderRel = '';
  export let existingFilenames: string[] = [];
  export let gameGroup: GameGroup | null = null;
  export let onClose: () => void = () => {};
  export let onPulled: (summary: string) => void | Promise<void> = () => {};

  type CandidateRow = {
    key: string;
    item: VaultItemRecord;
    fileName: string;
    sourceName: string;
    absPath: string;
    onCard: boolean;
  };

  let loading = true;
  let busy = false;
  let error = '';
  let rows: CandidateRow[] = [];
  let selectedKeys = new Set<string>();

  const fileNameOnly = (p: string) => p.split(/[/\\]/).filter(Boolean).pop() ?? p;

  onMount(async () => {
    loading = true;
    error = '';
    try {
      const [vaultItems, srcs] = await Promise.all([
        vaultListItems(platformId || null, null),
        librarySourcesList(),
      ]);
      const srcMap = new Map<string, LibrarySourceConfig>(srcs.map((s) => [s.id, s]));
      const existingSet = new Set(existingFilenames.map((n) => fileNameOnly(n).toLowerCase()));
      const nextRows: CandidateRow[] = [];

      for (const item of vaultItems) {
        const src = srcMap.get(item.source_id);
        if (!src || src.kind !== 'local_vault') continue;
        const fname = fileNameOnly(item.rel_path);
        if (gameGroup && !matchesGameGroup(gameGroup, fname) && !matchesGameGroup(gameGroup, item.title)) {
          continue;
        }
        const key = `${item.source_id}:${item.rel_path}`;
        const onCard = existingSet.has(fname.toLowerCase());
        nextRows.push({
          key,
          item,
          fileName: fname,
          sourceName: src.name,
          absPath: `${src.location.replace(/\/+$/, '')}/${item.rel_path.replace(/^\/+/, '')}`,
          onCard,
        });
      }

      rows = nextRows.sort((a, b) => Number(a.onCard) - Number(b.onCard) || a.fileName.localeCompare(b.fileName));
      selectedKeys = new Set(rows.filter((r) => !r.onCard).map((r) => r.key));
    } catch (e) {
      error = errorMessage(e);
    } finally {
      loading = false;
    }
  });

  function toggleRow(key: string) {
    const next = new Set(selectedKeys);
    if (next.has(key)) next.delete(key);
    else next.add(key);
    selectedKeys = next;
  }

  function destRelFor(fname: string): string {
    const cleanDir = destFolderRel.trim().replace(/^\/+|\/+$/g, '');
    if (cleanDir) return `${cleanDir}/${fname}`;
    const plat = (platformId || 'common').trim() || 'common';
    if (hardwareId === 'dspico') {
      return plat === 'nds' || plat === 'common' ? `roms/nds/${fname}` : `roms/${plat}/${fname}`;
    }
    if (hardwareId === 'game_bub') return `ROMs/${fname}`;
    return `Assets/${plat}/common/${fname}`;
  }

  async function pullSelected() {
    const chosen = rows.filter((r) => selectedKeys.has(r.key));
    if (!card || chosen.length === 0) return;
    busy = true;
    error = '';
    try {
      const intentIds: string[] = [];
      for (const r of chosen) {
        const rec = await offlineIntentQueue({
          cardKey: card,
          cardLabel: cardLabel || fileNameOnly(card),
          targetId: hardwareId || 'analogue_pocket',
          opKind: 'copy_to_card',
          title: gameGroup?.title ?? (r.item.canonical_title || r.item.title || r.fileName),
          sourcePath: r.absPath,
          destRelPath: destRelFor(r.fileName),
        });
        intentIds.push(rec.id);
      }
      const plan = await offlineIntentReconcile(card);
      const report = await offlineIntentExecute({
        card,
        confirmation: plan.plan_id,
        includeConflicts: false,
        intentIds,
      });
      await refreshOfflineReconcile(card);
      await onPulled(
        `Synced from Library: ${report.applied} copied, ${report.already_satisfied} already on card.`,
      );
      onClose();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  $: pickedCount = rows.filter((r) => selectedKeys.has(r.key)).length;
</script>

<Modal
  eyebrow="LIBRARY SYNC"
  title={gameGroup ? `Pull Library variants for ${gameGroup.title}` : `Pull ${platformId.toUpperCase()} ROMs from Library`}
  size="lg"
  {busy}
  closeLabel="Cancel"
  on:close={onClose}
>
  <div class="lpm" data-testid="library-pull-modal">
    {#if loading}
      <p class="lpm-note" role="status">Checking Library for matching ROMs…</p>
    {:else if rows.length === 0}
      <p class="lpm-empty">
        No matching local Library ROMs found for {gameGroup ? `"${gameGroup.title}"` : platformId.toUpperCase()}. Scan a local ROM folder in <strong>Library</strong> or <strong>Settings → Library</strong> first.
      </p>
    {:else}
      <p class="lpm-note">
        Destination folder on card: <code>{destFolderRel || destRelFor('<file>').replace(/\/<file>$/, '')}</code>
      </p>
      <ul class="lpm-list" aria-label="Available Library ROMs">
        {#each rows as r (r.key)}
          <li data-testid="lpm-row">
            <label class="lpm-row-label">
              <input type="checkbox" checked={selectedKeys.has(r.key)} on:change={() => toggleRow(r.key)} />
              <span class="lpm-row-info">
                <strong>{r.fileName}</strong>
                <small>{r.sourceName} · {size(r.item.bytes)}</small>
              </span>
              <Badge tone={r.onCard ? 'neutral' : 'accent'} size="sm">
                {r.onCard ? 'Already on card' : 'New in Library'}
              </Badge>
            </label>
          </li>
        {/each}
      </ul>
    {/if}

    {#if error}
      <p class="lpm-err" role="alert">{error}</p>
    {/if}
  </div>

  <svelte:fragment slot="footer">
    {#if rows.length > 0}
      <Button variant="primary" size="md" disabled={busy || loading || pickedCount === 0} on:click={pullSelected}>
        {busy ? 'Syncing…' : `Pull ${pickedCount} ${pickedCount === 1 ? 'ROM' : 'ROMs'} to card`}
      </Button>
    {/if}
  </svelte:fragment>
</Modal>

<style>
  .lpm { display: grid; gap: 12px; }
  .lpm-note { margin: 0; font-size: 12.5px; color: var(--text-secondary); }
  .lpm-empty { margin: 0; padding: 14px; border-radius: 10px; background: var(--bg-elevated); border: 1px dashed var(--border); font-size: 13px; color: var(--text-muted); line-height: 1.5; }
  .lpm-list { list-style: none; margin: 0; padding: 0; border: 1px solid var(--border); border-radius: 10px; max-height: 300px; overflow: auto; }
  .lpm-list li { border-bottom: 1px solid var(--border); }
  .lpm-list li:last-child { border-bottom: 0; }
  .lpm-row-label { display: flex; align-items: center; gap: 10px; padding: 10px 12px; cursor: pointer; }
  .lpm-row-label:hover { background: var(--bg-elevated); }
  .lpm-row-info { flex: 1; min-width: 0; display: grid; gap: 2px; }
  .lpm-row-info strong { font-size: 13px; color: var(--text); overflow-wrap: anywhere; }
  .lpm-row-info small { font-size: 11.5px; color: var(--text-muted); }
  .lpm-err { margin: 0; font-size: 12.5px; color: var(--danger-text); }
</style>
