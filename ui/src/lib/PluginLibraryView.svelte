<script lang="ts">
  // A plugin's library (D-039): the user's files for it grouped into games, the file of each that would be sent, and
  // what the open card already holds. Writing to the card happens only through the reviewed send dialog.
  import { Badge, Button, EmptyState, Icon, Input } from '@ui';
  import { errorMessage } from './backend';
  import type { GameCover, GameView, LibraryView, ReleaseView } from './generated';
  import { get } from 'svelte/store';
  import { onDestroy } from 'svelte';
  import { PLUGINS } from './pluginMatch';
  import { conversionsOf, pluginSettings, providersOf } from './pluginSettingsStore';
  import PluginSendModal from './PluginSendModal.svelte';
  import CardToLibraryModal from './CardToLibraryModal.svelte';
  import SpectrumControlsModal from './SpectrumControlsModal.svelte';
  import GameArtworkPickerSheet from './GameArtworkPickerSheet.svelte';
  import { parseControls, schemeBadge, summarizeControls } from './spectrumControls';
  import {
    pluginGameCovers,
    pluginLibraryRefresh,
    pluginMetadataLookup,
    pluginKnownControls,
    pluginSetControls,
    pluginSetPreferred,
  } from './tau-api';

  export let card = '';
  export let pluginId: string;

  $: plugin = PLUGINS.find((p) => p.id === pluginId);
  $: title = plugin?.library?.title ?? '';
  $: supportsControls = plugin?.library?.controls_schema === 'spectrumdeck-ctl1';

  let sending = false;
  let pulling = false;
  let dismissedCardPullKey = '';
  let editingControls: GameView | null = null;
  let knownControls: string | null = null;
  $: cardPullKey =
    card && library?.card.state === 'present' && library.card.only_on_card > 0
      ? `${card}:${library.card.only_on_card}`
      : '';
  let editingArtwork: GameView | null = null;
  let savingControls = false;
  let controlsError = '';

  let library: LibraryView | null = null;
  let loading = true;
  let error = '';
  let query = '';
  let open = new Set<string>();
  let limit = 60;
  let request = 0;

  async function load(c: string, id: string = pluginId) {
    const mine = ++request;
    loading = true;
    error = '';
    try {
      const next = await pluginLibraryRefresh(id, c || null, conversionsOf(get(pluginSettings), id), providersOf(get(pluginSettings), id));
      if (mine === request) {
        forgetCovers();
        library = next;
      }
    } catch (e) {
      if (mine === request) error = errorMessage(e);
    } finally {
      if (mine === request) loading = false;
    }
  }

  // Cover pictures arrive after the list, a few at a time, for the games on screen.
  let covers: Record<string, GameCover> = {};
  let askedCovers = new Set<string>();
  let coverRun = 0;

  function forgetCovers() {
    coverRun++;
    covers = {};
    askedCovers = new Set();
  }

  async function fetchCovers(games: GameView[]) {
    const run = coverRun;
    const ids = games.map((g) => g.game_id).filter((id) => !askedCovers.has(id));
    ids.forEach((id) => askedCovers.add(id));
    for (let at = 0; at < ids.length && run === coverRun; at += 12) {
      try {
        const found = await pluginGameCovers(pluginId, card || null, ids.slice(at, at + 12));
        if (run === coverRun) covers = { ...covers, ...Object.fromEntries(found.map((c) => [c.game_id, c])) };
      } catch {
        // A missing picture is not worth an error: the list works without it.
        return;
      }
    }
  }

  $: void load(card, pluginId);

  async function choose(gameId: string, sha256: string | null) {
    error = '';
    try {
      await pluginSetPreferred(pluginId, gameId, sha256);
      await load(card);
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function editControls(game: GameView) {
    controlsError = '';
    knownControls = await pluginKnownControls(pluginId, game.title).catch(() => null);
    editingControls = game;
  }

  async function saveControls(gameId: string, controlsJson: string | null) {
    savingControls = true;
    controlsError = '';
    try {
      await pluginSetControls(pluginId, gameId, controlsJson);
      editingControls = null;
      await load(card);
    } catch (e) {
      controlsError = errorMessage(e);
    } finally {
      savingControls = false;
    }
  }

  function controlsOf(game: GameView) {
    return parseControls(game.controls_json) ?? parseControls(game.card_controls_json);
  }

  $: providers = (plugin?.providers ?? []).filter((p) => providersOf($pluginSettings, pluginId).includes(p.id));

  let looking = false;
  let lookupLine = '';
  let stopped = false;
  onDestroy(() => (stopped = true));

  async function lookUp() {
    looking = true;
    stopped = false;
    error = '';
    let asked = 0;
    let found = 0;
    try {
      for (const provider of providers) {
        while (!stopped) {
          const round = await pluginMetadataLookup(pluginId, provider.id);
          asked += round.asked;
          found += round.found;
          lookupLine = `Asked ${provider.name} about ${count(asked, 'file')}, ${count(round.remaining, 'game')} to go…`;
          if (round.problem) throw new Error(round.problem);
          if (!round.asked || !round.remaining) break;
        }
      }
      lookupLine = asked ? `Asked about ${count(asked, 'file')} and recognised ${found.toLocaleString()}.` : 'There is nothing new to ask about.';
      await load(card);
    } catch (e) {
      lookupLine = '';
      await load(card);
      error = errorMessage(e);
    } finally {
      looking = false;
    }
  }

  function toggle(id: string) {
    if (open.has(id)) open.delete(id);
    else open.add(id);
    open = open;
  }

  const count = (n: number, word: string) => `${n.toLocaleString()} ${word}${n === 1 ? '' : 's'}`;
  const lead = (game: GameView): ReleaseView => game.releases[0];
  const coverFrom: Record<string, string> = {
    card: 'The cover on this card',
    art: 'Box picture',
    screen: 'From the game’s loading screen',
  };
  const modelName = (model: string) => (/^\d+k$/.test(model) ? model.toUpperCase() : model.charAt(0).toUpperCase() + model.slice(1));

  $: needle = query.trim().toLowerCase();
  $: found = (library?.games ?? []).filter((g) => !needle || g.title.toLowerCase().includes(needle));
  $: shown = found.slice(0, limit);
  $: void fetchCovers(shown);
  $: cardLine = describeCard(library, plugin?.name ?? '');

  function describeCard(view: LibraryView | null, name: string): string {
    const c = view?.card;
    if (!c || c.state === 'no_card') return 'No card is open, so this shows your own files only.';
    if (c.state === 'empty') return `This card has no ${name} library yet.`;
    if (c.state === 'unreadable') return '';
    const other = c.only_on_card ? ` ${count(c.only_on_card, 'game')} on it ${c.only_on_card === 1 ? 'is' : 'are'} not in your library.` : '';
    return `This card’s library has ${count(c.games, 'game')}.${other}`;
  }
</script>

<section class="spec" aria-label={`${title} games`} data-testid="plugin-library">
  <div class="spec-head">
    <div>
      <p>{library ? count(library.games.length, 'game') : `Your ${title} games`}</p>
      {#if cardLine}<p class="spec-note">{cardLine}</p>{/if}
    </div>
    <div class="spec-actions">
      {#if providers.length && library?.games.length}
        {#if looking}
          <Button variant="secondary" size="sm" disabled={stopped} on:click={() => (stopped = true)}>Stop looking up</Button>
        {:else}
          <Button variant="secondary" size="sm" disabled={loading} on:click={lookUp}>Look up details</Button>
        {/if}
      {/if}
      <Button variant="secondary" size="sm" disabled={loading} on:click={() => load(card)}>{loading ? 'Reading…' : 'Refresh'}</Button>
      {#if card && library?.card.state === 'present' && library.card.only_on_card > 0}
        <Button
          variant="secondary"
          size="sm"
          data-testid="plugin-sync-from-card-btn"
          disabled={loading}
          on:click={() => (pulling = true)}
        >
          Sync from card…
        </Button>
      {/if}
      {#if card && library?.games.length}
        <Button variant="primary" size="sm" disabled={loading} on:click={() => (sending = true)}>Review send…</Button>
      {/if}
    </div>
  </div>

  {#if lookupLine}<p class="spec-note" role="status">{lookupLine}</p>{/if}
  {#if error}<p class="spec-warn" role="alert">{error}</p>{/if}
  {#if library?.card.state === 'unreadable'}
    <p class="spec-warn" role="alert">Omega cannot read the library on this card, so it will leave it as it is. ({library.card.problem})</p>
  {/if}
  {#if library?.unidentified}
    <p class="spec-warn" role="status">{count(library.unidentified, 'file')} could not be read and {library.unidentified === 1 ? 'is' : 'are'} not listed. Scan the folder again in Library.</p>
  {/if}

  {#if library?.conversion_problems.length}
    <div class="spec-warn" role="status">
      {count(library.conversion_problems.length, 'file')} could not be converted:
      <ul>{#each library.conversion_problems.slice(0, 5) as problem}<li>{problem}</li>{/each}</ul>
    </div>
  {/if}

  {#if card && library?.card.state === 'present' && library.card.only_on_card > 0 && dismissedCardPullKey !== cardPullKey}
    <div class="spec-pull-banner" role="region" aria-label="Games on card not in library" data-testid="card-only-banner">
      <div class="spec-pull-copy">
        <strong>{count(library.card.only_on_card, 'game')} on this card {library.card.only_on_card === 1 ? 'is' : 'are'} not in your library.</strong>
        <span>Review titles, covers, and files before copying them into Tau Omega.</span>
      </div>
      <div class="spec-pull-actions">
        <Button variant="primary" size="sm" disabled={loading} on:click={() => (pulling = true)}>Review &amp; sync to library…</Button>
        <Button variant="ghost" size="sm" on:click={() => (dismissedCardPullKey = cardPullKey)}>Dismiss</Button>
      </div>
    </div>
  {/if}

  {#if loading && !library}
    <p class="spec-note" role="status">Reading your library…</p>
  {:else if library && !library.games.length}
    <EmptyState
      icon="game-controller"
      title={`No ${title} games yet`}
      description={`Add the folder that holds your ${title} files in Library and scan it. They appear here grouped by game.`}
    />
  {:else if library}
    <Input type="search" ariaLabel={`Search ${title} games`} placeholder="Search by title" bind:value={query} />
    {#if !found.length}
      <EmptyState compact title="No games match" description="Try another title." />
    {/if}
    <ul class="spec-list" aria-label={`${title} games`}>
      {#each shown as game (game.game_id)}
        <li>
          <Button variant="ghost" className="spec-toggle" ariaExpanded={open.has(game.game_id)} on:click={() => toggle(game.game_id)}>
            <span class="spec-row">
              <span class="spec-name">
                <span class="spec-cover">
                  {#if covers[game.game_id]}<img src={covers[game.game_id].data_url} alt="" title={coverFrom[covers[game.game_id].source]} />{/if}
                </span>
                <span class="spec-file"><strong>{game.title}</strong>{#if game.details}<small>{game.details}</small>{/if}</span>
              </span>
              <span class="spec-badges">
                {#if game.model}<Badge>{modelName(game.model)}</Badge>{/if}
                {#if supportsControls}
                  {@const ctl = controlsOf(game)}
                  {#if ctl}
                    <Badge tone={game.controls_json ? 'info' : 'neutral'} title={game.controls_json ? 'Your own controls' : 'The controls on the card'}>
                      {schemeBadge(ctl)}
                    </Badge>
                  {/if}
                {/if}
                <Badge>{count(game.releases.length, 'file')}</Badge>
                {#if !lead(game).launchable}<Badge tone="warn" title="It can be copied to the card, but the core cannot start it from its library.">Copy only</Badge>{/if}
                {#if game.on_card}<Badge tone="accent">On card</Badge>{/if}
              </span>
            </span>
          </Button>
          {#if open.has(game.game_id)}
            <ul class="spec-files" aria-label={`Files of ${game.title}`}>
              {#each game.releases as file (file.release.sha256)}
                <li>
                  <span class="spec-file"><strong>{file.release.label}</strong><small>{file.release.rel_path}</small></span>
                  <span class="spec-badges">
                    <Badge>{file.release.format.toUpperCase()}</Badge>
                    {#if file.preferred}<Badge tone="info" title="The file Omega would send">Preferred</Badge>{/if}
                    <Badge tone={file.launchable ? 'neutral' : 'warn'}>{file.launchable ? 'Starts from library' : 'Copy only'}</Badge>
                    {#if file.on_card}<Badge tone="accent">On card</Badge>{/if}
                    {#if file.converted_from}<Badge>Converted</Badge>{/if}
                    {#if file.untested}<Badge tone="warn" title="Made by a conversion that may not behave like the original">Untested</Badge>{/if}
                    {#if !file.present}<Badge tone="danger">Missing</Badge>{/if}
                    {#if !file.preferred && file.present}
                      <Button variant="secondary" size="xs" ariaLabel={`Send ${file.release.label} of ${game.title}`} disabled={loading} on:click={() => choose(game.game_id, file.release.sha256)}>Send this one</Button>
                    {/if}
                  </span>
                </li>
              {/each}
              {#if game.chosen}
                <li><span class="spec-note">You chose the file to send.</span><Button variant="ghost" size="xs" disabled={loading} on:click={() => choose(game.game_id, null)}>Let Omega choose</Button></li>
              {/if}
            </ul>
            {#if supportsControls || plugin?.library?.platform}
              {@const ctl = supportsControls ? controlsOf(game) : null}
              <div class="spec-controls">
                <span class="spec-note">
                  {#if supportsControls}
                    {#if ctl}
                      Controls: <strong>{summarizeControls(ctl)}</strong> ({game.controls_json ? 'your own' : 'on the card'})
                    {:else}
                      Controls: none set. Games Omega knows get theirs when you send.
                    {/if}
                  {/if}
                </span>
                <div class="spec-row-actions">
                  {#if plugin?.library?.platform}
                    <Button
                      variant="secondary"
                      size="xs"
                      ariaLabel={`Edit artwork for ${game.title}`}
                      disabled={loading}
                      on:click={() => (editingArtwork = game)}
                    >
                      <Icon name="image" size={14} /> Artwork…
                    </Button>
                  {/if}
                  {#if supportsControls}
                    <Button
                      variant="secondary"
                      size="xs"
                      ariaLabel={`Edit controls for ${game.title}`}
                      disabled={loading}
                      on:click={() => editControls(game)}
                    >
                      <Icon name="game-controller" size={14} /> Controls…
                    </Button>
                  {/if}
                </div>
              </div>
            {/if}
          {/if}
        </li>
      {/each}
    </ul>
    {#if found.length > shown.length}
      <Button variant="secondary" size="sm" on:click={() => (limit += 60)}>Show more ({(found.length - shown.length).toLocaleString()})</Button>
    {/if}
    {#if providers.length && library.games.some((g) => g.details)}
      {#each providers as provider (provider.id)}<p class="spec-note">{provider.attribution}</p>{/each}
    {/if}
  {/if}
</section>

{#if sending}
  <PluginSendModal {card} {pluginId} onClose={() => (sending = false)} onSent={() => { sending = false; void load(card); }} />
{/if}

{#if pulling && card}
  <CardToLibraryModal
    mode="plugin"
    {card}
    {pluginId}
    pluginName={plugin?.name ?? title}
    onClose={() => (pulling = false)}
    onSynced={() => {
      pulling = false;
      void load(card);
    }}
  />
{/if}

{#if editingControls}
  <SpectrumControlsModal
    gameTitle={editingControls.title}
    savedJson={editingControls.controls_json}
    cardJson={editingControls.card_controls_json}
    knownJson={knownControls}
    busy={savingControls}
    error={controlsError}
    onSave={(json) => saveControls(editingControls!.game_id, json)}
    onClose={() => { if (!savingControls) { editingControls = null; controlsError = ''; } }}
  />
{/if}

{#if editingArtwork && plugin?.library}
  <GameArtworkPickerSheet
    platformId={plugin.library.platform}
    platformName={plugin.name}
    romName={lead(editingArtwork).release.rel_path}
    close={() => (editingArtwork = null)}
    onChanged={() => {
      forgetCovers();
      void fetchCovers(shown);
    }}
  />
{/if}

<style>
  .spec {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .spec-head {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
  }
  .spec-actions {
    display: flex;
    gap: 8px;
  }
  .spec-head p,
  .spec-warn,
  .spec-note {
    margin: 0;
  }
  .spec-note {
    color: var(--text-secondary);
    font-size: 13px;
  }
  .spec-warn {
    background: var(--warn-bg);
    color: var(--warn-text);
    border-radius: 8px;
    padding: 8px 12px;
    font-size: 13px;
  }
  .spec-list,
  .spec-files {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .spec :global(button.spec-toggle) {
    width: 100%;
    height: auto;
    padding: 10px 12px;
    justify-content: flex-start;
    white-space: normal;
    line-height: 1.3;
  }
  .spec-list > li {
    border-bottom: 1px solid var(--border-strong);
  }
  .spec-row,
  .spec-files li {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    width: 100%;
    text-align: left;
  }
  .spec-files {
    padding: 0 12px 10px 24px;
  }
  .spec-controls {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    padding: 0 12px 10px 24px;
  }
  .spec-row-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .spec-files li {
    padding: 6px 0;
  }
  .spec-name {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  .spec-cover {
    flex: none;
    width: 40px;
    height: 52px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 4px;
    background: var(--border-strong);
    overflow: hidden;
  }
  .spec-cover img {
    max-width: 100%;
    max-height: 100%;
    image-rendering: pixelated;
  }
  .spec-file {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .spec-file small {
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
  .spec-badges {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .spec-pull-banner {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 10px 14px;
    padding: 11px 14px;
    border: 1px solid color-mix(in srgb, var(--accent) 42%, var(--border));
    border-radius: 10px;
    background: var(--accent-soft-bg);
  }
  .spec-pull-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12.5px;
    min-width: 0;
  }
  .spec-pull-copy strong {
    color: var(--text);
  }
  .spec-pull-copy span {
    color: var(--text-muted);
  }
  .spec-pull-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    flex: none;
  }
</style>
