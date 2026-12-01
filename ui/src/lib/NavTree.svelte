<script lang="ts">
  // Favorites-only Cores navigation in the sidebar:
  // - Disabled ("off") cores are never shown in the sidebar.
  // - Shows only enabled favorites pinned via card star buttons or drag-and-drop onto this sidebar.
  import { Icon } from '@ui';
  import { categoryIcon } from './iconFor';
  import {
    coreDrag,
    coreFavorites,
    removeFavoriteCores,
  } from './coreFavoritesStore';
  import {
    coresAttention,
    coresError,
    coresLoading,
    coresSelection,
    coresTotal,
    coresTreeStore,
    refreshCores,
  } from './coresStore';

  /** Open card path (empty when none). */
  export let card = '';
  /** True while the Cores page is the one showing. */
  export let active = false;
  /** True when the left navigation is collapsed to an icon rail. */
  export let collapsed = false;
  /** Called after a selection so the app can switch to the Cores page. */
  export let show: () => void;

  let open = false;
  $: if ($coreDrag?.overDropZone && !open) open = true;

  let lastCard = '\0';
  $: if (card !== lastCard) { lastCard = card; void refreshCores(card); }
  $: nodes = $coresTreeStore;
  $: flatGameBub = nodes.length === 1 && nodes[0].platform.id === 'gamebub';

  interface FavoriteNavItem {
    platformId: string;
    category: string;
    coreId: string;
    label: string;
    missing: number;
  }

  $: favoriteItems = (() => {
    if (!nodes.length || !$coreFavorites.length) return [] as FavoriteNavItem[];
    const byCoreId = new Map<
      string,
      {
        platformId: string;
        platformName: string;
        category: string;
        coreId: string;
        shortname: string;
        missing: number;
        enabledInPlat: number;
      }
    >();
    for (const n of nodes) {
      const enabled = n.cores.filter((k) => !k.disabled);
      for (const k of enabled) {
        byCoreId.set(k.id.toLowerCase(), {
          platformId: n.platform.id,
          platformName: n.platform.name,
          category: n.platform.category || 'Other',
          coreId: k.id,
          shortname: k.shortname,
          missing: k.missing,
          enabledInPlat: enabled.length,
        });
      }
    }
    const items: FavoriteNavItem[] = [];
    for (const favId of $coreFavorites) {
      const hit = byCoreId.get(favId.toLowerCase());
      if (!hit) continue;
      const label =
        flatGameBub || hit.platformId === '_none'
          ? hit.shortname
          : hit.enabledInPlat === 1
            ? hit.platformName
            : `${hit.platformName} · ${hit.shortname}`;
      items.push({
        platformId: hit.platformId,
        category: hit.category,
        coreId: hit.coreId,
        label,
        missing: hit.missing,
      });
    }
    return items;
  })();

  function openOverview() {
    coresSelection.set({ platform: '', core: '' });
    show();
  }
  function toggleSection() { open = !open; }
  function pickCore(platform: string, core: string) {
    coresSelection.set({ platform, core });
    show();
  }

  function key(e: KeyboardEvent) {
    const items = [...(e.currentTarget as HTMLElement).querySelectorAll<HTMLElement>('.nt-item')];
    const at = items.indexOf(document.activeElement as HTMLElement);
    const cur = items[at];
    if (!cur) return;
    const go = (el?: HTMLElement) => {
      if (el) {
        e.preventDefault();
        el.focus();
      }
    };
    if (e.key === 'ArrowDown') go(items[at + 1]);
    else if (e.key === 'ArrowUp') go(items[at - 1]);
    else if (e.key === 'Home') go(items[0]);
    else if (e.key === 'End') go(items[items.length - 1]);
  }
</script>

