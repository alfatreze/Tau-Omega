<script lang="ts">
  // Detailed review and selection modal for copying ROMs / games present on an open card into a local Library folder.
  import { onMount } from 'svelte';
  import { Badge, Button, EmptyState, Icon, Input, Modal, Select } from '@ui';
  import { errorMessage } from './backend';
  import { plural, size } from './format';
  import type {
    CardMissingRom,
    CardOnlyGame,
    CardOnlyRelease,
    LibrarySourceConfig,
    PullFromCardFile,
    PullFromCardPlan,
  } from './generated';
  import { parseControls, schemeBadge } from './spectrumControls';
  import {
    librarySourcesList,
    pluginCardOnlyGames,
    pluginPullFromCardExecute,
    pluginPullFromCardPlan,
    vaultPullFromCardExecute,
    vaultPullFromCardPlan,
  } from './tau-api';
  import { showToast } from './toastStore';

  export let mode: 'plugin' | 'core' = 'plugin';
  export let card = '';
  export let pluginId = '';
  export let pluginName = '';
  export let platformId = '';
  export let platformName = '';
  export let missingRoms: CardMissingRom[] = [];
  export let onClose: () => void = () => {};
  export let onSynced: (summary: string) => void | Promise<void> = () => {};

  let loading = true;
  let planning = false;
  let busy = false;
  let error = '';
  let query = '';

  let sources: LibrarySourceConfig[] = [];
  let sourceId = '';

  let pluginGames: CardOnlyGame[] = [];
  let selectedShas = new Set<string>();
  let selectedRels = new Set<string>();

  let plan: PullFromCardPlan | null = null;
  let planRequest = 0;

  const isDiagTitle = (title: string) => /^diag\b/i.test(title.trim());
  const modelName = (model: string) =>
    /^\d+k$/.test(model) ? model.toUpperCase() : model.charAt(0).toUpperCase() + model.slice(1);

  const statusTone = (status: string): 'accent' | 'info' | 'neutral' | 'warn' | 'danger' => {
    switch (status) {
      case 'copy':
        return 'accent';
      case 'rename_copy':
        return 'info';
      case 'already_in_library':
        return 'neutral';
      case 'missing_on_card':
        return 'danger';
      default:
        return 'neutral';
    }
  };

  const statusLabel = (status: string): string => {
    switch (status) {
      case 'copy':
        return 'Copy to library';
      case 'rename_copy':
        return 'Rename & copy';
      case 'already_in_library':
        return 'Already in library';
      case 'missing_on_card':
        return 'Missing on card';
      default:
        return status;
    }
  };

  onMount(async () => {
    loading = true;
    error = '';
    try {
      const [allSources, cardGames] = await Promise.all([
        librarySourcesList(),
        mode === 'plugin' ? pluginCardOnlyGames(pluginId, card) : Promise.resolve([]),
      ]);
      sources = allSources.filter((s) => s.kind === 'local_vault' && s.enabled);
      sourceId = sources[0]?.id ?? '';
      if (mode === 'plugin') {
        pluginGames = cardGames;
        const initShas = new Set<string>();
        for (const g of cardGames) {
          if (isDiagTitle(g.title)) continue;
          for (const r of g.releases) {
            if (r.present_on_card) initShas.add(r.sha256);
          }
        }
        // If every card-only entry was diagnostic, pre-select available releases.
        if (initShas.size === 0) {
          for (const g of cardGames) {
            for (const r of g.releases) {
              if (r.present_on_card) initShas.add(r.sha256);
            }
          }
        }
        selectedShas = initShas;
      } else {
        selectedRels = new Set(missingRoms.map((r) => r.card_rel_path));
      }
    } catch (e) {
      error = errorMessage(e);
    } finally {
      loading = false;
    }
  });

  function gameAllSelected(game: CardOnlyGame, chosen: Set<string>): boolean {
    const present = game.releases.filter((r) => r.present_on_card);
    return present.length > 0 && present.every((r) => chosen.has(r.sha256));
  }

  function gameSomeSelected(game: CardOnlyGame, chosen: Set<string>): boolean {
    const present = game.releases.filter((r) => r.present_on_card);
    const hits = present.filter((r) => chosen.has(r.sha256)).length;
    return hits > 0 && hits < present.length;
  }

  function toggleGame(game: CardOnlyGame) {
    const next = new Set(selectedShas);
    const present = game.releases.filter((r) => r.present_on_card);
    const shouldCheck = !gameAllSelected(game, next);
    for (const r of present) {
      if (shouldCheck) next.add(r.sha256);
      else next.delete(r.sha256);
    }
    selectedShas = next;
  }

  function toggleRelease(rel: CardOnlyRelease) {
    if (!rel.present_on_card) return;
    const next = new Set(selectedShas);
    if (next.has(rel.sha256)) next.delete(rel.sha256);
    else next.add(rel.sha256);
    selectedShas = next;
  }

  function toggleCoreRom(cardRelPath: string) {
    const next = new Set(selectedRels);
    if (next.has(cardRelPath)) next.delete(cardRelPath);
    else next.add(cardRelPath);
    selectedRels = next;
  }

  function selectAll() {
    if (mode === 'plugin') {
      const next = new Set<string>();
      for (const g of filteredPluginGames) {
        for (const r of g.releases) {
          if (r.present_on_card) next.add(r.sha256);
        }
      }
      selectedShas = new Set([...selectedShas, ...next]);
    } else {
      selectedRels = new Set([...selectedRels, ...filteredCoreRoms.map((r) => r.card_rel_path)]);
    }
  }

  function selectGamesOnly() {
    const next = new Set<string>();
    for (const g of pluginGames) {
      if (isDiagTitle(g.title)) continue;
      for (const r of g.releases) {
        if (r.present_on_card) next.add(r.sha256);
      }
    }
    selectedShas = next;
  }

  function selectNone() {
    if (mode === 'plugin') selectedShas = new Set();
    else selectedRels = new Set();
  }

  async function refreshPlan(
    src: string,
    shas: Set<string>,
    rels: Set<string>,
    ready: boolean,
  ) {
    if (!ready || !card || !src) {
      plan = null;
      return;
    }
    const items = mode === 'plugin' ? [...shas] : [...rels];
    if (items.length === 0) {
      plan = null;
      return;
    }
    const mine = ++planRequest;
    planning = true;
    error = '';
    try {
      const next =
        mode === 'plugin'
          ? await pluginPullFromCardPlan(pluginId, card, src, items)
          : await vaultPullFromCardPlan(card, platformId, src, items);
      if (mine === planRequest) plan = next;
    } catch (e) {
      if (mine === planRequest) {
        plan = null;
        error = errorMessage(e);
      }
    } finally {
      if (mine === planRequest) planning = false;
    }
  }

  $: void refreshPlan(sourceId, selectedShas, selectedRels, !loading);

  $: needle = query.trim().toLowerCase();
  $: filteredPluginGames = pluginGames.filter(
    (g) =>
      !needle ||
      g.title.toLowerCase().includes(needle) ||
      g.details.toLowerCase().includes(needle) ||
      g.releases.some((r) => r.file_name.toLowerCase().includes(needle)),
  );
  $: filteredCoreRoms = missingRoms.filter(
    (r) =>
      !needle ||
      r.name.toLowerCase().includes(needle) ||
      r.card_rel_path.toLowerCase().includes(needle),
  );
  $: hasDiagnostics = mode === 'plugin' && pluginGames.some((g) => isDiagTitle(g.title));
  $: planByKey = new Map<string, PullFromCardFile>(
    (plan?.files ?? []).map((f) => [mode === 'plugin' ? f.sha256 : f.card_rel_path, f]),
  );
  $: totalSelected = mode === 'plugin' ? selectedShas.size : selectedRels.size;
  $: canSync =
    !loading &&
    !planning &&
    !busy &&
    !!sourceId &&
    !!plan &&
    plan.blockers.length === 0 &&
    plan.files_to_copy > 0;

  async function executeSync() {
    if (!plan || !sourceId || !canSync) return;
    busy = true;
    error = '';
    try {
      const items = mode === 'plugin' ? [...selectedShas] : [...selectedRels];
      const report =
        mode === 'plugin'
          ? await pluginPullFromCardExecute(pluginId, card, sourceId, items, plan.plan_id)
          : await vaultPullFromCardExecute(card, platformId, sourceId, items, plan.plan_id);
      const ctlNote = report.controls_imported
        ? `, ${plural(report.controls_imported, 'control profile')} imported`
        : '';
      const summary = `Synced to Library: ${plural(report.files_copied, 'file')} copied${ctlNote}.`;
      showToast(summary, 'success');
      await onSynced(summary);
      onClose();
    } catch (e) {
      error = errorMessage(e);
      await refreshPlan(sourceId, selectedShas, selectedRels, true);
    } finally {
      busy = false;
    }
  }
