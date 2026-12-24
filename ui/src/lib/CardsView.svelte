<script lang="ts">
  // The Card page: what is about the card as a whole. Overview (known cards, updates, what needs attention, libraries), what belongs on
  // it, and History (every sync). Cores are not listed here: the Cores section has them, grouped like the openFPGA Library.
  import { Button, Badge, EmptyState, Tabs } from '@ui';
  import CardIcon from './CardIcon.svelte';
  import StartGuide from './StartGuide.svelte';
  import { matchingPlugins } from './pluginMatch';
  import { activationOf, placementOf, pluginSettings, setPlacement } from './pluginSettingsStore';
  import { showToast } from './toastStore';
  import { coreUpdateCount } from './marketStore';
  import { coresGroups, coresTotal, coresTreeStore } from './coresStore';
  import { checkStorageCapacity, listScreenshots } from './tau-api';
  import { plural, size } from './coresFormat';
  import type { VolumeSpace } from './types';
  import FirmwarePanel from './FirmwarePanel.svelte';
  import CardProfileView from './CardProfileView.svelte';
  import NeededFilesModal from './NeededFilesModal.svelte';
  import { isMusicCoreAllowed, musicFeatures } from './musicFlagsStore';
  import { cardBindingStore, cardDevice, cardTargetInspectStore, openCardWizard } from './systemStore';
  import type { Core } from './types';
  $: disabledCount = $coresTreeStore.reduce((n, p) => n + p.cores.filter((c) => c.disabled).length, 0);
  export let cardMounted: boolean | null = null; export let ejectedSafely = ''; export let path = '';
  export let knownCards: string[] = []; export let notice = '';
  export let cores: Core[] = [];
  export let mountedCards: string[] = [];
  export let cardName: (cardPath: string) => string;
  export let chooseFolder: (which: 'card') => unknown; export let openFolder: () => unknown; export let openKnownCard: (card: string) => unknown;
  export let openCoreLibrary: (core: Core) => unknown; export let openCore: (id: string) => unknown; export let browseCores: () => unknown; export let openUpdates: () => unknown;
  export let openMarketplace: () => unknown = () => {}; export let openLibraryPage: () => unknown = () => {};
  /** Which tab shows; the page above can switch it (a sync's "View details" opens History). */
  export let tab: 'overview' | 'profile' | 'history' = 'overview';
  const TABS: [typeof tab, string][] = [['overview', 'Overview'], ['profile', 'What belongs here'], ['history', 'History']];
  let checklistOpen = false;
  $: needing = $coresTreeStore.flatMap((n) => n.cores.filter((c) => c.missing > 0).map((c) => ({ ...c, platformName: n.platform.name })));
  $: libraries = cores.filter((c) => c.library_capable && isMusicCoreAllowed(c, $musicFeatures));
  $: libraryGroups = (() => {
    const byKey = new Map<string, Core[]>();
    for (const c of libraries) {
      const k = c.media_platform || c.id;
      const list = byKey.get(k);
      if (list) list.push(c);
      else byKey.set(k, [c]);
    }
    return [...byKey.entries()].map(([key, group]) => {
      const sorted = [...group].sort((a, b) => {
        const aName = a.shortname || a.id;
        const bName = b.shortname || b.id;
        const aSecondary = /\bdev\b|diagnostic/i.test(aName) ? 1 : 0;
        const bSecondary = /\bdev\b|diagnostic/i.test(bName) ? 1 : 0;
        return aSecondary - bSecondary || aName.length - bName.length || aName.localeCompare(bName);
      });
      const rep = sorted[0];
      const tracksVal = group.find((c) => c.tracks !== null)?.tracks ?? null;
      return { key, rep, cores: sorted, tracks: tracksVal };
    });
  })();
  // A music library sits several clicks deep in its core. Offer the main menu once; either answer is stored as the placement.
  $: menuOffer = (() => {
    const core = libraryGroups[0]?.rep;
    if (!core) return null;
    for (const plugin of matchingPlugins({ device: 'analogue_pocket', coreId: core.id, platformIds: [core.platform], core })) {
      if (activationOf($pluginSettings, plugin.id) === 'off') continue;
      const section = plugin.sections.find((s) => s.core_page && placementOf($pluginSettings, plugin.id, s) === 'core_page' && !$pluginSettings[plugin.id]?.placement?.[s.id]);
      if (section) return { plugin: plugin.id, section: section.id, label: section.label };
    }
    return null;
  })();
  function answerMenuOffer(show: boolean) {
    if (!menuOffer) return;
    const { plugin, section, label } = menuOffer;
    setPlacement(plugin, section, show ? 'both' : 'core_page');
    if (show) showToast(`${label} is in the main menu. You can change this in Settings, Plugins.`);
  }
  // Card-wide numbers: space on the volume, what is on it, how many screenshots. Read-only; a failure just hides that figure.
  let space: VolumeSpace | null = null; let shots: number | null = null; let statsFor = '';
  $: if (path && statsFor !== path) { statsFor = path; space = null; shots = null; void loadStats(path); }
  async function loadStats(p: string) {
    try { const c = await checkStorageCapacity(p, 0); if (statsFor === p) space = c.space; } catch { /* hidden */ }
    try { const s = await listScreenshots(p); if (statsFor === p) shots = s.length; } catch { /* hidden */ }
  }
  $: usedBytes = space ? space.total_bytes - space.available_bytes : 0;
  $: usedPct = space && space.total_bytes ? Math.min(100, Math.round((usedBytes / space.total_bytes) * 100)) : 0;
  $: tracks = libraryGroups.reduce((n, g) => n + (g.tracks ?? 0), 0);
  $: platformCount = $coresTreeStore.filter((n) => n.platform.id !== '_none').length;
