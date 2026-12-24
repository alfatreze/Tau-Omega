<script lang="ts">
  import { Badge, Tabs } from '@ui';
  import OmegaUpdate from './OmegaUpdate.svelte';

  type SettingsTab = 'general' | 'plugins' | 'appearance' | 'library' | 'sync' | 'artwork' | 'ai';
  export let tab: SettingsTab = 'general';
  export let showMusicTab = true;

  const TABS: [SettingsTab, string][] = [
    ['general', 'General'],
    ['plugins', 'Plugins'],
    ['appearance', 'Appearance'],
    ['library', 'Library'],
    ['sync', 'Music & Sync'],
    ['artwork', 'Artwork'],
    ['ai', 'Bit AI'],
  ];

  $: visibleTabs = showMusicTab ? TABS : TABS.filter(([id]) => id !== 'sync');
  $: if (!showMusicTab && tab === 'sync') tab = 'general';
</script>

<section class="settings-view page" aria-labelledby="settings-title">
  <header>
    <div>
      <p class="eyebrow">PREFERENCES</p>
      <h1 id="settings-title">Settings</h1>
      <p class="lede">Tau Omega keeps your library work local and reviewable.</p>
    </div>
  </header>

  <Tabs
    className="settings-tabs"
    idPrefix="settings"
    ariaLabel="Settings categories"
    items={visibleTabs.map(([id, text]) => ({ id, label: text }))}
    value={tab}
    onChange={(next) => (tab = next as SettingsTab)}
  />

  <div id={`settings-panel-${tab}`} role="tabpanel" aria-labelledby={`settings-tab-${tab}`} class="settings-panel" tabindex="-1">
    {#if tab === 'general'}
      <slot name="general" />
      <OmegaUpdate manual />
      <section class="settings-card safety-card" aria-labelledby="safety-privacy-title">
        <div class="safety-head">
          <h2 id="safety-privacy-title">Safety &amp; privacy</h2>
        </div>
        <div class="safety-cols">
          <div>
            <div class="safety-row">
              <strong>Card write protection</strong>
              <Badge tone="accent">Enabled</Badge>
            </div>
            <p>Card writes stay off until you review and confirm an explicit plan. Moves require a verified external backup and a second confirmation.</p>
          </div>
          <div>
            <div class="safety-row">
              <strong>What leaves this computer</strong>
              <Badge tone="accent">Never your files</Badge>
            </div>
            <p>
              Your games, saves and music are never uploaded, and reports and history stay here. Features that go online, such as covers, game
              details and updates, send only what they need, like a game’s name. Bit answers on this computer unless you connect an online
              service, and asks before sending it anything.
            </p>
          </div>
        </div>
      </section>
    {:else if tab === 'plugins'}
      <slot name="plugins" />
    {:else if tab === 'appearance'}
      <slot name="appearance" />
    {:else if tab === 'library'}
      <slot name="library" />
    {:else if tab === 'sync'}
      <slot name="sync" />
    {:else if tab === 'artwork'}
      <slot name="artwork" />
    {:else if tab === 'ai'}
      <slot name="ai" />
    {/if}
  </div>
</section>

<style>
  :global(.settings-tabs) {
    margin: 0 0 18px;
  }
  .settings-panel {
    outline: none;
  }
  .safety-card {
    display: grid;
    gap: 14px;
  }
  .safety-head h2 {
    margin: 0;
  }
  .safety-cols {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 14px;
  }
  @media (max-width: 680px) {
    .safety-cols {
      grid-template-columns: 1fr;
    }
  }
  .safety-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 6px;
  }
  .safety-cols strong {
    font-size: 13.5px;
    color: var(--text-strong);
  }
</style>
