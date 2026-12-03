<script lang="ts">
  import { Badge, Button, EmptyState, Icon, Modal } from '@ui';
  import {
    vaultApplyDetectedMods,
    vaultDetectMods,
    type DetectedModMatch,
    type ModCategory,
    type ModDetectSummary,
  } from './tau-api';
  import { resolvePlatformMeta } from './platformCatalog';
  import { errorMessage } from './backend';

  export let open = false;
  export let sourceId = '';
  export let platformId: string | null = null;
  export let platformName: string | null = null;
  export let onClose: () => void = () => {};
  export let onApplied: (count: number) => Promise<void> | void = async () => {};

  const CATEGORY_META: { id: ModCategory; label: string }[] = [
    { id: 'hack', label: 'Hack' },
    { id: 'translation', label: 'Translation' },
    { id: 'undub', label: 'Undub' },
    { id: 'trainer', label: 'Trainer' },
    { id: 'patch', label: 'Patch' },
    { id: 'scene_fix', label: 'Fix' },
  ];

  let loading = false;
  let applying = false;
  let error = '';
  let includeSceneFixes = false;
  let highOnly = false;
  let activeCategories = new Set<ModCategory>(['hack', 'translation', 'undub', 'trainer', 'patch']);
  let summary: ModDetectSummary | null = null;
  let selectedPaths = new Set<string>();
  let lastRunKey = '';

  function fileNameOnly(p: string): string {
    return p.split(/[/\\]/).filter(Boolean).pop() ?? p;
  }

  async function runDetection() {
    if (!sourceId) return;
    loading = true;
    error = '';
    try {
      const res = await vaultDetectMods(sourceId, platformId, includeSceneFixes);
      summary = res.summary;
      const nextCats = new Set<ModCategory>(['hack', 'translation', 'undub', 'trainer', 'patch']);
      if (includeSceneFixes) nextCats.add('scene_fix');
      activeCategories = nextCats;

      // Default select all high-confidence matches; keep medium available for review.
      const nextSel = new Set<string>();
      for (const m of res.summary.matches) {
        if (m.confidence === 'high') {
          nextSel.add(m.mod_rel_path);
        }
      }
      selectedPaths = nextSel;
    } catch (err) {
      error = errorMessage(err);
      summary = null;
    } finally {
      loading = false;
    }
  }

  $: if (open && sourceId) {
    const key = `${sourceId}|${platformId ?? ''}|${includeSceneFixes ? 1 : 0}`;
    if (key !== lastRunKey) {
      lastRunKey = key;
      void runDetection();
    }
  } else if (!open) {
    lastRunKey = '';
  }

  $: categoryCounts = (() => {
    const counts = new Map<ModCategory, number>();
    for (const m of summary?.matches ?? []) {
      counts.set(m.category, (counts.get(m.category) ?? 0) + 1);
    }
    return counts;
  })();

  $: filteredMatches = (summary?.matches ?? []).filter((m) => {
    if (!activeCategories.has(m.category)) return false;
    if (highOnly && m.confidence !== 'high') return false;
    return true;
  });

  interface ParentGroup {
    parentRel: string;
    parentTitle: string;
    platformId: string;
    mods: DetectedModMatch[];
  }

  $: groupedMatches = (() => {
    const map = new Map<string, ParentGroup>();
    for (const m of filteredMatches) {
      const existing = map.get(m.parent_rel_path);
      if (existing) {
        existing.mods.push(m);
      } else {
        map.set(m.parent_rel_path, {
          parentRel: m.parent_rel_path,
          parentTitle: m.parent_title,
          platformId: m.platform_id,
          mods: [m],
        });
      }
    }
    return [...map.values()];
  })();

  $: selectedFilteredCount = filteredMatches.filter((m) => selectedPaths.has(m.mod_rel_path)).length;

  function toggleCategory(cat: ModCategory) {
    const next = new Set(activeCategories);
    if (next.has(cat)) next.delete(cat);
    else next.add(cat);
    activeCategories = next;
  }

  function toggleOne(relPath: string) {
    const next = new Set(selectedPaths);
    if (next.has(relPath)) next.delete(relPath);
    else next.add(relPath);
    selectedPaths = next;
  }

  function selectAllVisible() {
    const next = new Set(selectedPaths);
    for (const m of filteredMatches) next.add(m.mod_rel_path);
    selectedPaths = next;
  }

  function clearAllVisible() {
    const next = new Set(selectedPaths);
    for (const m of filteredMatches) next.delete(m.mod_rel_path);
    selectedPaths = next;
  }

  async function applySelected() {
    if (!sourceId || !summary) return;
    const toApply = filteredMatches.filter((m) => selectedPaths.has(m.mod_rel_path));
    if (!toApply.length) return;
    applying = true;
    error = '';
    try {
      const count = await vaultApplyDetectedMods(
        sourceId,
        toApply.map((m) => ({
          mod_rel_path: m.mod_rel_path,
          parent_rel_path: m.parent_rel_path,
          mod_label: m.mod_label,
        })),
      );
      await onApplied(count);
      onClose();
    } catch (err) {
      error = errorMessage(err);
    } finally {
      applying = false;
    }
  }