</script>

<section class="page" id="cards"><header><div><p class="eyebrow">YOUR CARD</p><h1>Card</h1><p class="lede">What is on your card, and what needs attention.</p></div><Button variant="primary" size="md" on:click={() => chooseFolder('card')}>Open card…</Button></header>
    {#if cardMounted === false}<div class="ejected-banner" role="status"><span>{ejectedSafely && ejectedSafely === path ? 'Safely ejected. You can unplug it now.' : 'This card is no longer connected.'}</span><Button variant="ghost" size="xs" on:click={() => openKnownCard(path)}>Reconnect</Button></div>{/if}
    <StartGuide cardOpen={!!path && cardMounted === true} takesCores={$cardTargetInspectStore?.topology !== 'system_or_cart'} coreCount={Math.max(cores.length, $coresTotal)} {tracks} playsMusic={libraryGroups.length > 0} returning={!path && knownCards.length > 0} openCard={() => chooseFolder('card')} {openMarketplace} openLibrary={openLibraryPage} openMusic={() => libraryGroups[0] && openCoreLibrary(libraryGroups[0].rep)} />
    {#if knownCards.length}<section class="known-cards" aria-labelledby="known-cards-title"><p class="eyebrow">QUICK OPEN</p><h2 id="known-cards-title">Known cards</h2><div class="known-card-list">{#each knownCards as card}<button class="known-card" class:active={path === card} on:click={() => openKnownCard(card)}><span class="known-card-icon" aria-hidden="true"><CardIcon size={24} /></span><span class="known-card-body"><strong class="known-card-name">{cardName(card)}</strong><span class="known-card-badge" class:mounted={mountedCards.includes(card)}>{mountedCards.includes(card) ? 'Available now' : 'Recently used'}</span><span class="known-card-path">{card}</span></span></button>{/each}</div></section>{/if}
    <Tabs
      className="card-tabs"
      idPrefix="card"
      ariaLabel="Card sections"
      items={TABS.map(([id, label]) => ({ id, label }))}
      value={tab}
      onChange={(next) => (tab = TABS.find(([id]) => id === next)?.[0] ?? 'overview')}
    />
    <div id={`card-panel-${tab}`} role="tabpanel" aria-labelledby={`card-tab-${tab}`} tabindex="-1">
    {#if tab === 'history'}
      <slot />
    {:else if tab === 'profile'}
      <CardProfileView card={cardMounted === false ? '' : path} {openCore} {openLibraryPage} />
    {:else}
    <p class="notice" role="status">{notice}</p>
    {#if path}
      <div class="card-bind-bar" data-testid="card-bind-bar">
        <span>
          System: <strong>{$cardTargetInspectStore?.hardware_name ?? ($cardDevice?.device === 'game_bub' ? 'Game Bub' : 'Analogue Pocket')}</strong>
          {#if $cardTargetInspectStore?.stack_name}
            <Badge tone="info" size="sm">{$cardTargetInspectStore.stack_name}</Badge>
          {/if}
        </span>
        <Button variant="ghost" size="sm" on:click={() => openCardWizard(path)}>Change system</Button>
      </div>
    {/if}
    {#if path && $cardTargetInspectStore?.topology === 'system_or_cart'}
      {@const insp = $cardTargetInspectStore}
      <section class="card-sum" aria-labelledby="card-target-title" data-testid="card-target-summary">
        <div class="section-title">
          <div>
            <p class="eyebrow">{insp.hardware_name.toUpperCase()} · {insp.stack_name ? insp.stack_name.toUpperCase() : 'SYSTEM SD'}</p>
            <h2 id="card-target-title">{insp.rom_count} {insp.rom_count === 1 ? 'ROM' : 'ROMs'} · {insp.save_count} {insp.save_count === 1 ? 'save' : 'saves'}</h2>
          </div>
          <span class="sum-actions">
            <Button variant="ghost" size="sm" on:click={openFolder}>Refresh</Button>
          </span>
        </div>
        <dl class="sum-stats" aria-label="System totals">
          <div><dt>Hardware</dt><dd>{insp.hardware_name}</dd></div>
          <div><dt>Software</dt><dd>{insp.stack_name ?? 'None'}</dd></div>
          <div><dt>ROMs</dt><dd>{insp.rom_count}</dd></div>
          <div><dt>Saves</dt><dd>{insp.save_count}</dd></div>
          <div><dt>Cheats</dt><dd>{insp.cheat_db_present ? 'Ready' : 'Not present'}</dd></div>
        </dl>
        {#if insp.loader_files.length}
          <h3 class="sum-h">Files this card needs</h3>
          <ul class="sum-list" aria-label="Files this card needs">
            {#each insp.loader_files as lf (lf.rel_path)}
              <li class="loader-row">
                <code>/{lf.rel_path}</code>
                <Badge tone={lf.present ? 'accent' : 'warn'} size="sm">{lf.present ? 'Present' : 'Missing'}</Badge>
              </li>
            {/each}
          </ul>
        {/if}
        {#if insp.optional_blobs.length}
          <h3 class="sum-h">Optional files</h3>
          <ul class="sum-list" aria-label="Optional files">
            {#each insp.optional_blobs as ob (ob.rel_path)}
              <li class="loader-row">
                <code>/{ob.rel_path}</code>
                <Badge tone={ob.present ? 'accent' : 'neutral'} size="sm">{ob.present ? 'Present' : 'Optional'}</Badge>
              </li>
            {/each}
          </ul>
        {/if}
        {#if insp.firmware_hint}
          <p class="sum-note">{insp.firmware_hint}</p>
        {/if}
      </section>
    {:else if path && (cores.length || $coresTotal > 0 || $cardDevice?.device === 'game_bub')}
      {@const isGameBub = $cardDevice?.device === 'game_bub'}
      <section class="card-sum" aria-labelledby="card-sum-title">
        <div class="section-title"><div><p class="eyebrow">{isGameBub ? 'ON THIS GAME BUB CARD' : 'ON THIS CARD'}</p><h2 id="card-sum-title">{plural($coresTotal, 'core')} installed</h2></div><span class="sum-actions"><Button variant="ghost" size="sm" ariaLabel="Refresh this card" title="Refresh" on:click={openFolder}>Refresh</Button><Button variant="ghost" size="sm" on:click={browseCores}>Browse cores</Button></span></div>
        <dl class="sum-stats" aria-label="Card totals">
          <div><dt>Cores</dt><dd>{$coresTotal}</dd></div>
          {#if !isGameBub}<div><dt>Platforms</dt><dd>{platformCount}</dd></div>{/if}
          {#if disabledCount}<div><dt>Disabled</dt><dd><button class="sum-link" aria-label={`${disabledCount} cores disabled on the Pocket. Open the Cores page`} on:click={browseCores}>{disabledCount} <small>on the Pocket</small></button></dd></div>{/if}
          {#if !isGameBub}<div><dt>Categories</dt><dd>{$coresGroups.filter((g) => g.name !== 'No platform').length}</dd></div>{/if}
          {#if libraryGroups.length}<div><dt>Library tracks</dt><dd>{tracks}</dd></div>{/if}
          <div class:ok={$coreUpdateCount === 0}><dt>Updates</dt><dd>{#if $coreUpdateCount}<button class="sum-link" aria-label={`${$coreUpdateCount} core updates available. Open the updates`} on:click={openUpdates}>{$coreUpdateCount} <small>available</small></button>{:else}0{/if}</dd></div>
          {#if !isGameBub && shots !== null}<div><dt>Screenshots</dt><dd>{shots}</dd></div>{/if}
        </dl>
        {#if space}
          <div class="sum-space"><div class="sum-bar" role="img" aria-label={`${size(usedBytes)} used of ${size(space.total_bytes)}, ${size(space.available_bytes)} free`}><span style={`width:${usedPct}%`}></span></div>
            <p>{size(usedBytes)} used of {size(space.total_bytes)} · <strong>{size(space.available_bytes)} free</strong></p></div>
        {/if}
        {#if needing.length}
          <h3 class="sum-h">Needs attention</h3>
          <ul class="sum-list" aria-label="Cores that need a file">{#each needing as c (c.id)}<li><Button variant="ghost" size="sm" className="sum-row-btn" on:click={() => openCore(c.id)}><strong>{c.shortname}</strong> <small>{c.platformName} · needs {plural(c.missing, 'file')}</small></Button></li>{/each}</ul>
        {:else}<p class="sum-ok">Every core has the files it needs.</p>{/if}
        {#if !isGameBub && $coresTotal > 0}<p class="sum-check"><Button variant="ghost" size="sm" on:click={() => (checklistOpen = true)}>BIOS and system files…</Button></p>{/if}
        {#if libraryGroups.length}
          <h3 class="sum-h">Music libraries</h3>
          <ul class="sum-list" aria-label="Music libraries">
            {#each libraryGroups as g (g.key)}
              <li>
                <Button variant="ghost" size="sm" className="sum-row-btn" on:click={() => openCoreLibrary(g.rep)}>
                  <strong>{g.rep.shortname || g.rep.id}</strong>
                  <small>{g.tracks === null ? 'Not set up yet' : plural(g.tracks, 'track')}{g.cores.length > 1 ? ` · shared by ${g.cores.length} cores` : ''} · open library</small>
                </Button>
              </li>
            {/each}
          </ul>
          {#if menuOffer}
            <div class="sum-offer" role="group" aria-label={`${menuOffer.label} in the main menu`}>
              <span>Want {menuOffer.label} in the main menu, one click away?</span>
              <span class="sum-actions"><Button variant="secondary" size="sm" on:click={() => answerMenuOffer(true)}>Add it to the menu</Button><Button variant="ghost" size="sm" on:click={() => answerMenuOffer(false)}>Leave it</Button></span>
            </div>
          {/if}
        {/if}
      </section>
    {:else}<EmptyState icon="handheld" title="No card selected" description="Open your card to see its cores and music." />{/if}
    <FirmwarePanel card={path} />
    {#if checklistOpen && path}<NeededFilesModal card={path} {openCore} onClose={() => (checklistOpen = false)} />{/if}
    {/if}
    </div>
</section>
<style>
  :global(.card-tabs){margin:6px 0 16px}
  .card-sum{border:1px solid var(--border);border-radius:12px;background:var(--bg-surface);padding:14px 16px;margin-top:12px}
  .sum-stats{display:grid;grid-template-columns:repeat(auto-fill,minmax(120px,1fr));gap:10px;margin:12px 0 0}.sum-stats>div{background:var(--bg-subtle);border:1px solid var(--bg-hover);border-radius:9px;padding:9px 12px}.sum-stats dt{font-size:11.5px;color:var(--text-muted)}.sum-stats dd{margin:2px 0 0;font-size:17px;font-weight:700;color:var(--text)}
  .sum-space{margin:12px 0 0}.sum-space p{margin:6px 0 0;font-size:12.5px;color:var(--text-secondary)}.sum-bar{height:8px;border-radius:99px;background:var(--bg-input);border:1px solid var(--border);overflow:hidden}.sum-bar span{display:block;height:100%;background:var(--accent-solid)}
  .sum-link{background:none;border:0;padding:0;font:inherit;font-weight:700;color:var(--warn-text);cursor:pointer;text-align:left}.sum-link small{font-size:11.5px;font-weight:400;color:var(--warn-text)}.sum-link:hover{text-decoration:underline}.sum-link:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
  .sum-check{margin:6px 0 0}
  .sum-actions{display:flex;gap:4px}.sum-offer{display:flex;justify-content:space-between;align-items:center;gap:8px 12px;flex-wrap:wrap;margin-top:8px;padding:8px 12px;border-radius:9px;background:var(--bg-subtle);font-size:13px}
  .sum-h{margin:14px 0 6px;font-size:11px;letter-spacing:.09em;color:var(--text-secondary);text-transform:uppercase}.sum-ok{font-size:13px;color:var(--accent-soft-text);margin:10px 0 0}
  .sum-list{list-style:none;margin:0;padding:0;display:grid;gap:2px}.sum-list :global(.sum-row-btn){width:100%;justify-content:flex-start;text-align:left;gap:8px}.sum-list small{color:var(--text-muted);font-size:12px}
  .card-bind-bar{display:flex;justify-content:space-between;align-items:center;gap:12px;margin-top:8px;padding:8px 12px;border:1px solid var(--border);border-radius:10px;background:var(--bg-elevated);font-size:13px}
  .card-bind-bar > span{display:inline-flex;align-items:center;gap:8px;flex-wrap:wrap}
  .loader-row{display:flex;justify-content:space-between;align-items:center;padding:4px 0;font-size:12.5px}
</style>
