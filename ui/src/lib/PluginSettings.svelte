<script lang="ts">
  // Settings -> Plugins: which core plugins are used and where their screens show.
  import { ToggleSwitch } from '@ui';
  import type { ConverterManifest, SectionPlacement } from './generated';
  import { matchingPlugins, PLUGINS } from './pluginMatch';
  import {
    activationOf, conversionsOf, placementOf, pluginSettings, setActivation, setConversions, setPlacement, setProvider, providersOf, wantsConverter,
    type Activation,
  } from './pluginSettingsStore';
  import { showToast } from './toastStore';
  import type { Core } from './types';

  export let cores: Core[] = [];

  $: detected = new Set(
    cores.flatMap((core) =>
      matchingPlugins({ device: 'analogue_pocket', coreId: core.id, platformIds: [core.platform], core }).map((p) => p.id),
    ),
  );

  const converterName = (c: ConverterManifest) =>
    c.from === c.to ? `Repair ${c.from.toUpperCase()} files` : `Convert ${c.from.toUpperCase()} to ${c.to.toUpperCase()}`;
</script>

{#each PLUGINS as plugin (plugin.id)}
  <section class="pl-card" aria-labelledby={`pl-${plugin.id}`} data-testid={`plugin-${plugin.id}`}>
    <h2 id={`pl-${plugin.id}`}>{plugin.name}</h2>
    <p class="pl-about">{plugin.description} {detected.has(plugin.id) ? 'Detected on this card.' : 'Not detected on this card.'}</p>
    <div class="pl-row">
      <div>
        <b>Use this plugin</b>
        <small>Auto shows it when the card has a core it works with.</small>
      </div>
      <select
        aria-label={`${plugin.name} support`}
        value={activationOf($pluginSettings, plugin.id)}
        on:change={(e) => {
          setActivation(plugin.id, e.currentTarget.value as Activation);
          showToast('Saved.');
        }}
      >
        <option value="auto">Auto (detect from card)</option>
        <option value="on">Always on</option>
        <option value="off">Always off</option>
      </select>
    </div>
    {#each plugin.sections.filter((s) => s.core_page) as section (section.id)}
      <div class="pl-row">
        <div>
          <b>Where {section.label} shows</b>
          <small>On the pages of its cores, as its own entry in the main menu, or both.</small>
        </div>
        <select
          aria-label={`Where ${plugin.name} ${section.label} shows`}
          value={placementOf($pluginSettings, plugin.id, section)}
          disabled={activationOf($pluginSettings, plugin.id) === 'off'}
          on:change={(e) => {
            setPlacement(plugin.id, section.id, e.currentTarget.value as SectionPlacement);
            showToast('Saved.');
          }}
        >
          <option value="core_page">Core page</option>
          <option value="main_menu">Main menu</option>
          <option value="both">Both</option>
        </select>
      </div>
    {/each}
    {#if plugin.library?.converters.length}
      {@const chosen = conversionsOf($pluginSettings, plugin.id)}
      <div class="pl-row">
        <div>
          <b>Convert when adding files</b>
          <small>Converted copies are kept by Omega and listed with the game. Your files are never changed.</small>
        </div>
        <ToggleSwitch label={`${plugin.name}: convert when adding files`} checked={chosen.auto} on:click={() => setConversions(plugin.id, { ...chosen, auto: !chosen.auto })} />
      </div>
      {#each plugin.library.converters as converter (converter.id)}
        {@const on = wantsConverter($pluginSettings, plugin.id, converter)}
        <div class="pl-row">
          <div>
            <b>{converterName(converter)}</b>
            <small>{converter.summary}</small>
          </div>
          <ToggleSwitch
            label={converterName(converter)}
            checked={on}
            disabled={!chosen.auto}
            on:click={() => setConversions(plugin.id, { ...chosen, converters: { ...chosen.converters, [converter.id]: !on } })}
          />
        </div>
      {/each}
    {/if}
    {#each plugin.providers ?? [] as provider (provider.id)}
      {@const on = providersOf($pluginSettings, plugin.id).includes(provider.id)}
      <div class="pl-row">
        <div>
          <b>Look up games with {provider.name}</b>
          <small>{provider.notice} Nothing is asked until you press the button on the games screen.</small>
          <small>{provider.attribution}</small>
        </div>
        <ToggleSwitch label={`Look up games with ${provider.name}`} checked={on} on:click={() => setProvider(plugin.id, provider.id, !on)} />
      </div>
    {/each}
  </section>
{/each}

<style>
  .pl-card {
    max-width: 820px;
    margin-bottom: 14px;
    padding: 22px 24px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--bg-card);
  }
  h2 {
    margin: 0 0 6px;
  }
  .pl-about {
    margin: 0 0 8px;
    color: var(--text-muted);
    font-size: 13px;
  }
  .pl-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 0 0;
    border-top: 1px solid var(--border);
    margin-top: 12px;
  }
  .pl-row small {
    display: block;
    color: var(--text-muted);
    font-size: 12px;
  }
</style>