<div class="nt" class:collapsed data-fav-drop="true">
  <div
    class="nt-head"
    class:drop-ready={!collapsed && !open && !!$coreDrag?.active}
    class:drop-hot={!collapsed && !open && !!$coreDrag?.overDropZone}
  >
    <button
      class="nav-group nt-head-btn"
      class:has-active={active}
      title={collapsed ? ($coresTotal ? `Cores (${$coresTotal})` : 'Cores') : undefined}
      aria-label="Cores"
      on:click={openOverview}
    >
      <Icon name="cpu" size={16} />
      <span class="nav-label">Cores{#if $coresTotal}<span class="nt-count" aria-label={`${$coresTotal} cores`}>{$coresTotal}</span>{/if}{#if $coresAttention}<span class="nt-dot" role="img" aria-label={`${$coresAttention} need attention`} title="Some cores need a file"></span>{/if}</span>
    </button>
    {#if !collapsed}
      <button class="nt-chev nt-head-chev" aria-expanded={open} aria-controls="cores-tree" aria-label={open ? 'Collapse cores' : 'Expand cores'} on:click={toggleSection}>
        <Icon name="caret-right" size={13} className={open ? 'open' : ''} />
      </button>
    {/if}
  </div>
  {#if open && !collapsed}
    <div
      class="nt-body"
      class:drop-ready={!!$coreDrag?.active}
      class:drop-hot={!!$coreDrag?.overDropZone}
      id="cores-tree"
    >
      {#if !card}
        <p class="nt-note">Open a card to see its cores.</p>
      {:else if $coresError}
        <p class="nt-note nt-err" role="alert">{$coresError}</p>
      {:else if $coresLoading && !nodes.length}
        <p class="nt-note" role="status">Reading the card…</p>
      {:else if !nodes.length}
        <p class="nt-note">No cores on this card.</p>
      {:else if !favoriteItems.length}
        <p class="nt-note" class:nt-drop-empty={!!$coreDrag?.active}>
          {#if $coreDrag?.active}
            Drop here to favorite
          {:else}
            No favorites yet. Star or drag a core card here.
          {/if}
        </p>
      {:else}
        <!-- svelte-ignore a11y-no-noninteractive-element-interactions -->
        <ul class="nt-tree" role="tree" aria-label="Favorite cores" on:keydown={key}>
          {#each favoriteItems as item (item.coreId)}
            <li role="treeitem" aria-level="1" aria-selected={active && $coresSelection.core === item.coreId}>
              <div class="nt-row">
                <button
                  class="nt-item nt-core"
                  class:sel={active && $coresSelection.core === item.coreId}
                  data-kind="core"
                  data-level="1"
                  data-id={item.coreId}
                  on:click={() => pickCore(item.platformId, item.coreId)}
                >
                  <Icon name={categoryIcon(item.category)} size={14} />
                  <span class="nt-name">{item.label}</span>
                  {#if item.missing}
                    <span class="nt-dot" role="img" aria-label="Needs a file" title="Needs a file"></span>
                  {/if}
                </button>
                <button
                  type="button"
                  class="nt-unfav"
                  tabindex="-1"
                  aria-label={`Remove ${item.label} from favorites`}
                  title="Remove from favorites"
                  on:click|stopPropagation={() => removeFavoriteCores([item.coreId])}
                >
                  <Icon name="star-fill" size={12} />
                </button>
              </div>
            </li>
          {/each}
        </ul>
        {#if $coreDrag?.active}
          <p class="nt-drop-pill">Drop to add to Favorites</p>
        {/if}
      {/if}
    </div>
  {/if}
</div>

{#if $coreDrag?.active}
  <div
    class="nt-drag-ghost"
    style={`left:${$coreDrag.x + 12}px;top:${$coreDrag.y + 12}px;`}
    aria-hidden="true"
  >
    <Icon name="star-fill" size={13} />
    <span>{$coreDrag.label}</span>
  </div>
{/if}

<style>
  .nt{display:block;min-width:0;max-width:100%}
  .nt-head{display:flex;align-items:center;gap:2px;border-radius:8px;transition:background .12s ease,box-shadow .12s ease}
  .nt-head.drop-ready{background:color-mix(in srgb,var(--accent-soft-bg) 55%,transparent);box-shadow:inset 0 0 0 1px dashed var(--accent-soft-border)}
  .nt-head.drop-hot{background:var(--accent-soft-bg);box-shadow:inset 0 0 0 1.5px var(--accent)}
  .nt-head-btn{flex:1;min-width:0;display:flex;align-items:center;gap:9px}
  .nt.collapsed .nt-head-btn{justify-content:center;padding:9px;margin-top:0}
  .nt-head-btn .nav-label{display:inline-flex;align-items:center;flex:1;min-width:0}
  .nt.collapsed .nt-head-btn .nav-label{display:none}
  .nt-head-chev{margin-top:6px}
  .nt-body{margin:2px 0 4px 6px;padding:2px 0 2px 6px;border-left:1px solid var(--border);border-radius:6px;min-width:0;transition:background .12s ease,box-shadow .12s ease}
  .nt-body.drop-ready{background:color-mix(in srgb,var(--accent-soft-bg) 55%,transparent);box-shadow:inset 0 0 0 1px dashed var(--accent-soft-border)}
  .nt-body.drop-hot{background:var(--accent-soft-bg);box-shadow:inset 0 0 0 1.5px var(--accent);border-left-color:var(--accent)}
  .nt-note{font-size:12px;color:var(--text-muted);margin:8px 4px;line-height:1.45}
  .nt-drop-empty{color:var(--accent);font-weight:600}
  .nt-drop-pill{margin:6px 4px 4px;padding:4px 8px;border-radius:7px;background:var(--accent-soft-bg);color:var(--accent);font-size:11.5px;font-weight:600;text-align:center}
  .nt-err{color:var(--danger-text)}
  .nt-tree{list-style:none;margin:0;padding:0 2px 0 0}
  .nt-row{display:flex;align-items:center;gap:2px}
  .nt-chev{flex:none;width:26px;height:28px;padding:0;display:grid;place-items:center;background:transparent;color:var(--text-muted);border:1px solid transparent;border-radius:7px}
  .nt-chev:hover{background:var(--bg-elevated);border-color:var(--border-strong);color:var(--accent)}.nt-chev:active{background:var(--bg-btn)}.nt-chev :global(svg){transition:transform .12s}.nt-chev :global(svg.open){transform:rotate(90deg)}
  .nt-item{flex:1;min-width:0;display:flex;align-items:center;justify-content:space-between;gap:6px;padding:6px 8px;font-size:13px;line-height:1.25;border-radius:7px;color:var(--text-secondary);background:transparent;text-align:left}
  .nt-item:hover{background:var(--accent-soft-bg);color:var(--accent);box-shadow:inset 3px 0 0 var(--text-faint)}
  .nt-item:focus-visible,.nt-chev:focus-visible,.nt-unfav:focus-visible{outline:2px solid var(--accent);outline-offset:-2px}
  .nt-item.sel{background:var(--accent-soft-bg);color:var(--accent);box-shadow:inset 3px 0 0 var(--accent-solid)}
  .nt-core{width:100%}
  .nt-item :global(.ico){flex:none;margin-right:2px;opacity:.85}.nt-item .nt-name{flex:1}
  .nt-name{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .nt-count{flex:none;font-size:11px;color:var(--text-muted);margin-left:4px}
  .nt-dot{flex:none;display:inline-block;width:7px;height:7px;border-radius:50%;background:var(--warn-text);margin-left:4px}
  .nt-unfav{flex:none;width:22px;height:26px;padding:0;display:grid;place-items:center;background:transparent;color:var(--accent);border-radius:6px;opacity:0;cursor:pointer;transition:opacity .12s ease,background .12s ease}
  .nt-row:hover .nt-unfav,.nt-unfav:focus-visible{opacity:1}
  .nt-unfav:hover{background:var(--bg-elevated)}
  .nt-drag-ghost{position:fixed;z-index:200;pointer-events:none;display:inline-flex;align-items:center;gap:6px;padding:5px 10px;border-radius:999px;background:var(--bg-card);border:1px solid var(--accent);color:var(--accent);font-size:12px;font-weight:600;box-shadow:0 8px 20px var(--shadow)}
</style>
