<script lang="ts">
  // Adds games, a system or a collection to what belongs on a card. Nothing is sent from here.
  import { onMount } from 'svelte';
  import { Button, Modal, Select } from '@ui';
  import { errorMessage } from './backend';
  import { addToCard, checkProfile, loadProfiles, profileBook, profileOf } from './cardProfileStore';
  import { plural } from './format';
  import type { ProfileEntry, ProfileVersions } from './generated';
  import ProfileVersionsSelect from './ProfileVersionsSelect.svelte';
  import { cardBindingStore } from './systemStore';
  import { showToast } from './toastStore';

  export let entries: ProfileEntry[] = [];
  export let onClose: () => void = () => {};

  let cardId = '';
  let versions: ProfileVersions = 'best';
  let busy = false;
  let loading = true;
  let error = '';

  const open = $cardBindingStore?.card_key ?? '';
  $: card = $profileBook.cards.find((c) => c.card_id === cardId) ?? null;
  $: profile = profileOf($profileBook, card);
  $: others = profile ? $profileBook.cards.filter((c) => c.profile_id === profile?.id && c.card_id !== cardId) : [];
  $: onlyGames = entries.every((e) => e.kind === 'game');
  $: what = entries.length === 1 ? entries[0].title : plural(entries.length, 'game');

  onMount(async () => {
    try {
      const book = await loadProfiles(open);
      cardId = (book.cards.find((c) => c.connected) ?? book.cards[0])?.card_id ?? '';
    } catch (e) {
      error = errorMessage(e);
    } finally {
      loading = false;
    }
  });

  async function add(never: boolean) {
    if (!card) return;
    busy = true;
    error = '';
    try {
      await addToCard(card, entries.map((e) => ({ ...e, versions })), never);
      showToast(never ? `${what} will stay off ${card.label}.` : `${what} now belongs on ${card.label}. Nothing is sent until you review it.`);
      void checkProfile(open);
      onClose();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<Modal eyebrow="WHAT BELONGS ON A CARD" title={`Add ${what} to a card`} size="sm" {busy} {onClose}>
  {#if !loading && !$profileBook.cards.length}
    <p class="atc-text">Open a card first. Omega remembers it, and you can then choose what belongs on it, also when it is not connected.</p>
  {:else}
    <label class="atc-row">
      <span>Card</span>
      <Select bind:value={cardId} ariaLabel="Card" disabled={busy || loading}>
        {#each $profileBook.cards as c (c.card_id)}
          <option value={c.card_id}>{c.label}{c.connected ? ' (connected)' : ''}</option>
        {/each}
      </Select>
    </label>
    <div class="atc-row"><span>Versions</span><ProfileVersionsSelect bind:value={versions} disabled={busy} /></div>
    {#if others.length}
      <p class="atc-text">This card shares its profile with {others.map((c) => c.label).join(', ')}, so it changes there too.</p>
    {/if}
    <p class="atc-text">Nothing is sent now. You review the changes on the Card page.</p>
  {/if}
  {#if error}<p class="atc-err" role="alert">{error}</p>{/if}
  <svelte:fragment slot="footer">
    {#if onlyGames}
      <Button variant="ghost" size="md" disabled={busy || !card} on:click={() => add(true)}>Never on this card</Button>
    {/if}
    <Button variant="primary" size="md" disabled={busy || !card} on:click={() => add(false)}>Add</Button>
  </svelte:fragment>
</Modal>

<style>
  .atc-row { display: flex; justify-content: space-between; align-items: center; gap: 12px; margin: 0 0 10px; font-size: 13px; }
  .atc-text { margin: 8px 0; font-size: 12.5px; line-height: 1.5; color: var(--text-secondary); }
  .atc-err { margin: 8px 0 0; font-size: 12.5px; color: var(--danger-text); }
</style>
