<script lang="ts">
  // A plugin section opened from the main menu (D-034): its views as tabs, for one of the cores they work with.
  import { Button, EmptyState, Tabs } from '@ui';
  import { extensionsForSection, extensionsWithoutCore, menuSections, type CoreExtensionRenderContext, type CorePluginHost } from './coreExtensions';
  import { pluginSettings, type PluginSettings } from './pluginSettingsStore';
  import type { Core } from './types';

  export let sectionId = '';
  export let card = '';
  export let cardLabel = '';
  export let cores: Core[] = [];
  export let coreId = '';
  export let host: CorePluginHost | null = null;
  export let chooseCore: (id: string) => void = () => {};
  export let openCards: () => void = () => {};

  const viewsFor = (core: Core, settings: PluginSettings) => extensionsForSection(sectionId, {
    device: 'analogue_pocket' as const,
    coreId: core.id,
    platformIds: [core.platform],
    core,
    pluginSettings: settings,
  });

  $: section = menuSections($pluginSettings).find((s) => s.id === sectionId);
  // Cores that have something to show here, the music players first in their usual order.
  $: rank = new Map((host?.audioCores ?? []).map((c, i) => [c.id, i]));
  $: matching = cores
    .filter((c) => viewsFor(c, $pluginSettings).length > 0)
    .sort((a, b) => (rank.get(a.id) ?? 999) - (rank.get(b.id) ?? 999));
  $: chosen = cores.find((c) => c.id === coreId) ?? null;
  $: base = matching.find((c) => c.id === coreId) ?? matching[0] ?? null;
  $: views = base ? viewsFor(base, $pluginSettings) : extensionsWithoutCore(sectionId, $pluginSettings);

  let tab = '';
  $: if (views.length && !views.some((v) => v.id === tab)) tab = (views.find((v) => v.defaultTab) ?? views[0]).id;
  $: view = views.find((v) => v.id === tab) ?? null;
  // A view with its own picker may be pointed at any core the user chose in it.
  $: core = view?.ownsCorePicker ? (chosen ?? base) : base;
  $: renderContext = views.length
    ? ({
        card,
        cardLabel,
        coreId: core?.id ?? '',
        coreLabel: core ? core.shortname || core.id : '',
        mediaRoot: card && core?.media_platform ? `${card.replace(/\/+$/, '')}/Assets/${core.media_platform}/common` : '',
        core,
        host,
        chooseCore,
      } satisfies CoreExtensionRenderContext)
    : null;
</script>

<section class="page plugin-section" aria-labelledby="plugin-section-title" data-testid="plugin-section">
  <header class="ps-head">
    <div>
      <p class="eyebrow">{cardLabel || 'NO CARD OPEN'}</p>
      <h1 id="plugin-section-title">{section?.label ?? ''}</h1>
    </div>
    {#if view && !view.ownsCorePicker && matching.length > 1}
      <label class="ps-core">
        <span>Core</span>
        <select aria-label="Core" value={base?.id} on:change={(e) => chooseCore(e.currentTarget.value)}>
          {#each matching as c (c.id)}<option value={c.id}>{c.shortname || c.id}</option>{/each}
        </select>
      </label>
    {/if}
  </header>

  {#if !view || !renderContext}
    <EmptyState
      icon="sd-card"
      title={card ? 'No core on this card uses this' : 'Open a card'}
      description={card
        ? `${section?.label ?? 'This section'} needs a core it works with. Install one, or open another card.`
        : `${section?.label ?? 'This section'} works with the cores on a card. Open one to begin.`}
    >
      <svelte:fragment slot="actions"><Button variant="primary" on:click={openCards}>Go to Card</Button></svelte:fragment>
    </EmptyState>
  {:else}
    {#if views.length > 1}
      <Tabs
        idPrefix="plugin-section"
        ariaLabel={`${section?.label ?? 'Plugin'} sections`}
        items={views.map((v) => ({ id: v.id, label: v.label }))}
        value={tab}
        onChange={(next) => (tab = next)}
      />
    {/if}
    <div id={`plugin-section-panel-${tab}`} role="tabpanel" aria-label={view.label} tabindex="-1">
      {#key `${view.id}|${card}|${view.ownsCorePicker ? '' : renderContext.coreId}`}
        <svelte:component this={view.component} {...view.props(renderContext)} />
      {/key}
    </div>
  {/if}
</section>

<style>
  .ps-head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: 12px;
  }
  .ps-core {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }
</style>
