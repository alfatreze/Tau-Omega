<script context="module" lang="ts">
  import type { PlatformCategory } from './platformCatalog';

  export interface LibraryPlatformSummary {
    id: string;
    name: string;
    shortName: string;
    manufacturer: string;
    category: PlatformCategory;
    year?: number;
    aliases: string[];
    folders: string[];
    titleCount: number;
    romCount: number;
    totalBytes: number;
    cardReady: boolean;
    installedCoreCount: number;
    matchedCores: string[];
  }
</script>

<script lang="ts">
  import { Badge, Button, Icon, ViewToggle } from '@ui';
  import { categoryIcon } from './iconFor';
  import { platformHardwareIcon } from './platformCatalog';

  export let platforms: LibraryPlatformSummary[] = [];
  export let totalTitles = 0;
  export let totalRoms = 0;
  export let onSelectPlatform: (platformId: string) => void = () => {};

  const VIEW_MODE_KEY = 'tau.library.platformViewMode';
  const GROUP_BY_KEY = 'tau.library.platformGroupBy';

  type GroupBy = 'flat' | 'letter' | 'family' | 'category';

  let search = '';
  let showEmpty = false;
  let groupBy: GroupBy = (() => {
    try {
      const saved = localStorage.getItem(GROUP_BY_KEY);
      if (saved === 'flat' || saved === 'letter' || saved === 'family' || saved === 'category') {
        return saved;
      }
    } catch {
      // ignore storage errors
    }
    return 'flat';
  })();
  let sortDir: 'asc' | 'desc' = 'asc';
  let viewMode: 'grid' | 'list' = (() => {
    try {
      return localStorage.getItem(VIEW_MODE_KEY) === 'list' ? 'list' : 'grid';
    } catch {
      return 'grid';
    }
  })();

  function setViewMode(mode: 'list' | 'grid') {
    viewMode = mode;
    try {
      localStorage.setItem(VIEW_MODE_KEY, mode);
    } catch {
      // ignore storage errors
    }
  }

  function setGroupBy(next: GroupBy) {
    groupBy = next;
    try {
      localStorage.setItem(GROUP_BY_KEY, next);
    } catch {
      // ignore storage errors
    }
  }

  function resetFilters() {
    search = '';
    showEmpty = false;
  }

  function fmtBytes(bytes: number): string {
    if (!bytes) return '0 KB';
    if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
    if (bytes >= 1e6) return `${(bytes / 1e6).toFixed(1)} MB`;
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }

  const GROUP_OPTIONS: { id: GroupBy; label: string; title: string }[] = [
    { id: 'flat', label: 'Flat', title: 'Flat view' },
    { id: 'letter', label: 'A–Z', title: 'Group by letter' },
    { id: 'family', label: 'Family', title: 'Group by family / manufacturer' },
    { id: 'category', label: 'Category', title: 'Group by category' },
  ];

  function letterFor(name: string): string {
    const ch = name.trim().charAt(0).toUpperCase();
    return /[A-Z]/.test(ch) ? ch : '#';
  }

  $: visibleScopeCount = showEmpty ? platforms.length : platforms.filter((p) => p.titleCount > 0).length;

  $: filteredPlatforms = (() => {
    const q = search.trim().toLowerCase();
    const list = platforms.filter((p) => {
      if (!showEmpty && p.titleCount === 0) return false;
      if (!q) return true;
      return (
        p.name.toLowerCase().includes(q) ||
        p.id.toLowerCase().includes(q) ||
        p.shortName.toLowerCase().includes(q) ||
        p.manufacturer.toLowerCase().includes(q) ||
        p.category.toLowerCase().includes(q) ||
        p.aliases.some((a) => a.toLowerCase().includes(q)) ||
        p.folders.some((f) => f.toLowerCase().includes(q))
      );
    });

    const dir = sortDir === 'asc' ? 1 : -1;
    return [...list].sort((a, b) => a.name.localeCompare(b.name) * dir);
  })();

  interface PlatformSection {
    key: string;
    label: string;
    count: number;
    items: LibraryPlatformSummary[];
  }

  $: groupedSections = ((): PlatformSection[] => {
    if (groupBy === 'flat') return [];
    const map = new Map<string, LibraryPlatformSummary[]>();
    for (const p of filteredPlatforms) {
      const key =
        groupBy === 'letter'
          ? letterFor(p.name)
          : groupBy === 'family'
            ? p.manufacturer || 'Other'
            : p.category || 'Other';
      const bucket = map.get(key) ?? [];
      bucket.push(p);
      map.set(key, bucket);
    }
    const dir = sortDir === 'asc' ? 1 : -1;
    return [...map.entries()]
      .sort(([a], [b]) => a.localeCompare(b) * dir)
      .map(([label, items]) => ({
        key: label,
        label,
        count: items.length,
        items,
      }));
  })();
