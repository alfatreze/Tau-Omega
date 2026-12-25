<script lang="ts">
  // The favorites, playlists and play counts a TAU core keeps on the card. Every change is one write, after a copy on this computer.
  import { open, save } from '@tauri-apps/plugin-dialog';
  import { Badge, Button, EmptyState, Icon, Input, Modal, Select, Tabs } from '@ui';
  import VirtualList from './VirtualList.svelte';
  import { errorMessage, favoritesChange, favoritesCores, favoritesOpen, favoritesReadM3u, favoritesRestore, favoritesWriteM3u } from './tau-api';
  import type { FavoritesBackup, FavoritesEdit, FavoritesState, FavoritesTrack } from './types';

  export let card = '';
  export let coreId = '';

  type Song = FavoritesTrack & { id: number };
  type Naming = { title: string; action: string; note: string; name: string; make: (name: string) => FavoritesEdit; done: string };

  let state: FavoritesState | null = null;
  let library: Song[] = [];
  let backups: FavoritesBackup[] = [];
  let problem = '';
  let notice = '';
  let failed = false;
  let loading = false;
  let busy = false;
  let tab = 'songs';
  let query = '';
  let onlyFavorites = false;
  let selected = new Set<number>();
  let target = 'new';
  let current = 0;
  let naming: Naming | null = null;
  let deleting: number | null = null;
  let restoring: FavoritesBackup | null = null;
  let loaded = '';

  $: if (card && coreId && loaded !== `${card}|${coreId}`) { loaded = `${card}|${coreId}`; notice = ''; void load(); }
  $: favorites = new Set(state?.favorites ?? []);
  $: plays = new Map(state?.plays ?? []);
  $: words = query.trim().toLowerCase();
  $: songs = library.filter((s) => (!onlyFavorites || favorites.has(s.id)) && (!words || `${s.title}\n${s.artist}\n${s.album}`.toLowerCase().includes(words)));
  $: chosen = [...selected].sort((a, b) => a - b);
  $: lists = state?.playlists ?? [];
  $: list = lists[current] ?? null;
  $: if (target !== 'new' && Number(target) >= lists.length) target = 'new';
  $: tabs = [
    { id: 'songs', label: 'Songs' },
    { id: 'playlists', label: 'Playlists', count: lists.length },
    { id: 'copies', label: 'Earlier copies', count: backups.length },
  ];

  const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`;
  function listened(seconds: number): string {
    const minutes = Math.floor(seconds / 60);
    return minutes < 60 ? plural(minutes, 'minute') : `${plural(Math.floor(minutes / 60), 'hour')} ${plural(minutes % 60, 'minute')}`;
  }
  const say = (text: string, bad = false) => { notice = text; failed = bad; };

  function show(next: FavoritesState) {
    if (next.library.length) library = next.library.map((t, id) => ({ ...t, id }));
    state = next;
    backups = next.copies;
    problem = '';
  }

  async function load() {
    const asked = loaded;
    loading = true;
    try {
      const next = await favoritesOpen(card, coreId);
      if (asked !== loaded) return;
      selected = new Set([...selected].filter((id) => id < next.library.length));
      show(next);
    } catch (error) {
      if (asked !== loaded) return;
      state = null; library = []; selected = new Set();
      problem = errorMessage(error);
      try { backups = (await favoritesCores(card)).find((c) => c.core === coreId)?.copies ?? []; } catch { backups = []; }
    } finally {
      if (asked === loaded) loading = false;
    }
  }

  /** One change. When it is refused the card is read again, so the page never shows a state that is gone. */
  async function change(edit: FavoritesEdit, done: string): Promise<boolean> {
    if (!state || busy) return false;
    busy = true;
    try {
      show(await favoritesChange(card, coreId, state.seen, edit));
      say(done);
      return true;
    } catch (error) {
      say(errorMessage(error), true);
      await load();
      return false;
    } finally { busy = false; }
  }

  const star = (tracks: number[], on: boolean) => change({ op: 'favorite', tracks, on }, on ? `${plural(tracks.length, 'song')} marked as favorite.` : `${plural(tracks.length, 'song')} no longer marked as favorite.`);

  function pick(id: number) {
    if (selected.has(id)) selected.delete(id); else selected.add(id);
    selected = selected;
  }

  const nextName = () => `Playlist ${state?.next_number ?? 1}`;
  function create(tracks: number[], from: string) {
    naming = { title: 'New playlist', action: 'Create', note: from, name: nextName(), make: (name) => ({ op: 'create', name, tracks }), done: 'Playlist created.' };
  }
  async function add() {
    if (target === 'new') { create(chosen, `With ${plural(chosen.length, 'song')}.`); return; }
    const to = Number(target);
    if (await change({ op: 'add', list: to, tracks: chosen }, `${plural(chosen.length, 'song')} added to ${lists[to].name}.`)) selected = new Set();
  }
  function rename() {
    if (!list) return;
    const at = current;
    naming = { title: 'Rename playlist', action: 'Rename', note: '', name: list.name, make: (name) => ({ op: 'rename', list: at, name }), done: 'Playlist renamed.' };
  }
  function duplicate() {
    if (!list) return;
    const at = current;
    naming = { title: 'Duplicate playlist', action: 'Duplicate', note: `A second playlist with the same ${plural(list.tracks.length, 'song')}.`, name: nextName(), make: (name) => ({ op: 'duplicate', list: at, name }), done: 'Playlist duplicated.' };
  }
  async function saveName() {
    if (!naming) return;
    const job = naming;
    const before = lists.length;
    const ok = await change(job.make(job.name), job.done);
    naming = null;
    const now = state?.playlists.length ?? 0;
    if (ok && now > before) { current = now - 1; tab = 'playlists'; selected = new Set(); }
  }
  async function moveList(delta: number) {
    const to = current + delta;
    if (await change({ op: 'move_list', list: current, to }, 'Playlist moved.')) current = to;
  }
  async function remove() {
    if (deleting === null) return;
    const at = deleting;
    if (await change({ op: 'delete', list: at }, 'Playlist deleted. The songs are still on the card.')) current = Math.max(0, Math.min(at, (state?.playlists.length ?? 1) - 1));
    deleting = null;
  }

  async function importFile() {
    if (!state) return;
    const path = await open({ multiple: false, filters: [{ name: 'Playlist', extensions: ['m3u', 'm3u8'] }] });
    if (typeof path !== 'string') return;
    try {
      const found = await favoritesReadM3u(card, coreId, path);
      if (!found.tracks.length) { say('None of the songs in that file are in the library on the card.', true); return; }
      const left = found.left_out ? ` ${plural(found.left_out, 'line')} left out: not in the library on the card.` : '';
      naming = { title: 'Import playlist', action: 'Import', note: `${plural(found.tracks.length, 'song')} found.${left}`, name: found.name, make: (name) => ({ op: 'create', name, tracks: found.tracks }), done: 'Playlist imported.' };
    } catch (error) { say(errorMessage(error), true); }
  }
  async function exportFile() {
    if (!state || !list) return;
    const path = await save({ defaultPath: `${list.name.replace(/[\\/:*?"<>|]/g, '-')}.m3u`, filters: [{ name: 'Playlist', extensions: ['m3u'] }] });
    if (!path) return;
    try {
      const left = await favoritesWriteM3u(card, coreId, state.seen, current, path);
      say(left ? `Saved. ${plural(left, 'song')} left out: missing from the library, or part of a cue sheet.` : 'Saved.');
    } catch (error) { say(errorMessage(error), true); }
  }

  async function restore() {
    if (!restoring || busy) return;
    busy = true;
    try {
      show(await favoritesRestore(card, coreId, restoring.name));
      current = 0;
      say('The copy was put back.');
      restoring = null;
      await load();
    } catch (error) {
      restoring = null;
      say(errorMessage(error), true);
    } finally { busy = false; }
  }
  const when = (time: number) => new Date(time * 1000).toLocaleString();
</script>

<section class="fv" aria-label="Favorites">
  <p class="lede">What you marked and made on the Pocket. Changes are written to the card right away, after a copy is saved on this computer.</p>
  <p class="notice" class:bad={failed} role="status">{notice}</p>

  {#if loading && !state}
    <p class="notice">Reading the card…</p>
  {:else if problem}
    <EmptyState icon="star" title="Favorites cannot be opened" description={problem}>
      <svelte:fragment slot="actions"><Button on:click={load}>Try again</Button></svelte:fragment>
    </EmptyState>
  {/if}

  {#if state}
    <p class="totals"><Badge tone="accent">{plural(state.favorites.length, 'favorite')}</Badge><Badge>{plural(lists.length, 'playlist')}</Badge><Badge>{listened(state.listened_seconds)} listened</Badge></p>
    <Tabs items={tabs} bind:value={tab} variant="pill" idPrefix="fv" ariaLabel="Favorites and playlists" />
  {/if}

  {#if state && tab === 'songs'}
    <div id="fv-panel-songs" role="tabpanel" aria-labelledby="fv-tab-songs">
      <div class="bar">
        <Input type="search" bind:value={query} placeholder="Search songs" ariaLabel="Search songs" />
        <Button pill active={onlyFavorites} ariaPressed={onlyFavorites} on:click={() => (onlyFavorites = !onlyFavorites)}>Favorites only</Button>
        <Button disabled={!songs.length} on:click={() => (selected = new Set(songs.map((s) => s.id)))}>Select all shown</Button>
        <Button disabled={busy || !state.favorites.length} on:click={() => create(state?.favorites ?? [], 'With all your favorites.')}>Playlist from favorites…</Button>
      </div>
      {#if chosen.length}
        <div class="bar picked" role="group" aria-label="Selected songs">
          <span>{plural(chosen.length, 'song')} selected</span>
          <Button disabled={busy} on:click={() => star(chosen, true)}>Mark as favorite</Button>
          <Button disabled={busy} on:click={() => star(chosen, false)}>Remove mark</Button>
          <Select bind:value={target} ariaLabel="Playlist to add to">
            <option value="new">New playlist</option>
            {#each lists as l, i}<option value={String(i)}>{l.name}</option>{/each}
          </Select>
          <Button variant="primary" disabled={busy} on:click={add}>Add to playlist</Button>
          <Button variant="ghost" on:click={() => (selected = new Set())}>Clear</Button>
        </div>
      {/if}
      {#if songs.length}
        <div class="songs">
          <VirtualList items={songs} rowHeight={46} key={(s) => String(s.id)} label="Songs" resetKey={`${words}|${onlyFavorites}`} let:item={s}>
            <div class="song" role="listitem">
              <input type="checkbox" checked={selected.has(s.id)} aria-label={`Select ${s.title}`} on:change={() => pick(s.id)} />
              <Button variant="ghost" size="xs" iconOnly disabled={busy} ariaPressed={favorites.has(s.id)} ariaLabel={`Favorite: ${s.title}`} title={favorites.has(s.id) ? 'Remove mark' : 'Mark as favorite'} on:click={() => star([s.id], !favorites.has(s.id))}><Icon name={favorites.has(s.id) ? 'star-fill' : 'star'} size={16} /></Button>
              <span class="what"><strong>{s.title}</strong><small>{s.artist} · {s.album}</small></span>
              <small class="plays">{plays.has(s.id) ? `Played ${plural(plays.get(s.id) ?? 0, 'time')}` : ''}</small>
            </div>
          </VirtualList>
        </div>
      {:else}
        <EmptyState compact icon="music-notes" title="No songs to show" description={onlyFavorites && !words ? 'No song is marked as a favorite yet.' : 'No song matches your search.'} />
      {/if}
    </div>
  {:else if state && tab === 'playlists'}
    <div id="fv-panel-playlists" role="tabpanel" aria-labelledby="fv-tab-playlists">
      {#if state.playlists_problem}
        <p class="notice bad">{state.playlists_problem}</p>
      {:else}
        <div class="bar">
          <Button variant="primary" disabled={busy} on:click={() => create([], 'It starts empty. Add songs from the Songs list.')}>New playlist…</Button>
          <Button disabled={busy} on:click={importFile}>Import .m3u…</Button>
          <span class="room">Room for {plural(state.room, 'more song')} in all playlists together</span>
        </div>
        {#if list}
          <div class="lists">
            <ul aria-label="Playlists">
              {#each lists as l, i}<li><Button variant="ghost" active={i === current} ariaPressed={i === current} className="fv-pick" on:click={() => (current = i)}><span>{l.name}</span><small>{l.tracks.length}</small></Button></li>{/each}
            </ul>
            <div class="one">
              <h3>{list.name}</h3>
              <div class="bar">
                <Button disabled={busy} on:click={rename}>Rename…</Button>
                <Button disabled={busy} on:click={duplicate}>Duplicate…</Button>
                <Button disabled={busy || current === 0} ariaLabel="Move playlist up" on:click={() => moveList(-1)}>Move up</Button>
                <Button disabled={busy || current === lists.length - 1} ariaLabel="Move playlist down" on:click={() => moveList(1)}>Move down</Button>
                <Button disabled={busy} on:click={exportFile}>Save as .m3u…</Button>
                <Button variant="danger" disabled={busy} on:click={() => (deleting = current)}>Delete…</Button>
              </div>
              {#if list.tracks.length}
                <ol aria-label={`Songs in ${list.name}`}>
                  {#each list.tracks as t, i}
                    {@const song = t === null ? null : library[t]}
                    <li class:missing={!song}>
                      <span class="what"><strong>{song ? song.title : 'Missing song'}</strong><small>{song ? `${song.artist} · ${song.album}` : 'Not in the library on the card. It comes back when the song does.'}</small></span>
                      <Button variant="ghost" size="xs" disabled={busy || i === 0} ariaLabel={`Move song ${i + 1} up`} on:click={() => change({ op: 'move', list: current, at: i, to: i - 1 }, 'Song moved.')}>↑</Button>
                      <Button variant="ghost" size="xs" disabled={busy || i === list.tracks.length - 1} ariaLabel={`Move song ${i + 1} down`} on:click={() => change({ op: 'move', list: current, at: i, to: i + 1 }, 'Song moved.')}>↓</Button>
                      <Button variant="ghost" size="xs" iconOnly disabled={busy} ariaLabel={`Take song ${i + 1} out`} title="Take out of the playlist" on:click={() => change({ op: 'remove', list: current, at: [i] }, 'Song taken out of the playlist.')}><Icon name="x" size={13} /></Button>
                    </li>
                  {/each}
                </ol>
              {:else}
                <EmptyState compact icon="music-notes" title="This playlist is empty" description="Select songs in the Songs list and add them." />
              {/if}
            </div>
          </div>
        {:else}
          <EmptyState icon="music-notes" title="No playlists yet" description="Make one here, or on the Pocket." />
        {/if}
      {/if}
    </div>
  {/if}

  {#if (state && tab === 'copies') || (!state && backups.length)}
    <div id="fv-panel-copies" role={state ? 'tabpanel' : 'region'} aria-label="Earlier copies">
      <p class="lede">A copy is saved on this computer before each change. Putting one back brings back its favorites, play counts and playlists.</p>
      {#if backups.length}
        <ul class="copies">
          {#each backups as b (b.name)}<li><span class="what"><strong>{when(b.time)}</strong><small>{plural(b.favorites, 'favorite')} · {plural(b.playlists, 'playlist')}</small></span><Button disabled={busy} ariaLabel={`Put back the copy of ${when(b.time)}`} on:click={() => (restoring = b)}>Put back…</Button></li>{/each}
        </ul>
      {:else}
        <EmptyState compact icon="clock-counter-clockwise" title="No copies yet" description="The first one is saved when you change something." />
      {/if}
    </div>
  {/if}
</section>

{#if naming}
  <Modal title={naming.title} size="sm" {busy} onClose={() => (naming = null)}>
    <form id="fv-name" on:submit|preventDefault={saveName}>
      {#if naming.note}<p>{naming.note}</p>{/if}
      <label for="fv-name-input">Name, up to 31 characters</label>
      <Input id="fv-name-input" bind:value={naming.name} size="md" />
    </form>
    <svelte:fragment slot="footer">
      <Button disabled={busy} on:click={() => (naming = null)}>Cancel</Button>
      <Button variant="primary" disabled={busy || !naming.name.trim()} on:click={saveName}>{naming.action}</Button>
    </svelte:fragment>
  </Modal>
{/if}
{#if deleting !== null && lists[deleting]}
  <Modal title={`Delete ${lists[deleting].name}?`} role="alertdialog" size="sm" {busy} onClose={() => (deleting = null)}>
    <p>The playlist is removed from the card. The songs stay, and a copy is saved on this computer first.</p>
    <svelte:fragment slot="footer">
      <Button disabled={busy} on:click={() => (deleting = null)}>Cancel</Button>
      <Button variant="danger-solid" disabled={busy} on:click={remove}>Delete playlist</Button>
    </svelte:fragment>
  </Modal>
{/if}
{#if restoring}
  <Modal title="Put this copy back?" role="alertdialog" size="sm" {busy} onClose={() => (restoring = null)}>
    <p>The favorites, play counts and playlists on the card become those of {when(restoring.time)}. What is on the card now is copied to this computer first.</p>
    <svelte:fragment slot="footer">
      <Button disabled={busy} on:click={() => (restoring = null)}>Cancel</Button>
      <Button variant="primary" disabled={busy} on:click={restore}>Put back</Button>
    </svelte:fragment>
  </Modal>
{/if}

<style>
  .fv { display: grid; gap: 12px; padding: 4px 0 16px; min-width: 0; }
  .lede { margin: 0; font-size: 13.5px; }
  .notice { margin: 0; min-height: 1.4em; } .notice.bad { color: var(--warn-text); }
  .totals { display: flex; flex-wrap: wrap; gap: 6px; margin: 0; }
  .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin: 10px 0; }
  .bar :global(input[type='search']) { flex: 1 1 220px; width: auto; max-width: 340px; }
  .song :global([aria-pressed='true']) { color: var(--accent); }
  .picked { padding: 8px 12px; background: var(--accent-soft-bg); border: 1px solid var(--border); border-radius: 9px; font-size: 13px; }
  .room { color: var(--text-muted); font-size: 12px; }
  .songs { display: flex; height: min(56vh, 560px); border: 1px solid var(--border); border-radius: 9px; overflow: hidden; }
  .song { display: flex; align-items: center; gap: 10px; height: 46px; padding: 0 12px; border-bottom: 1px solid var(--border-subtle); box-sizing: border-box; }
  .what { flex: 1; min-width: 0; display: grid; }
  .what strong, .what small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .what strong { font-size: 13px; font-weight: 600; color: var(--text); }
  small { color: var(--text-muted); font-size: 12px; }
  .plays { flex: none; }
  .lists { display: grid; grid-template-columns: minmax(150px, 220px) minmax(0, 1fr); gap: 16px; align-items: start; }
  ul, ol { list-style: none; margin: 0; padding: 0; }
  .lists ul { display: grid; gap: 4px; }
  .lists :global(.fv-pick) { width: 100%; justify-content: space-between; }
  .lists :global(.fv-pick span) { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .one h3 { margin: 0; overflow-wrap: anywhere; }
  .one ol, .copies { border: 1px solid var(--border); border-radius: 9px; max-height: 56vh; overflow-y: auto; }
  .one ol li, .copies li { display: flex; align-items: center; gap: 6px; padding: 7px 12px; border-bottom: 1px solid var(--border-subtle); }
  .one ol li:last-child, .copies li:last-child { border-bottom: 0; }
  .missing strong { color: var(--warn-text); }
  .copies { margin-top: 10px; }
  form { display: grid; gap: 8px; } form p { margin: 0; } label { font-size: 13px; }
  @media (max-width: 760px) { .lists { grid-template-columns: minmax(0, 1fr); } }
</style>
