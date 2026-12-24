<script lang="ts">
  import { libraryDest } from './cardDest';
  // Modal for sending 1 or more Library titles (primary or all variants) to any bound card / system / core.
  import { onMount } from 'svelte';
  import { Badge, Button, Modal, Select } from '@ui';
  import { errorMessage } from './backend';
  import { get } from 'svelte/store';
  import { matchingPlugins } from './pluginMatch';
  import { activationOf, pluginSettings } from './pluginSettingsStore';
  import PluginSendModal from './PluginSendModal.svelte';
  import { plural, size } from './coresFormat';
  import { primaryFiles, type GameGroup, type GameVariantFile } from './gameVariants';
  import { bytesWithTracks, discIndex } from './discSetsStore';
  import {
    coreDetail,
    coresTree,
    listMountedCards,
    offlineIntentExecute,
    offlineIntentQueue,
    offlineIntentReconcile,
  } from './tau-api';
  import { cardBindingStore, refreshOfflineReconcile, systemsStore } from './systemStore';
  import type { CardBindingRecord, DeviceKind, LibrarySourceConfig, SyncPatchRecipe, VaultItemRecord } from './generated';
  import type { PlatformNode } from './types';

  export let groups: GameGroup[] = [];
  export let vaultByKey: Map<string, VaultItemRecord> = new Map();
  export let sources: LibrarySourceConfig[] = [];
  export let bindings: CardBindingRecord[] = [];
  export let syncRecipes: SyncPatchRecipe[] = [];
  export let initialRecipeIds: string[] = [];
  export let onClose: () => void = () => {};
  export let onSent: (summary: string) => void | Promise<void> = () => {};

  let selectedCardKey = '';
  let mountedCards: string[] = [];
  let coreNodes: PlatformNode[] = [];
  let selectedCoreId = '';
  let variantMode: 'primary' | 'all' = 'primary';
  let destFolderOverride = '';
  let selectedRecipeIds: string[] = [...initialRecipeIds];
  let skipBaseWhenRecipeSelected = initialRecipeIds.length > 0;
  let loading = true;
  let busy = false;
  let error = '';
  let lastCoresCard = '';

  const normPath = (p: string) => p.replace(/\/+$/, '');
  const fileNameOnly = (p: string) => p.split(/[/\\]/).filter(Boolean).pop() ?? p;

  function absPathFor(item: VaultItemRecord): string {
    const src = sources.find((s) => s.id === item.source_id);
    if (!src) return item.rel_path;
    return `${src.location.replace(/\/+$/, '')}/${item.rel_path.replace(/^\/+/, '')}`;
  }

  onMount(async () => {
    loading = true;
    try {
      mountedCards = (await listMountedCards().catch(() => [] as string[])).map(normPath);
      const activeKey = $cardBindingStore?.card_key;
      if (activeKey && bindings.some((b) => normPath(b.card_key) === normPath(activeKey))) {
        selectedCardKey = activeKey;
      } else if (bindings.length > 0) {
        selectedCardKey = bindings[0].card_key;
      }
    } finally {
      loading = false;
    }
  });

  $: targetBinding =
    bindings.find((b) => normPath(b.card_key) === normPath(selectedCardKey)) ?? bindings[0] ?? null;
  $: isConnected = !!targetBinding && mountedCards.includes(normPath(targetBinding.card_key));

  async function loadCoresForCard(cardKey: string, hwId: string) {
    lastCoresCard = cardKey;
    coreNodes = [];
    selectedCoreId = '';
    offeredFor = '';
    if (!cardKey || (hwId !== 'analogue_pocket' && hwId !== 'game_bub')) return;
    if (!mountedCards.includes(normPath(cardKey))) return;
    try {
      coreNodes = (await coresTree(cardKey)) ?? [];
    } catch {
      coreNodes = [];
    }
  }

  // Not before the list of connected cards is in: asking earlier found none and never asked again.
  $: if (!loading && targetBinding && targetBinding.card_key !== lastCoresCard) {
    void loadCoresForCard(targetBinding.card_key, targetBinding.hardware_id);
  }

  // A core that keeps its own game list takes games through that list: a file copied beside it never shows up.
  $: listCore = (() => {
    const plats = new Set(groups.map((g) => g.platformId.toLowerCase()));
    if (!targetBinding || plats.size !== 1) return null;
    for (const node of coreNodes) {
      for (const c of node.cores) {
        if (c.disabled) continue;
        const plugin = matchingPlugins({
          device: targetBinding.hardware_id as DeviceKind,
          coreId: c.id,
          platformIds: [c.platform, ...c.platforms],
        }).find((p) => p.library?.takes_library_sends && plats.has(p.library.platform) && activationOf(get(pluginSettings), p.id) !== 'off');
        if (plugin?.library) return { coreId: c.id, name: c.shortname || c.id, pluginId: plugin.id, title: plugin.library.title };
      }
    }
    return null;
  })();
  // Offered first when it is there; the user can still pick a folder or another core.
  let offeredFor = '';
  $: if (listCore && offeredFor !== lastCoresCard) {
    offeredFor = lastCoresCard;
    selectedCoreId = listCore.coreId;
  }
  $: throughList = !!listCore && selectedCoreId === listCore.coreId;
  let reviewing = false;

  async function listSent() {
    reviewing = false;
    await onSent(`${listCore?.name}'s games were sent to ${targetBinding?.card_label || 'the card'}.`);
    onClose();
  }

  $: compatibleCoreOptions = (() => {
    const groupPlats = new Set(groups.map((g) => g.platformId.toLowerCase()));
    const opts: { id: string; label: string; platformId: string; preferred: boolean }[] = [];
    for (const node of coreNodes) {
      const pid = node.platform.id.toLowerCase();
      for (const c of node.cores) {
        if (c.disabled) continue;
        opts.push({
          id: c.id,
          label: c.id === listCore?.coreId ? `${listCore.name} — its own game list` : `${node.platform.name} — ${c.shortname || c.id}`,
          platformId: pid,
          preferred: groupPlats.has(pid) || c.id === listCore?.coreId,
        });
      }
    }
    return opts.sort((a, b) => Number(b.preferred) - Number(a.preferred) || a.label.localeCompare(b.label));
  })();

  $: chosenCore = compatibleCoreOptions.find((c) => c.id === selectedCoreId) ?? null;

  $: selectedVariants = (() => {
    const out: { group: GameGroup; variant: GameVariantFile; item: VaultItemRecord }[] = [];
    for (const g of groups) {
      const list = variantMode === 'all' ? g.variants : primaryFiles(g);
      for (const v of list) {
        const item = vaultByKey.get(v.relPath);
        if (item) out.push({ group: g, variant: v, item });
      }
    }
    return out;
  })();

  $: severalDiscs = groups.some((g) => primaryFiles(g).length > 1);
  $: trackCount = skipBaseWhenRecipeSelected && chosenRecipes.length > 0
    ? 0
    : selectedVariants.reduce((n, x) => n + ($discIndex.tracksOf.get(`${x.item.source_id}:${x.item.rel_path}`)?.length ?? 0), 0);

  // What the chosen core says it loads, to warn before sending something it does not name (D-040).
  let loads: string[] = [];
  $: void readLoads(isConnected && !throughList ? targetBinding?.card_key : undefined, selectedCoreId);
  async function readLoads(card: string | undefined, coreId: string) {
    loads = [];
    if (!card || !coreId) return;
    const found = (await coreDetail(card, coreId).catch(() => null))?.loads ?? [];
    if (coreId === selectedCoreId) loads = found;
  }
  const extensionOf = (name: string) => (fileNameOnly(name).match(/\.([^.]+)$/)?.[1] ?? '').toLowerCase();
  $: unlisted = loads.length
    ? [
        ...new Set(
          [
            ...(skipBaseWhenRecipeSelected && chosenRecipes.length > 0 ? [] : selectedVariants.map((v) => v.item.rel_path)),
            ...chosenRecipes.map((r) => r.output_filename),
          ]
            .map(extensionOf)
            .filter((e) => e && !loads.includes(e)),
        ),
      ]
    : [];

  $: availableRecipes = (() => {
    const keys = new Set<string>();
    for (const g of groups) {
      for (const v of g.variants) {
        const it = vaultByKey.get(v.relPath);
        if (it) keys.add(`${it.source_id}:${it.rel_path}`);
      }
    }
    return syncRecipes.filter((r) => keys.has(`${r.source_id}:${r.base_rel_path}`));
  })();

  $: chosenRecipes = availableRecipes.filter((r) => selectedRecipeIds.includes(r.id));

  $: totalBytes =
    (skipBaseWhenRecipeSelected && chosenRecipes.length > 0
      ? 0
      : selectedVariants.reduce((sum, x) => sum + bytesWithTracks($discIndex, x.item), 0)) +
    chosenRecipes.reduce((sum, r) => sum + (r.expected_output_bytes ?? 0), 0);

  function toggleRecipe(id: string) {
    selectedRecipeIds = selectedRecipeIds.includes(id)
      ? selectedRecipeIds.filter((x) => x !== id)
      : [...selectedRecipeIds, id];
  }

  function defaultDestRel(binding: CardBindingRecord, item: VaultItemRecord, fileOverride?: string): string {
    return libraryDest({
      hardwareId: binding.hardware_id,
      corePlatform: chosenCore?.platformId,
      itemPlatform: item.platform_id,
      fileName: fileOverride || item.rel_path,
      folder: destFolderOverride,
    });
  }

  /** The card folders the chosen files would go to. */
  function destFoldersFor(binding: CardBindingRecord, variants = selectedVariants): string[] {
    const paths = variants.map((v) => defaultDestRel(binding, v.item));
    return [...new Set(paths.filter(Boolean).map((p) => p.replace(/\/[^/]+$/, '')))];
  }

  // Recomputed when the choices it depends on change.
  $: goingTo = foldersShown(targetBinding, selectedVariants, chosenCore?.platformId, destFolderOverride);
  function foldersShown(binding: CardBindingRecord | null, variants: typeof selectedVariants, ..._choices: unknown[]) {
    return binding ? destFoldersFor(binding, variants) : [];
  }

  async function queueAllForCard(executeImmediately: boolean) {
    if (!targetBinding || (selectedVariants.length === 0 && chosenRecipes.length === 0)) return;
    const unfiled = [...selectedVariants.map((v) => v.item), ...chosenRecipes.map((r) => vaultByKey.get(`${r.source_id}:${r.base_rel_path}`))]
      .some((item) => item && !defaultDestRel(targetBinding, item));
    if (unfiled) {
      error = 'Some files have no system yet. Choose a destination folder, or set their system in the Library.';
      return;
    }
    busy = true;
    error = '';
    try {
      const intentIds: string[] = [];
      const folders = destFoldersFor(targetBinding);
      const recipeBases = new Set(chosenRecipes.map((r) => `${r.source_id}:${r.base_rel_path}`));

      if (!skipBaseWhenRecipeSelected || chosenRecipes.length === 0) {
        for (const { group, variant, item } of selectedVariants) {
          if (skipBaseWhenRecipeSelected && recipeBases.has(`${item.source_id}:${item.rel_path}`)) {
            continue;
          }
          const rec = await offlineIntentQueue({
            cardKey: targetBinding.card_key,
            cardLabel: targetBinding.card_label || fileNameOnly(targetBinding.card_key),
            targetId: targetBinding.hardware_id,
            opKind: 'copy_to_card',
            title: `${group.title || fileNameOnly(item.rel_path)}${variant.disc ? ` (${variant.disc})` : ''}`,
            sourcePath: absPathFor(item),
            destRelPath: defaultDestRel(targetBinding, item),
          });
          intentIds.push(rec.id);
        }
      }

      for (const r of chosenRecipes) {
        const baseItem = vaultByKey.get(`${r.source_id}:${r.base_rel_path}`);
        if (!baseItem) continue;
        const rec = await offlineIntentQueue({
          cardKey: targetBinding.card_key,
          cardLabel: targetBinding.card_label || fileNameOnly(targetBinding.card_key),
          targetId: targetBinding.hardware_id,
          opKind: 'patch_and_copy_to_card',
          title: `${r.title} [Patch on sync]`,
          sourcePath: absPathFor(baseItem),
          destRelPath: defaultDestRel(targetBinding, baseItem, r.output_filename),
          patchSpec: {
            steps: r.steps,
            expected_output_crc32: r.expected_output_crc32,
            expected_output_sha256: r.expected_output_sha256,
            expected_output_bytes: r.expected_output_bytes,
            mod_label: r.mod_label,
            version: r.version,
            recipe_id: r.id,
          },
        });
        intentIds.push(rec.id);
      }

      if (executeImmediately) {
        const plan = await offlineIntentReconcile(targetBinding.card_key);
        const report = await offlineIntentExecute({
          card: targetBinding.card_key,
          confirmation: plan.plan_id,
          includeConflicts: false,
          intentIds,
        });
        if ($cardBindingStore && normPath($cardBindingStore.card_key) === normPath(targetBinding.card_key)) {
          await refreshOfflineReconcile(targetBinding.card_key);
        }
        const label = targetBinding.card_label || fileNameOnly(targetBinding.card_key);
        const msg = `Sent to ${label}, in ${folders.join(' and ')}: ${report.applied} written, ${report.already_satisfied} already there${report.skipped ? `, ${report.skipped} skipped (conflict)` : ''}.`;
        await onSent(msg);
      } else {
        if ($cardBindingStore && normPath($cardBindingStore.card_key) === normPath(targetBinding.card_key)) {
          await refreshOfflineReconcile(targetBinding.card_key);
        }
        const label = targetBinding.card_label || fileNameOnly(targetBinding.card_key);
        await onSent(`Queued ${intentIds.length} ${intentIds.length === 1 ? 'ROM' : 'ROMs'} for ${label}.`);
      }
      onClose();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if reviewing && targetBinding && listCore}
  <PluginSendModal pluginId={listCore.pluginId} card={targetBinding.card_key} onClose={() => (reviewing = false)} onSent={listSent} />
{:else}
<Modal
  eyebrow="LIBRARY TRANSFER"
  title={groups.length === 1 ? `Send "${groups[0].title}" to card or core` : `Send ${groups.length} selected titles`}
  size="md"
  {busy}
  closeLabel="Cancel"
  on:close={onClose}
>
  <div class="lsm" data-testid="library-send-modal">
    {#if bindings.length === 0}
      <p class="lsm-note">Open your card once on the <strong>Card</strong> page, so Tau Omega knows where to send these games.</p>
    {:else}
      <div class="lsm-field">
        <label for="lsm-card-select">Target card / system</label>
        <div class="lsm-card-row">
          <Select id="lsm-card-select" bind:value={selectedCardKey} ariaLabel="Target card or system">
            {#each bindings as b (b.card_key)}
              <option value={b.card_key}>
                {b.card_label || fileNameOnly(b.card_key)} ({$systemsStore.find((s) => s.id === b.hardware_id)?.name ?? b.hardware_id})
              </option>
            {/each}
          </Select>
          {#if targetBinding}
            <Badge tone={isConnected ? 'accent' : 'neutral'} size="sm">
              {isConnected ? 'Connected' : 'Offline'}
            </Badge>
          {/if}
        </div>
      </div>

      {#if compatibleCoreOptions.length > 0}
        <div class="lsm-field">
          <label for="lsm-core-select">Target core (optional)</label>
          <Select id="lsm-core-select" bind:value={selectedCoreId} ariaLabel="Target core">
            <option value="">Default platform folder</option>
            {#each compatibleCoreOptions as opt (opt.id)}
              <option value={opt.id}>
                {opt.label}{opt.preferred ? ' ★' : ''}
              </option>
            {/each}
          </Select>
        </div>
      {/if}

      {#if throughList}
        <p class="lsm-note" data-testid="lsm-through-list">
          {listCore?.name} shows only the games in its own list. The next step sends your whole {listCore?.title} library to that
          list, not only the titles picked here, and shows what changes before anything is written.
        </p>
      {:else}
      <fieldset class="lsm-mode">
        <legend>What to send</legend>
        <label>
          <input type="radio" name="lsm-vmode" value="primary" bind:group={variantMode} />
          <span>The best version of each game ({plural(groups.reduce((n, g) => n + primaryFiles(g).length, 0), 'file')}{severalDiscs ? ', every disc' : ''})</span>
        </label>
        <label>
          <input type="radio" name="lsm-vmode" value="all" bind:group={variantMode} />
          <span>Every version ({plural(groups.reduce((n, g) => n + g.variants.length, 0), 'file')})</span>
        </label>
      </fieldset>

      <div class="lsm-field">
        <label for="lsm-dest-folder">Destination folder override on card (optional)</label>
        <input
          id="lsm-dest-folder"
          type="text"
          bind:value={destFolderOverride}
          placeholder={(selectedVariants[0] && targetBinding && defaultDestRel(targetBinding, selectedVariants[0].item).replace(/\/[^/]+$/, '')) || 'Assets/gba/common'}
        />
      </div>

      {#if availableRecipes.length > 0}
        <fieldset class="lsm-mode">
          <legend>Virtual patch-on-sync mods ({availableRecipes.length})</legend>
          {#each availableRecipes as r (r.id)}
            <label>
              <input
                type="checkbox"
                checked={selectedRecipeIds.includes(r.id)}
                on:change={() => toggleRecipe(r.id)}
              />
              <span>
                <strong>{r.title}</strong>
                {#if r.version} · {r.version}{/if}
                ({r.steps.map((s) => s.patch_name).join(' -> ')})
              </span>
            </label>
          {/each}
          {#if chosenRecipes.length > 0}
            <label class="lsm-sub-check">
              <input type="checkbox" bind:checked={skipBaseWhenRecipeSelected} />
              <span>Send patched output only (skip unpatched base ROM)</span>
            </label>
          {/if}
        </fieldset>
      {/if}

      {#if unlisted.length}
        <p class="lsm-warn" data-testid="lsm-unlisted">
          {chosenCore?.label ?? 'This core'} does not list {unlisted.map((e) => `.${e}`).join(', ')} files (it lists
          {loads.map((e) => `.${e}`).join(', ')}). You can still send them, but the core may not open them.
        </p>
      {/if}

      {#if trackCount}
        <p class="lsm-note" data-testid="lsm-tracks">{trackCount === 1 ? '1 disc track goes' : `${trackCount} disc tracks go`} along with {selectedVariants.length === 1 ? 'it' : 'them'}, in the same folder.</p>
      {/if}

      <div class="lsm-summary">
        <strong>
          {plural((skipBaseWhenRecipeSelected && chosenRecipes.length > 0 ? 0 : selectedVariants.length) + chosenRecipes.length + trackCount, 'file')}
        </strong>
        <span>{size(totalBytes)} total{goingTo.length ? ` · to ${goingTo.join(' and ')}` : ''}</span>
      </div>
      {/if}
    {/if}

    {#if error}
      <p class="lsm-err" role="alert">{error}</p>
    {/if}
  </div>

  <svelte:fragment slot="footer">
    {#if throughList}
      <Button variant="primary" size="md" disabled={busy || loading || !isConnected} on:click={() => (reviewing = true)}>
        Review send to {listCore?.name}…
      </Button>
    {:else if bindings.length > 0}
      <Button
        variant="secondary"
        size="md"
        disabled={busy || loading || (selectedVariants.length === 0 && chosenRecipes.length === 0)}
        on:click={() => queueAllForCard(false)}
      >
        Queue for reconnect
      </Button>
      <Button
        variant="primary"
        size="md"
        disabled={busy || loading || !isConnected || (selectedVariants.length === 0 && chosenRecipes.length === 0)}
        on:click={() => queueAllForCard(true)}
      >
        {busy ? 'Sending…' : 'Send to card now'}
      </Button>
    {/if}
  </svelte:fragment>
</Modal>
{/if}

<style>
  .lsm { display: grid; gap: 14px; }
  .lsm-note { margin: 0; font-size: 13px; color: var(--text-secondary); line-height: 1.5; }
  .lsm-field { display: grid; gap: 5px; }
  .lsm-field label { font-size: 12px; font-weight: 600; color: var(--text-secondary); }
  .lsm-field input {
    width: 100%; padding: 8px 10px; border-radius: 8px; border: 1px solid var(--border);
    background: var(--bg-input); color: var(--text); font-size: 13px;
  }
  .lsm-card-row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .lsm-mode {
    border: 1px solid var(--border); border-radius: 10px; padding: 10px 12px; margin: 0;
    display: grid; gap: 6px;
  }
  .lsm-mode legend { font-size: 12px; font-weight: 600; color: var(--text-secondary); padding: 0 4px; }
  .lsm-mode label { display: flex; align-items: center; gap: 8px; font-size: 13px; color: var(--text); cursor: pointer; }
  .lsm-sub-check { padding-top: 4px; border-top: 1px solid var(--border); font-size: 12px !important; color: var(--text-secondary) !important; }
  .lsm-summary {
    display: flex; justify-content: space-between; align-items: center; gap: 10px; flex-wrap: wrap;
    padding: 9px 12px; border-radius: 9px; background: var(--bg-elevated); border: 1px solid var(--border); font-size: 12.5px;
  }
  .lsm-summary span { color: var(--text-muted); }
  .lsm-warn {
    margin: 0; padding: 9px 12px; border-radius: 9px; border: 1px solid var(--warn-border);
    background: var(--warn-bg); font-size: 12.5px; line-height: 1.5; color: var(--warn-text);
  }
  .lsm-err { margin: 0; font-size: 12.5px; color: var(--danger-text); }
</style>
