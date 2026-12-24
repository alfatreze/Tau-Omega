<script lang="ts">
  // What would change on the card for it to hold its profile. Only ticked changes are sent, after this review.
  import { createEventDispatcher, onMount } from 'svelte';
  import { Badge, Button, Modal } from '@ui';
  import { errorMessage } from './backend';
  import { entriesToLeaveOut, tooMuch, type ProfileFiles } from './cardProfile';
  import { reviewProfile } from './cardProfileStore';
  import { plural, size } from './coresFormat';
  import type { CardProfile, ProfileCard, ProfileChange, ProfileGroup, ProfileReview, ProfileWhy } from './generated';
  import SendProgress from './SendProgress.svelte';
  import { queueForCard, sendWaiting, sentSummary, watched } from './sendStore';
  import { refreshOfflineReconcile } from './systemStore';
  import { offlineIntentReconcile } from './tau-api';

  export let card: ProfileCard;
  export let profile: CardProfile;
  export let openCore: (id: string) => unknown = () => {};

  const dispatch = createEventDispatcher<{ close: void; sent: string }>();
  const PAGE = 100;

  const GROUPS: { id: ProfileGroup; title: string; hint: string }[] = [
    { id: 'add', title: 'To add', hint: '' },
    { id: 'newer', title: 'Newer in your library', hint: 'Omega sent an earlier file. It is kept on this computer when it is replaced.' },
    { id: 'changed', title: 'Different on the card', hint: 'Tick one to replace it with the file in your library. The card’s file is kept on this computer first.' },
    { id: 'leaving', title: 'Not in the profile', hint: 'Omega sent these, and they have not changed since. Tick one to remove it. It is kept on this computer first, and saves are not touched.' },
    { id: 'needs_you', title: 'Needs you', hint: '' },
  ];
  const WHY: Record<ProfileWhy, string> = {
    no_system: 'No system is set for this file. Set it in the Library.',
    no_core: 'No core on this card plays it.',
    same_name: 'Another game in this profile has the same file name.',
    unreadable: 'The file can’t be read. Is its drive connected?',
    patched: 'Patched when it is sent. Send it from the game’s page.',
    not_listed: 'The core does not list this type of file.',
    not_ours: 'Omega did not send the file that is on the card.',
  };

  let files: ProfileFiles | null = null;
  let review: ProfileReview | null = null;
  let ticked = new Set<ProfileChange>();
  let shown: Partial<Record<ProfileGroup, number>> = {};
  let busy = true;
  let error = '';

  $: groups = GROUPS.map((g) => ({ ...g, changes: (review?.changes ?? []).filter((c) => c.group === g.id) })).filter((g) => g.changes.length);
  $: chosen = [...ticked];
  $: over = tooMuch(chosen, review?.free_bytes ?? null);
  $: leaveOut = over ? entriesToLeaveOut(chosen, profile.entries.length, over) : [];
  $: toWrite = chosen.reduce((n, c) => n + c.bytes_to_write, 0);

  onMount(() => void look());

  async function look() {
    busy = true;
    error = '';
    try {
      ({ files, review } = await watched((jobId) => reviewProfile(card, profile, jobId)));
      ticked = new Set(review.changes.filter((c) => c.ticked));
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  function tick(changes: ProfileChange[], on: boolean) {
    for (const c of changes) {
      if (on && c.requests.length) ticked.add(c);
      else ticked.delete(c);
    }
    ticked = ticked;
  }

  async function send() {
    busy = true;
    error = '';
    try {
      // Removals first: they make room.
      const inOrder = [...chosen].sort((a, b) => Number(b.group === 'leaving') - Number(a.group === 'leaving'));
      const queued = await queueForCard(
        { card_key: card.path, card_label: card.label, hardware_id: card.hardware_id },
        inOrder.flatMap((c) => c.requests),
      );
      const plan = await offlineIntentReconcile(card.path);
      const report = await sendWaiting({
        card: card.path,
        confirmation: plan.plan_id,
        includeConflicts: false,
        intentIds: queued.map((q) => q.id),
      });
      await refreshOfflineReconcile(card.path);
      dispatch('sent', sentSummary(report));
    } catch (e) {
      error = errorMessage(e);
      void refreshOfflineReconcile(card.path);
    } finally {
      busy = false;
    }
  }
</script>

<Modal eyebrow="REVIEW" title={`What would change on ${card.label}`} size="lg" {busy} on:close={() => dispatch('close')}>
  {#if review && files}
    <p class="cpr-sub">
      {plural(review.in_place, 'game')} already in place, {plural(review.left_alone, 'other file')} left alone.
      {#if review.free_bytes !== null}{size(review.free_bytes)} free on the card.{/if}
    </p>
    {#each files.through as t (t.core.coreId)}
      <p class="cpr-note">
        {plural(t.games, 'game')} for {t.core.name} {t.games === 1 ? 'goes' : 'go'} through its own list, not from here.
        <Button variant="ghost" size="xs" on:click={() => openCore(t.core.coreId)}>Open {t.core.name}</Button>
      </p>
    {/each}
    {#if !groups.length}<p class="cpr-done" role="status">The card has everything in this profile.</p>{/if}

    {#each groups as g (g.id)}
      {@const can = g.changes.filter((c) => c.requests.length)}
      {@const on = can.filter((c) => ticked.has(c)).length}
      <section class="cpr-group" aria-label={g.title} data-testid={`profile-group-${g.id}`}>
        <div class="cpr-head">
          <label>
            {#if can.length}
              <input
                type="checkbox"
                aria-label={`All: ${g.title}`}
                checked={on === can.length}
                indeterminate={on > 0 && on < can.length}
                disabled={busy}
                on:change={(e) => tick(can, e.currentTarget.checked)}
              />
            {/if}
            <strong>{g.title}</strong>
          </label>
          <Badge tone={g.id === 'needs_you' ? 'warn' : 'neutral'} size="sm">{can.length ? `${on} of ${g.changes.length}` : g.changes.length}</Badge>
        </div>
        {#if g.hint}<p class="cpr-hint">{g.hint}</p>{/if}
        <ul>
          {#each g.changes.slice(0, shown[g.id] ?? PAGE) as c}
            <li>
              <label>
                {#if c.requests.length}
                  <input type="checkbox" checked={ticked.has(c)} disabled={busy} on:change={(e) => tick([c], e.currentTarget.checked)} />
                {/if}
                <span>
                  {c.title}
                  <small>
                    {#if c.why}{WHY[c.why]}{/if}
                    {#if c.dest_rel_path}<code>{c.dest_rel_path}</code>{/if}
                    {#if c.files > 1}{c.files} files{/if}
                  </small>
                </span>
              </label>
              {#if c.bytes_to_write || c.bytes_freed}<small>{size(c.bytes_to_write || c.bytes_freed)}</small>{/if}
            </li>
          {/each}
        </ul>
        {#if g.changes.length > (shown[g.id] ?? PAGE)}
          <Button variant="ghost" size="xs" on:click={() => (shown = { ...shown, [g.id]: (shown[g.id] ?? PAGE) + 5 * PAGE })}>
            Show more ({g.changes.length - (shown[g.id] ?? PAGE)} left)
          </Button>
        {/if}
      </section>
    {/each}

    {#if over}
      <div class="cpr-over" role="alert" data-testid="profile-over">
        <p>
          The card is {size(over)} short.
          {#if leaveOut.length}To make it fit, leave out {leaveOut.map((i) => profile.entries[i].title).join(', ')}, from the end of your list.{:else}Untick something, or tick files to remove.{/if}
        </p>
        {#if leaveOut.length}
          <Button variant="secondary" size="sm" disabled={busy} on:click={() => tick(chosen.filter((c) => c.entry !== null && leaveOut.includes(c.entry)), false)}>Leave out for now</Button>
        {/if}
      </div>
    {/if}
  {/if}

  <SendProgress />
  {#if error}<p class="cpr-err" role="alert">{error}</p>{/if}

  <svelte:fragment slot="footer">
    {#if !review && !busy}<Button variant="secondary" size="md" on:click={look}>Try again</Button>{/if}
    <Button variant="primary" size="md" disabled={busy || !chosen.length || over > 0} on:click={send}>
      {busy ? 'Working…' : `Apply ${plural(chosen.length, 'change')}${toWrite ? ` (${size(toWrite)})` : ''}`}
    </Button>
  </svelte:fragment>
</Modal>

<style>
  .cpr-sub, .cpr-hint, .cpr-note { margin: 0 0 10px; font-size: 12.5px; line-height: 1.5; color: var(--text-secondary); }
  .cpr-hint { margin: 4px 0 6px; }
  .cpr-done { margin: 14px 0; font-size: 13.5px; }
  .cpr-group { margin: 0 0 14px; }
  .cpr-head { display: flex; justify-content: space-between; align-items: center; font-size: 13.5px; }
  .cpr-group label { display: flex; gap: 8px; align-items: flex-start; min-width: 0; }
  .cpr-group ul { list-style: none; margin: 6px 0; padding: 0; border: 1px solid var(--border); border-radius: 10px; max-height: 260px; overflow: auto; }
  .cpr-group li { display: flex; justify-content: space-between; gap: 12px; padding: 7px 12px; border-bottom: 1px solid var(--border); font-size: 13px; }
  .cpr-group li:last-child { border: 0; }
  .cpr-group li span { display: grid; gap: 2px; min-width: 0; overflow-wrap: anywhere; }
  .cpr-group small { color: var(--text-muted); font-size: 12px; }
  .cpr-group li > small { white-space: nowrap; }
  .cpr-over { display: flex; gap: 12px; align-items: center; justify-content: space-between; padding: 10px 12px; border: 1px solid var(--warn-border); border-radius: 10px; background: var(--warn-bg); color: var(--warn-text); font-size: 13px; }
  .cpr-over p { margin: 0; }
  .cpr-err { margin: 8px 0 0; font-size: 12.5px; color: var(--danger-text); }
  code { font-size: 11.5px; }
</style>