</script>

<Modal
  eyebrow="CARD → LIBRARY SYNC"
  title={mode === 'plugin'
    ? `Sync ${pluginName || 'card'} games to your Library`
    : `Sync ${platformName || platformId.toUpperCase()} ROMs from card`}
  size="xl"
  {busy}
  closeLabel="Cancel"
  on:close={onClose}
>
  <div class="ctl-pull" data-testid="card-to-library-modal">
    {#if loading}
      <p class="cp-note" role="status">Inspecting games on card and checking your Library…</p>
    {:else if sources.length === 0}
      <EmptyState
        icon="folder"
        title="No local Library folder configured"
        description="Add a local ROMs folder in Library or Settings → Library before syncing games from a card."
      />
    {:else if (mode === 'plugin' && pluginGames.length === 0) || (mode === 'core' && missingRoms.length === 0)}
      <EmptyState
        icon="check"
        title="Everything on this card is already in your Library"
        description="No missing games or ROMs remain on this card."
      />
    {:else}
      <div class="cp-dest">
        <div class="cp-dest-field">
          <label for="cp-source-select">Destination Library folder</label>
          <Select id="cp-source-select" ariaLabel="Destination Library folder" bind:value={sourceId} disabled={busy}>
            {#each sources as s (s.id)}
              <option value={s.id}>{s.name} ({s.location})</option>
            {/each}
          </Select>
        </div>
        {#if plan}
          <div class="cp-dest-sub">
            <span class="cp-dest-label">Subfolder</span>
            <code>{plan.dest_folder}/</code>
          </div>
        {/if}
      </div>

      <div class="cp-toolbar">
        <div class="cp-search">
          <Input
            type="search"
            size="sm"
            ariaLabel="Search card games"
            placeholder="Filter by title or filename…"
            bind:value={query}
          />
        </div>
        <div class="cp-pick-btns">
          <Button variant="secondary" size="xs" disabled={busy} on:click={selectAll}>Select all</Button>
          {#if hasDiagnostics}
            <Button variant="secondary" size="xs" disabled={busy} on:click={selectGamesOnly}>Games only</Button>
          {/if}
          <Button variant="ghost" size="xs" disabled={busy || totalSelected === 0} on:click={selectNone}>
            Select none
          </Button>
        </div>
      </div>

      <ul class="cp-list" data-testid="card-to-library-list" aria-label="Games on card missing from Library">
        {#if mode === 'plugin'}
          {#each filteredPluginGames as game (game.game_id)}
            {@const ctl = parseControls(game.controls_json)}
            <li class="cp-game" data-testid="card-to-library-row">
              <div class="cp-game-head">
                <label class="cp-check-wrap">
                  <input
                    type="checkbox"
                    checked={gameAllSelected(game, selectedShas)}
                    indeterminate={gameSomeSelected(game, selectedShas)}
                    disabled={busy || !game.releases.some((r) => r.present_on_card)}
                    aria-label={`Select ${game.title}`}
                    on:change={() => toggleGame(game)}
                  />
                  <span class="cp-thumb" aria-hidden="true">
                    {#if game.cover_data_url}
                      <img src={game.cover_data_url} alt="" />
                    {:else}
                      <Icon name="game-controller" size={16} />
                    {/if}
                  </span>
                  <span class="cp-game-meta">
                    <strong>{game.title}</strong>
                    {#if game.details}<small>{game.details}</small>{/if}
                  </span>
                </label>
                <div class="cp-badges">
                  {#if game.model}<Badge>{modelName(game.model)}</Badge>{/if}
                  {#if ctl}<Badge tone="info">{schemeBadge(ctl)}</Badge>{/if}
                  <Badge>{plural(game.releases.length, 'file')}</Badge>
                  <Badge tone="neutral">{size(game.total_bytes)}</Badge>
                </div>
              </div>

              <ul class="cp-releases" aria-label={`Files of ${game.title}`}>
                {#each game.releases as rel (rel.sha256)}
                  {@const plannedFile = planByKey.get(rel.sha256)}
                  <li>
                    <label class="cp-rel-row">
                      <input
                        type="checkbox"
                        checked={selectedShas.has(rel.sha256)}
                        disabled={busy || !rel.present_on_card}
                        aria-label={`Select ${rel.label} of ${game.title}`}
                        on:change={() => toggleRelease(rel)}
                      />
                      <span class="cp-rel-info">
                        <span>
                          <strong>{rel.label || rel.file_name}</strong>
                          <span class="cp-rel-file">{rel.file_name}</span>
                        </span>
                        <small>
                          <code>{rel.card_rel_path}</code>
                          {#if plannedFile && (plannedFile.status === 'copy' || plannedFile.status === 'rename_copy')}
                            → <code>{plannedFile.dest_rel_path}</code>
                          {/if}
                        </small>
                      </span>
                      <span class="cp-badges">
                        <Badge>{rel.format.toUpperCase()}</Badge>
                        {#if rel.is_default}<Badge tone="neutral">Default</Badge>{/if}
                        <Badge tone="neutral">{size(rel.bytes)}</Badge>
                        {#if !rel.present_on_card}
                          <Badge tone="danger">Missing on card</Badge>
                        {:else if plannedFile}
                          <Badge tone={statusTone(plannedFile.status)}>{statusLabel(plannedFile.status)}</Badge>
                        {/if}
                      </span>
                    </label>
                  </li>
                {/each}
              </ul>
            </li>
          {/each}
        {:else}
          {#each filteredCoreRoms as rom (rom.card_rel_path)}
            {@const plannedFile = planByKey.get(rom.card_rel_path)}
            <li class="cp-core-item" data-testid="card-to-library-row">
              <label class="cp-rel-row">
                <input
                  type="checkbox"
                  checked={selectedRels.has(rom.card_rel_path)}
                  disabled={busy}
                  aria-label={`Select ${rom.name}`}
                  on:change={() => toggleCoreRom(rom.card_rel_path)}
                />
                <span class="cp-rel-info">
                  <strong>{rom.name}</strong>
                  <small>
                    <code>{rom.card_rel_path}</code>
                    {#if plannedFile && (plannedFile.status === 'copy' || plannedFile.status === 'rename_copy')}
                      → <code>{plannedFile.dest_rel_path}</code>
                    {/if}
                  </small>
                </span>
                <span class="cp-badges">
                  <Badge>{rom.kind}</Badge>
                  <Badge tone="neutral">{size(rom.bytes)}</Badge>
                  {#if plannedFile}
                    <Badge tone={statusTone(plannedFile.status)}>{statusLabel(plannedFile.status)}</Badge>
                  {/if}
                </span>
              </label>
            </li>
          {/each}
        {/if}
      </ul>

      <div class="cp-summary" role="region" aria-label="Sync review summary">
        {#if planning}
          <p class="cp-note" role="status">Reviewing destination paths and checksums…</p>
        {:else if totalSelected === 0}
          <p class="cp-note">Select one or more games or files above to copy into your Library.</p>
        {:else if plan}
          {#each plan.blockers as blocker}
            <p class="cp-err" role="alert">{blocker}</p>
          {/each}
          <div class="cp-summary-grid">
            <span>
              <strong>{plural(plan.games_count, 'game')}</strong> · <strong>{plural(plan.files_to_copy, 'file')}</strong> to copy ({size(plan.bytes_to_copy)})
            </span>
            {#if plan.already_in_library > 0}
              <span class="cp-note">{plural(plan.already_in_library, 'file')} already matched by checksum in your Library</span>
            {/if}
          </div>
          {#each plan.notes as note}
            <p class="cp-note">{note}</p>
          {/each}
        {/if}
        <p class="cp-safe">
          <Icon name="info" size={14} /> Copies selected files into your local Library and verifies SHA-256. Nothing on your card is altered or removed.
        </p>
      </div>
    {/if}

    {#if error}
      <p class="cp-err" role="alert">{error}</p>
    {/if}
  </div>

  <svelte:fragment slot="footer">
    {#if sources.length > 0 && ((mode === 'plugin' && pluginGames.length > 0) || (mode === 'core' && missingRoms.length > 0))}
      <Button variant="primary" size="md" disabled={!canSync} on:click={executeSync}>
        {busy
          ? 'Copying to Library…'
          : plan && plan.files_to_copy > 0
            ? `Sync ${plural(plan.files_to_copy, 'file')} to Library`
            : 'Sync to Library'}
      </Button>
    {/if}
  </svelte:fragment>
</Modal>

<style>
  .ctl-pull {
    display: flex;
    flex-direction: column;
    gap: 12px;
    font-size: 13px;
  }
  .cp-dest {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--bg-elevated);
  }
  .cp-dest-field {
    display: grid;
    gap: 4px;
    flex: 1 1 260px;
  }
  .cp-dest-field label,
  .cp-dest-label {
    font-size: 11.5px;
    color: var(--text-muted);
  }
  .cp-dest-sub {
    display: grid;
    gap: 4px;
    text-align: right;
  }
  .cp-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .cp-search {
    flex: 1 1 240px;
  }
  .cp-pick-btns {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .cp-list {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 10px;
    max-height: 360px;
    overflow: auto;
  }
  .cp-game {
    border-bottom: 1px solid var(--border-strong);
    padding: 10px 12px;
    display: grid;
    gap: 8px;
  }
  .cp-game:last-child,
  .cp-core-item:last-child {
    border-bottom: 0;
  }
  .cp-core-item {
    border-bottom: 1px solid var(--border);
    padding: 6px 12px;
  }
  .cp-game-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .cp-check-wrap {
    display: flex;
    align-items: center;
    gap: 10px;
    flex: 1 1 260px;
    min-width: 0;
    cursor: pointer;
  }
  .cp-check-wrap input,
  .cp-rel-row input {
    accent-color: var(--accent);
    width: 15px;
    height: 15px;
    flex: none;
  }
  .cp-thumb {
    width: 34px;
    height: 44px;
    border-radius: 4px;
    background: var(--bg-input);
    border: 1px solid var(--border);
    display: grid;
    place-items: center;
    overflow: hidden;
    flex: none;
    color: var(--text-muted);
  }
  .cp-thumb img {
    max-width: 100%;
    max-height: 100%;
    image-rendering: pixelated;
  }
  .cp-game-meta {
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  .cp-game-meta strong {
    font-size: 13.5px;
    color: var(--text);
  }
  .cp-game-meta small {
    color: var(--text-secondary);
    font-size: 12px;
    line-height: 1.35;
  }
  .cp-releases {
    list-style: none;
    margin: 0;
    padding: 4px 0 0 26px;
    display: grid;
    gap: 6px;
  }
  .cp-rel-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 8px;
    border-radius: 7px;
    background: var(--bg-elevated);
    cursor: pointer;
  }
  .cp-rel-row:hover {
    background: var(--bg-hover);
  }
  .cp-rel-info {
    display: grid;
    gap: 2px;
    flex: 1 1 220px;
    min-width: 0;
  }
  .cp-rel-file {
    margin-left: 6px;
    color: var(--text-muted);
    font-size: 12px;
  }
  .cp-rel-info small {
    color: var(--text-muted);
    font-size: 11.5px;
    overflow-wrap: anywhere;
  }
  .cp-badges {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .cp-summary {
    display: grid;
    gap: 6px;
    padding: 10px 12px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background: var(--bg-elevated);
  }
  .cp-summary-grid {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 8px;
  }
  .cp-note,
  .cp-err,
  .cp-safe {
    margin: 0;
  }
  .cp-note {
    color: var(--text-secondary);
    font-size: 12.5px;
  }
  .cp-safe {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-muted);
    font-size: 12px;
  }
  .cp-err {
    background: var(--warn-bg);
    color: var(--warn-text);
    border-radius: 8px;
    padding: 8px 12px;
    font-size: 12.5px;
  }
</style>