</script>

{#if open}
  <Modal
    eyebrow="BINARY HEADER & TAG DETECTION"
    title={platformName ? `Detect mods in ${platformName}` : 'Detect & stack ROM mods'}
    ariaLabel="Detect and stack ROM mods"
    size="lg"
    on:close={onClose}
  >
    <div class="mdm-root">
      <div class="mdm-controls">
        <div class="mdm-chips" role="group" aria-label="Filter by mod category">
          {#each CATEGORY_META as cm (cm.id)}
            {@const count = categoryCounts.get(cm.id) ?? 0}
            {#if count > 0 || (cm.id === 'scene_fix' && includeSceneFixes)}
              <button
                type="button"
                class="mdm-chip"
                class:active={activeCategories.has(cm.id)}
                aria-pressed={activeCategories.has(cm.id)}
                on:click={() => toggleCategory(cm.id)}
              >
                <span>{cm.label}</span>
                <small>{count}</small>
              </button>
            {/if}
          {/each}
        </div>

        <div class="mdm-toggles">
          <label class="mdm-chk">
            <input type="checkbox" bind:checked={includeSceneFixes} />
            <span>Include scene fixes (<code>[f#]</code> / <code>[h#]</code>)</span>
          </label>
          <label class="mdm-chk">
            <input type="checkbox" bind:checked={highOnly} />
            <span>High confidence only</span>
          </label>
        </div>
      </div>

      {#if error}
        <div class="mdm-error" role="alert">
          <Icon name="warning" size={15} />
          <span>{error}</span>
        </div>
      {/if}

      {#if loading}
        <div class="mdm-loading">
          <Icon name="sparkle" size={18} />
          <span>Inspecting binary ROM headers, checksums, and tags…</span>
        </div>
      {:else if !summary || filteredMatches.length === 0}
        <EmptyState
          icon="stack"
          title="No unlinked mods detected"
          description={summary?.scanned_items
            ? `Scanned ${summary.scanned_items} items. Already-stacked mods are preserved automatically.`
            : 'Scan a local vault first or broaden the filters above.'}
        />
      {:else}
        <div class="mdm-bar">
          <div class="mdm-stats">
            <Badge tone="accent">{selectedFilteredCount} selected</Badge>
            <Badge tone="neutral">{filteredMatches.length} detected across {groupedMatches.length} games</Badge>
          </div>
          <div class="mdm-sel-btns">
            <Button variant="ghost" size="xs" on:click={selectAllVisible}>Select visible</Button>
            <Button variant="ghost" size="xs" on:click={clearAllVisible}>Clear</Button>
          </div>
        </div>

        <div class="mdm-groups" role="list" aria-label="Detected mod groups">
          {#each groupedMatches as group (group.parentRel)}
            <section class="mdm-group" role="listitem">
              <header class="mdm-group-head">
                <div class="mdm-parent-meta">
                  <Badge tone="info" size="sm">{resolvePlatformMeta(group.platformId).shortName}</Badge>
                  <strong>{group.parentTitle}</strong>
                </div>
                <Badge tone="neutral" size="sm">
                  {group.mods.length} {group.mods.length === 1 ? 'mod' : 'mods'}
                </Badge>
              </header>
              <ul class="mdm-list">
                {#each group.mods as m (m.mod_rel_path)}
                  {@const checked = selectedPaths.has(m.mod_rel_path)}
                  <li class="mdm-row" class:checked>
                    <label class="mdm-row-label">
                      <input
                        type="checkbox"
                        checked={checked}
                        on:change={() => toggleOne(m.mod_rel_path)}
                      />
                      <div class="mdm-row-body">
                        <div class="mdm-row-top">
                          <strong>{fileNameOnly(m.mod_rel_path)}</strong>
                          <Badge tone="accent" size="sm">{m.mod_label}</Badge>
                          <Badge tone={m.confidence === 'high' ? 'info' : 'neutral'} size="sm">
                            {m.confidence === 'high' ? 'High' : 'Medium'}
                          </Badge>
                        </div>
                        <small class="mono mdm-reason">{m.reason}</small>
                      </div>
                    </label>
                  </li>
                {/each}
              </ul>
            </section>
          {/each}
        </div>
      {/if}

      <div class="mdm-foot">
        <Button variant="ghost" size="sm" on:click={onClose}>Cancel</Button>
        <Button
          variant="primary"
          size="sm"
          disabled={loading || applying || selectedFilteredCount === 0}
          on:click={applySelected}
        >
          <Icon name="stack" size={14} />
          {applying ? 'Stacking…' : `Stack ${selectedFilteredCount} mod${selectedFilteredCount === 1 ? '' : 's'}`}
        </Button>
      </div>
    </div>
  </Modal>
{/if}

<style>
  .mdm-root { display: flex; flex-direction: column; gap: 12px; }
  .mdm-controls { display: flex; flex-direction: column; gap: 10px; }
  .mdm-chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .mdm-chip {
    display: inline-flex; align-items: center; gap: 6px;
    padding: 4px 10px; border-radius: 999px; border: 1px solid var(--border-strong);
    background: var(--bg-elevated); color: var(--text-secondary); font: inherit; font-size: 12px; cursor: pointer;
  }
  .mdm-chip.active {
    border-color: var(--accent-soft-border); background: var(--accent-soft-bg); color: var(--accent); font-weight: 600;
  }
  .mdm-chip small { opacity: 0.8; font-size: 11px; }
  .mdm-toggles { display: flex; flex-wrap: wrap; gap: 14px; }
  .mdm-chk { display: inline-flex; align-items: center; gap: 6px; font-size: 12.5px; color: var(--text-secondary); cursor: pointer; }
  .mdm-error {
    display: flex; align-items: center; gap: 8px; padding: 9px 12px; border-radius: 8px;
    background: var(--bg-elevated); border: 1px solid var(--border-strong); color: var(--text); font-size: 13px;
  }
  .mdm-loading {
    display: flex; align-items: center; justify-content: center; gap: 10px; padding: 28px 14px;
    color: var(--text-secondary); font-size: 13px;
  }
  .mdm-bar { display: flex; justify-content: space-between; align-items: center; gap: 8px; flex-wrap: wrap; }
  .mdm-stats, .mdm-sel-btns { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .mdm-groups { display: flex; flex-direction: column; gap: 10px; max-height: 360px; overflow: auto; }
  .mdm-group { border: 1px solid var(--border); border-radius: 10px; background: var(--bg-elevated); overflow: hidden; }
  .mdm-group-head {
    display: flex; justify-content: space-between; align-items: center; gap: 8px;
    padding: 8px 12px; border-bottom: 1px solid var(--border); background: var(--bg-card);
  }
  .mdm-parent-meta { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .mdm-parent-meta strong { font-size: 13px; color: var(--text); overflow-wrap: anywhere; }
  .mdm-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; }
  .mdm-row { border-bottom: 1px solid var(--border); }
  .mdm-row:last-child { border-bottom: 0; }
  .mdm-row.checked { background: var(--accent-soft-bg); }
  .mdm-row-label { display: flex; align-items: flex-start; gap: 10px; padding: 8px 12px; cursor: pointer; }
  .mdm-row-body { display: flex; flex-direction: column; gap: 3px; min-width: 0; flex: 1; }
  .mdm-row-top { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .mdm-row-top strong { font-size: 12.5px; color: var(--text); overflow-wrap: anywhere; }
  .mdm-reason { font-size: 11.5px; color: var(--text-muted); }
  .mdm-foot { display: flex; justify-content: flex-end; gap: 8px; padding-top: 6px; }
  .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }
</style>
