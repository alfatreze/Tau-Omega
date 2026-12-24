<script lang="ts">
  // The "What belongs here" tab: the list of collections, systems and games a card should hold. Editing it never writes to a card.
  import { onMount } from 'svelte';
  import { Badge, Button, EmptyState, Icon, Input, OverflowMenu, Select, type OverflowMenuItem } from '@ui';
  import { errorMessage } from './backend';
  import type { ProfileFiles } from './cardProfile';
  import CardProfileReview from './CardProfileReview.svelte';
  import { addToCard, checkProfile, loadProfiles, newProfile, profileBook, profileOf, reviewAsked, wantedBy } from './cardProfileStore';
  import { plural, size } from './coresFormat';
  import type { CardProfile, ProfileEntry, ProfileEntryKind } from './generated';
  import type { IconName } from './icons/phosphor';
  import { loadLibraryNow } from './libraryGames';
  import ProfileVersionsSelect from './ProfileVersionsSelect.svelte';
  import { cardProfileDelete, cardProfileSave, cardProfileUse } from './tau-api';

  /** The open card's path. */
  export let card = '';
  export let openCore: (id: string) => unknown = () => {};
  export let openLibraryPage: () => unknown = () => {};

  const KIND_ICON: Record<ProfileEntryKind, IconName> = { collection: 'stack', system: 'game-controller', game: 'joystick' };

  let cardId = '';
  let files: ProfileFiles | null = null;
  let choices: { kind: ProfileEntryKind; key: string; title: string; games: number }[] = [];
  let toAdd = '';
  let renaming = false;
  let name = '';
  let confirmDelete = false;
  let reviewing = false;
  let busy = false;
  let loading = true;
  let notice = '';
  let error = '';

  $: cards = $profileBook.cards;
  $: current = cards.find((c) => c.card_id === cardId) ?? null;
  $: profile = profileOf($profileBook, current);
  $: shared = profile ? cards.filter((c) => c.profile_id === profile?.id && c.card_id !== cardId) : [];
  $: spare = $profileBook.profiles.filter((p) => p.id !== profile?.id);
  $: free = choices.filter((c) => !profile?.entries.some((e) => e.kind === c.kind && e.key === c.key));
  $: if ($reviewAsked && !loading && current?.connected && profile) {
    reviewAsked.set(false);
    reviewing = true;
  }

  let loadedFor: string | null = null;
  $: if (mounted && card !== loadedFor) void load(card);
  let mounted = false;
  onMount(() => (mounted = true));

  async function load(path: string) {
    loadedFor = path;
    loading = true;
    error = '';
    try {
      const book = await loadProfiles(path);
      cardId = (book.cards.find((c) => c.connected) ?? book.cards[0])?.card_id ?? '';
      const library = await loadLibraryNow();
      const count = new Map<string, { title: string; games: number }>();
      for (const g of library.groups) {
        const known = count.get(g.platformId);
        if (known) known.games += 1;
        else count.set(g.platformId, { title: g.platformName, games: 1 });
      }
      choices = [
        ...library.collections.map((c) => ({ kind: 'collection' as const, key: c.id, title: c.name, games: 0 })),
        ...[...count].map(([key, v]) => ({ kind: 'system' as const, key, ...v })).sort((a, b) => a.title.localeCompare(b.title)),
      ];
    } catch (e) {
      error = errorMessage(e);
    } finally {
      loading = false;
    }
  }

  // Counts follow the list; an answer for an earlier list is dropped.
  let asked = 0;
  $: void measure(profile, current?.card_id ?? '');
  async function measure(p: CardProfile | null, _card: string) {
    const mine = ++asked;
    if (!p) {
      files = null;
      return;
    }
    const found = await wantedBy(p, current).catch(() => null);
    if (mine === asked) files = found;
  }

  async function change(work: () => Promise<unknown>) {
    busy = true;
    error = '';
    notice = '';
    try {
      await work();
      await loadProfiles(card);
      void checkProfile(card);
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  const save = (next: Partial<CardProfile>) => change(() => cardProfileSave({ ...profile!, ...next }));
  const use = (id: string | null) => change(() => cardProfileUse(cardId, id));

  const start = () =>
    change(async () => {
      const made = await cardProfileSave(newProfile(current?.label ?? 'My card'));
      await cardProfileUse(cardId, made.id);
    });

  function move(from: number, to: number) {
    const entries = [...profile!.entries];
    entries.splice(to, 0, ...entries.splice(from, 1));
    void save({ entries });
  }

  const replace = (at: number, entry: ProfileEntry | null) =>
    save({ entries: profile!.entries.flatMap((e, i) => (i !== at ? [e] : entry ? [entry] : [])) });

  function add() {
    const found = choices.find((c) => `${c.kind} ${c.key}` === toAdd);
    toAdd = '';
    if (found && current) void change(() => addToCard(current!, [{ kind: found.kind, key: found.key, title: found.title, versions: 'best' }]));
  }

  $: menu = [
    { id: 'rename', label: 'Rename', onSelect: () => { name = profile?.name ?? ''; renaming = true; } },
    ...spare.map((p) => ({ id: p.id, label: `Use “${p.name}” instead`, onSelect: () => void use(p.id) })),
    { id: 'stop', label: 'Stop using it for this card', onSelect: () => void use(null) },
    { id: 'delete', label: 'Delete profile…', danger: true, onSelect: () => (confirmDelete = true) },
  ] satisfies OverflowMenuItem[];
</script>

<div class="cpv" data-testid="card-profile">
  {#if cards.length > 1}
    <label class="cpv-card">
      <span>Card</span>
      <Select bind:value={cardId} ariaLabel="Card">
        {#each cards as c (c.card_id)}
          <option value={c.card_id}>{c.label}{c.connected ? ' (connected)' : ''}</option>
        {/each}
      </Select>
    </label>
  {/if}
  {#if notice}<p class="cpv-note" role="status">{notice}</p>{/if}
  {#if error}<p class="cpv-err" role="alert">{error}</p>{/if}

  {#if !current}
    {#if !loading}
      <EmptyState
        icon="sd-card"
        title={card ? 'This card cannot keep a profile' : 'No card yet'}
        description={card ? 'Omega cannot tell it apart from other cards.' : 'Open a card once. You can then choose what belongs on it, also when it is not connected.'}
      />
    {/if}
  {:else if !profile}
    <EmptyState icon="list-bullets" title={`Nothing chosen for ${current.label}`} description="Choose the collections, systems and games that belong on this card. Omega then shows what to add or remove, and changes nothing until you agree.">
      <Button variant="primary" disabled={busy} on:click={start}>Choose what belongs here</Button>
      {#each spare.slice(0, 3) as p (p.id)}
        <Button variant="ghost" disabled={busy} on:click={() => use(p.id)}>Use “{p.name}”</Button>
      {/each}
    </EmptyState>
  {:else}
    <div class="cpv-head">
      <div>
        {#if renaming}
          <form on:submit|preventDefault={() => { renaming = false; void save({ name }); }}>
            <Input bind:value={name} ariaLabel="Profile name" />
            <Button variant="secondary" size="sm" type="submit" disabled={!name.trim()}>Save</Button>
          </form>
        {:else}
          <h2>{profile.name}</h2>
        {/if}
        <p class="cpv-sub">
          {#if files}{plural(files.wanted.length, 'file')} · {size(files.bytes)}{/if}
          {#if shared.length}· also used by {shared.map((c) => c.label).join(', ')}{/if}
        </p>
      </div>
      <div class="cpv-actions">
        <Button variant="primary" size="md" disabled={busy || !current.connected || !profile.entries.length} on:click={() => (reviewing = true)}>Review changes…</Button>
        <OverflowMenu items={menu} label="Profile options" disabled={busy} />
      </div>
    </div>
    {#if !current.connected}<p class="cpv-note">Connect {current.label} to review and send changes.</p>{/if}
    {#if confirmDelete}
      <div class="cpv-confirm" role="group" aria-label="Delete this profile">
        <span>Delete “{profile.name}”? Files on your cards stay where they are.</span>
        <Button variant="danger" size="sm" disabled={busy} on:click={() => { confirmDelete = false; const id = profile?.id ?? ''; void change(() => cardProfileDelete(id)); }}>Delete</Button>
        <Button variant="ghost" size="sm" on:click={() => (confirmDelete = false)}>Cancel</Button>
      </div>
    {/if}

    {#if profile.entries.length}
      <ol class="cpv-list" aria-label="What belongs on this card">
        {#each profile.entries as e, i (`${e.kind} ${e.key}`)}
          {@const has = files?.entries[i]}
          <li>
            <Icon name={KIND_ICON[e.kind]} size={18} />
            <div class="cpv-main">
              <strong>{e.title}</strong>
              <small>{#if has}{has.games ? `${plural(has.games, 'game')} · ${size(has.bytes)}` : 'Nothing in your library now'}{/if}</small>
            </div>
            <ProfileVersionsSelect value={e.versions} label={`Versions of ${e.title}`} disabled={busy} onChange={(versions) => void replace(i, { ...e, versions })} />
            <span class="cpv-up"><Button variant="ghost" size="xs" ariaLabel={`Move ${e.title} up`} disabled={busy || i === 0} on:click={() => move(i, i - 1)}><Icon name="caret-down" size={13} /></Button></span>
            <Button variant="ghost" size="xs" ariaLabel={`Move ${e.title} down`} disabled={busy || i === profile.entries.length - 1} on:click={() => move(i, i + 1)}><Icon name="caret-down" size={13} /></Button>
            <Button variant="ghost" size="xs" ariaLabel={`Take ${e.title} off the list`} disabled={busy} on:click={() => void replace(i, null)}><Icon name="x" size={13} /></Button>
          </li>
        {/each}
      </ol>
      <p class="cpv-sub">When a card is too small, Omega suggests leaving out entries from the end.</p>
    {:else}
      <p class="cpv-note">The list is empty. Add a collection or a system here, or a single game from its page in the Library.</p>
    {/if}

    <div class="cpv-add">
      <Select bind:value={toAdd} ariaLabel="Add a collection or system" disabled={busy || !free.length}>
        <option value="">Add a collection or system…</option>
        <optgroup label="Collections">
          {#each free.filter((c) => c.kind === 'collection') as c (c.key)}<option value={`collection ${c.key}`}>{c.title}</option>{/each}
        </optgroup>
        <optgroup label="Systems">
          {#each free.filter((c) => c.kind === 'system') as c (c.key)}<option value={`system ${c.key}`}>{c.title} ({c.games})</option>{/each}
        </optgroup>
      </Select>
      <Button variant="secondary" size="sm" disabled={busy || !toAdd} on:click={add}>Add</Button>
      <Button variant="ghost" size="sm" on:click={openLibraryPage}>Open the Library</Button>
    </div>

    {#if profile.never.length}
      <h3 class="cpv-h">Never on this card</h3>
      <ul class="cpv-never" aria-label="Never on this card">
        {#each profile.never as g (g.key)}
          <li>
            <Badge tone="neutral" size="sm">{g.title}</Badge>
            <Button variant="ghost" size="xs" ariaLabel={`Allow ${g.title} again`} disabled={busy} on:click={() => void save({ never: profile?.never.filter((x) => x.key !== g.key) })}><Icon name="x" size={12} /></Button>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</div>

{#if reviewing && current && profile}
  <CardProfileReview
    card={current}
    {profile}
    {openCore}
    on:close={() => (reviewing = false)}
    on:sent={(e) => {
      reviewing = false;
      notice = e.detail;
      void checkProfile(card);
    }}
  />
{/if}

<style>
  .cpv { display: grid; gap: 12px; }
  .cpv-card { display: flex; gap: 10px; align-items: center; font-size: 13px; }
  .cpv-head { display: flex; justify-content: space-between; gap: 16px; align-items: flex-start; }
  .cpv-head h2 { margin: 0; }
  .cpv-head form, .cpv-actions, .cpv-add { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .cpv-sub { margin: 2px 0 0; font-size: 12.5px; color: var(--text-secondary); }
  .cpv-note { margin: 0; font-size: 13px; color: var(--text-secondary); }
  .cpv-err { margin: 0; font-size: 13px; color: var(--danger-text); }
  .cpv-confirm { display: flex; gap: 8px; align-items: center; padding: 10px 12px; border: 1px solid var(--warn-border); border-radius: 10px; background: var(--warn-bg); color: var(--warn-text); font-size: 13px; }
  .cpv-list { list-style: none; margin: 0; padding: 0; border: 1px solid var(--border); border-radius: 12px; background: var(--bg-surface); }
  .cpv-list li { display: flex; gap: 8px; align-items: center; padding: 10px 14px; border-bottom: 1px solid var(--border); }
  .cpv-list li:last-child { border: 0; }
  .cpv-main { flex: 1; min-width: 0; display: grid; gap: 2px; font-size: 13.5px; }
  .cpv-main small { font-size: 12px; color: var(--text-muted); }
  .cpv-up { display: inline-flex; transform: rotate(180deg); }
  .cpv-h { margin: 8px 0 0; font-size: 13.5px; }
  .cpv-never { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; gap: 8px; }
  .cpv-never li { display: inline-flex; align-items: center; gap: 2px; }
</style>