</script>

<section class="lp-wrap" data-testid="lib-platform-browser" aria-label="Library platforms">
  <div class="lp-bar">
    <div class="lp-left">
      <div class="lp-search">
        <Icon name="magnifying-glass" size={14} />
        <input
          type="search"
          data-testid="lp-search"
          aria-label="Search platforms"
          placeholder="Search systems"
          bind:value={search}
        />
        {#if search.trim()}
          <button
            type="button"
            class="lp-clear"
            aria-label="Clear search"
            on:click={() => (search = '')}
          >
            <Icon name="x" size={13} />
          </button>
        {/if}
      </div>

      <div class="lp-seg lp-seg-icons" role="group" aria-label="Platform filter">
        <button
          type="button"
          class="lp-seg-btn is-icon"
          class:active={!showEmpty}
          data-testid="lp-filter-with-games"
          aria-label="Platforms with games"
          title="Platforms with games"
          aria-pressed={!showEmpty}
          on:click={() => (showEmpty = false)}
        >
          <Icon name="game-controller" size={15} />
        </button>
        <button
          type="button"
          class="lp-seg-btn is-icon"
          class:active={showEmpty}
          data-testid="lp-filter-show-empty"
          aria-label="Include empty platforms"
          title="Show all platforms (including empty)"
          aria-pressed={showEmpty}
          on:click={() => (showEmpty = true)}
        >
          <Icon name="asterisk" size={15} />
        </button>
      </div>
    </div>

    <div class="lp-right">
      <div class="lp-seg" role="group" aria-label="Organize platforms">
        {#each GROUP_OPTIONS as opt (opt.id)}
          <button
            type="button"
            class="lp-seg-btn"
            class:active={groupBy === opt.id}
            data-group-by={opt.id}
            aria-pressed={groupBy === opt.id}
            title={opt.title}
            on:click={() => setGroupBy(opt.id)}
          >
            {opt.label}
          </button>
        {/each}
      </div>

      <button
        type="button"
        class="lp-dir-btn"
        data-testid="lp-sort-dir"
        aria-label="Toggle sort direction"
        title={sortDir === 'asc' ? 'Ascending (click for descending)' : 'Descending (click for ascending)'}
        on:click={() => (sortDir = sortDir === 'asc' ? 'desc' : 'asc')}
      >
        <Icon name="caret-down" size={12} className={sortDir === 'asc' ? 'lp-dir-up' : ''} />
        <span>{sortDir === 'asc' ? 'Asc' : 'Desc'}</span>
      </button>

      <ViewToggle value={viewMode} onChange={setViewMode} label="Platform view mode" />
    </div>
  </div>

  {#if filteredPlatforms.length === 0}
    <div class="lp-empty">
      <p>No platforms match your current search or filter.</p>
      <Button variant="secondary" size="sm" on:click={resetFilters}>Reset filters</Button>
    </div>
  {:else if groupBy === 'flat'}
    {#if viewMode === 'grid'}
      <div class="lp-grid" data-testid="lib-platform-grid">
        {#each filteredPlatforms as p (p.id)}
          <button
            type="button"
            class="lp-card"
            class:lp-empty-plat={p.titleCount === 0}
            data-testid="lib-platform-card"
            data-platform-id={p.id}
            on:click={() => onSelectPlatform(p.id)}
          >
            <div class="lp-art-wrap" aria-hidden="true">
              <img class="lp-art" src={platformHardwareIcon(p.id, p.category)} alt="" width="76" height="64" />
            </div>
            <strong class="lp-name">{p.name}</strong>
            <span class="lp-count">{p.titleCount} {p.titleCount === 1 ? 'game' : 'games'}</span>
          </button>
        {/each}
      </div>
    {:else}
      <div class="lp-list" data-testid="lib-platform-list">
        {#each filteredPlatforms as p (p.id)}
          <button
            type="button"
            class="lp-list-row"
            class:lp-empty-plat={p.titleCount === 0}
            data-testid="lib-platform-row"
            data-platform-id={p.id}
            on:click={() => onSelectPlatform(p.id)}
          >
            <img class="lp-list-art" src={platformHardwareIcon(p.id, p.category)} alt="" width="40" height="34" />
            <div class="lp-list-main">
              <div class="lp-list-title">
                <strong>{p.name}</strong>
                <Badge tone="neutral" size="sm">{p.shortName}</Badge>
              </div>
              <small class="lp-list-sub">{p.manufacturer} · {p.category}</small>
            </div>
            <div class="lp-list-stats">
              <strong>{p.titleCount} {p.titleCount === 1 ? 'game' : 'games'}</strong>
              <small>
                {#if p.romCount !== p.titleCount}{p.romCount} files · {/if}{fmtBytes(p.totalBytes)}
              </small>
            </div>
            <Icon name="caret-right" size={14} className="lp-row-chevron" />
          </button>
        {/each}
      </div>
    {/if}
  {:else}
    <div class="lp-sections" data-testid="lib-platform-sections">
      {#each groupedSections as sec (sec.key)}
        <section class="lp-section" aria-label={sec.label}>
          <h2 class="lp-group-head">
            {#if groupBy === 'category'}
              <span class="lp-group-ic" aria-hidden="true"><Icon name={categoryIcon(sec.label)} size={16} /></span>
            {/if}
            <span>{sec.label}</span>
            <small>{sec.count}</small>
          </h2>
          {#if viewMode === 'grid'}
            <div class="lp-grid" data-testid="lib-platform-grid">
              {#each sec.items as p (p.id)}
                <button
                  type="button"
                  class="lp-card"
                  class:lp-empty-plat={p.titleCount === 0}
                  data-testid="lib-platform-card"
                  data-platform-id={p.id}
                  on:click={() => onSelectPlatform(p.id)}
                >
                  <div class="lp-art-wrap" aria-hidden="true">
                    <img class="lp-art" src={platformHardwareIcon(p.id, p.category)} alt="" width="76" height="64" />
                  </div>
                  <strong class="lp-name">{p.name}</strong>
                  <span class="lp-count">{p.titleCount} {p.titleCount === 1 ? 'game' : 'games'}</span>
                </button>
              {/each}
            </div>
          {:else}
            <div class="lp-list" data-testid="lib-platform-list">
              {#each sec.items as p (p.id)}
                <button
                  type="button"
                  class="lp-list-row"
                  class:lp-empty-plat={p.titleCount === 0}
                  data-testid="lib-platform-row"
                  data-platform-id={p.id}
                  on:click={() => onSelectPlatform(p.id)}
                >
                  <img class="lp-list-art" src={platformHardwareIcon(p.id, p.category)} alt="" width="40" height="34" />
                  <div class="lp-list-main">
                    <div class="lp-list-title">
                      <strong>{p.name}</strong>
                      <Badge tone="neutral" size="sm">{p.shortName}</Badge>
                    </div>
                    <small class="lp-list-sub">{p.manufacturer} · {p.category}</small>
                  </div>
                  <div class="lp-list-stats">
                    <strong>{p.titleCount} {p.titleCount === 1 ? 'game' : 'games'}</strong>
                    <small>
                      {#if p.romCount !== p.titleCount}{p.romCount} files · {/if}{fmtBytes(p.totalBytes)}
                    </small>
                  </div>
                  <Icon name="caret-right" size={14} className="lp-row-chevron" />
                </button>
              {/each}
            </div>
          {/if}
        </section>
      {/each}
    </div>
  {/if}

  <footer class="lp-foot">
    <span class="lp-summary">
      Showing {filteredPlatforms.length} of {visibleScopeCount} {visibleScopeCount === 1 ? 'platform' : 'platforms'} · {totalTitles} {totalTitles === 1 ? 'title' : 'titles'} ({totalRoms} ROMs)
    </span>
  </footer>
</section>

<style>
  .lp-wrap {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .lp-bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  .lp-left,
  .lp-right {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .lp-search {
    display: flex;
    align-items: center;
    gap: 7px;
    height: var(--ctrl-h-sm);
    padding: 0 10px;
    border-radius: var(--ctrl-radius);
    border: 1px solid var(--border-strong);
    background: var(--bg-input);
    color: var(--text-muted);
    min-width: 260px;
    box-sizing: border-box;
  }

  .lp-search:focus-within {
    border-color: var(--accent);
  }

  .lp-search input {
    border: none;
    background: transparent;
    color: var(--text);
    outline: none;
    width: 100%;
    font-size: 13px;
    min-width: 0;
    /* The app-wide input style draws its own box; here the wrapper is the box. */
    height: auto !important;
    padding: 0 !important;
    border: 0 !important;
    background: transparent !important;
  }

  .lp-clear {
    display: grid;
    place-items: center;
    padding: 2px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }

  .lp-clear:hover {
    color: var(--text);
    background: var(--bg-hover);
  }

  .lp-seg {
    display: inline-flex;
    align-items: center;
    height: var(--ctrl-h-sm);
    padding: 2px;
    gap: 2px;
    background: var(--bg-input);
    border: 1px solid var(--border-strong);
    border-radius: var(--ctrl-radius);
    box-sizing: border-box;
  }

  button.lp-seg-btn {
    height: calc(var(--ctrl-h-sm) - 6px);
    padding: 0 9px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-muted);
    font: inherit;
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
    white-space: nowrap;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition: background-color 0.14s ease, color 0.14s ease;
  }

  button.lp-seg-btn.is-icon {
    width: calc(var(--ctrl-h-sm) - 4px);
    padding: 0;
  }

  button.lp-seg-btn:hover {
    color: var(--text);
  }

  button.lp-seg-btn.active {
    background: var(--bg-hover);
    color: var(--accent);
    font-weight: 600;
  }

  .lp-dir-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: var(--ctrl-h-sm);
    padding: 0 10px;
    border-radius: var(--ctrl-radius);
    border: 1px solid var(--border-strong);
    background: var(--bg-input);
    color: var(--text-secondary);
    font: inherit;
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
    box-sizing: border-box;
  }

  .lp-dir-btn:hover {
    color: var(--text);
    background: var(--bg-hover);
  }

  .lp-dir-btn :global(.lp-dir-up) {
    transform: rotate(180deg);
  }

  .lp-sections {
    display: flex;
    flex-direction: column;
    gap: 22px;
  }

  .lp-section {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .lp-group-head {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }

  .lp-group-ic {
    display: inline-grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 7px;
    background: var(--bg-card);
    border: 1px solid var(--border);
    color: var(--accent);
  }

  .lp-group-head small {
    font-size: 12px;
    font-weight: 500;
    color: var(--text-muted);
  }

  .lp-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(186px, 1fr));
    gap: 14px;
  }

  .lp-card {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 8px;
    padding: 20px 14px 18px;
    border-radius: 14px;
    border: 1px solid var(--border);
    background: var(--bg-card);
    color: var(--text);
    font: inherit;
    cursor: pointer;
    transition: transform 0.14s ease, border-color 0.14s ease, background-color 0.14s ease, opacity 0.14s ease;
  }

  .lp-card:hover {
    transform: translateY(-1px);
    border-color: var(--accent);
    background: var(--bg-elevated);
  }

  .lp-card.lp-empty-plat,
  .lp-list-row.lp-empty-plat {
    opacity: 0.62;
  }

  .lp-card.lp-empty-plat:hover,
  .lp-list-row.lp-empty-plat:hover {
    opacity: 1;
  }

  .lp-card:focus-visible,
  .lp-list-row:focus-visible,
  .lp-seg-btn:focus-visible,
  .lp-dir-btn:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .lp-art-wrap {
    width: 84px;
    height: 70px;
    display: grid;
    place-items: center;
    margin-bottom: 4px;
  }

  .lp-art {
    width: 76px;
    height: 64px;
    object-fit: contain;
    display: block;
    filter: drop-shadow(0 3px 6px rgba(0, 0, 0, 0.22));
  }

  .lp-name {
    font-size: 13.5px;
    font-weight: 600;
    line-height: 1.3;
    color: var(--text);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .lp-count {
    font-size: 12px;
    color: var(--text-muted);
  }

  .lp-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .lp-list-row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 11px 14px;
    border-radius: 12px;
    border: 1px solid var(--border);
    background: var(--bg-card);
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: border-color 0.14s ease, background-color 0.14s ease, opacity 0.14s ease;
  }

  .lp-list-row:hover {
    border-color: var(--accent);
    background: var(--bg-elevated);
  }

  .lp-list-art {
    flex: none;
    object-fit: contain;
    display: block;
  }

  .lp-list-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .lp-list-title {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .lp-list-title strong {
    font-size: 14px;
    color: var(--text);
  }

  .lp-list-sub {
    font-size: 12px;
    color: var(--text-muted);
  }

  .lp-list-stats {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 2px;
    flex: none;
  }

  .lp-list-stats strong {
    font-size: 13px;
    color: var(--text);
  }

  .lp-list-stats small {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .lp-list-row :global(.lp-row-chevron) {
    color: var(--text-muted);
    flex: none;
  }

  .lp-empty {
    border: 1px dashed var(--border-strong);
    border-radius: 12px;
    background: var(--bg-card);
    padding: 28px 20px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    text-align: center;
  }

  .lp-empty p {
    margin: 0;
    font-size: 13.5px;
    color: var(--text-secondary);
  }

  .lp-foot {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
    padding-top: 8px;
    border-top: 1px solid var(--border);
  }

  .lp-summary {
    font-size: 12.5px;
    color: var(--text-muted);
  }
</style>
