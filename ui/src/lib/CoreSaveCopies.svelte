<script lang="ts">
  // Dated copies of a core's saves on this computer: back up, and put chosen saves back after a review (D-043).
  import { Badge, Button, Modal } from '@ui';
  import { errorMessage } from './backend';
  import { plural, size } from './coresFormat';
  import { saveCopiesBackUp, saveCopiesList, saveCopiesPlanRestore, saveCopiesRestore } from './tau-api';
  import type { SaveCopy, SaveRestoreItem, SaveRestorePlan } from './types';

  export let card = '';
  export let coreId = '';
  export let hasSaves = false;
  export let changed: () => void = () => {};

  const SHOWN = 5;
  let copies: SaveCopy[] = [];
  let showAll = false;
  let busy = false;
  let message = '';
  let error = '';
  let reviewing: SaveCopy | null = null;
  let plan: SaveRestorePlan | null = null;
  let chosen = new Set<string>();

  $: void load(coreId);
  $: shown = showAll ? copies : copies.slice(0, SHOWN);
  $: replaces = plan ? plan.items.filter((i) => i.action === 'replace' && chosen.has(i.rel_path)).length : 0;

  const when = (unix: number) => (unix ? new Date(unix * 1000).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' }) : 'unknown date');
  const gameOf = (rel: string) => (rel.split('/').pop() ?? rel).replace(/\.[^.]+$/, '');
  const canPutBack = (i: SaveRestoreItem) => i.action === 'add' || i.action === 'replace';

  function state(i: SaveRestoreItem): { text: string; tone: 'neutral' | 'accent' | 'warn' } {
    if (i.action === 'add') return { text: 'Not on the card', tone: 'accent' };
    if (i.action === 'same') return { text: 'Same on the card', tone: 'neutral' };
    if (i.action === 'cannot') return { text: 'Cannot be put back', tone: 'neutral' };
    return i.card_is_newer ? { text: 'Newer on the card', tone: 'warn' } : { text: 'Different on the card', tone: 'warn' };
  }

  function detail(i: SaveRestoreItem): string {
    if (i.why_not) return i.why_not;
    const parts = [`Copy: ${when(i.saved_modified)}`];
    if (i.action === 'replace') parts.push(`Card: ${when(i.card_modified)}`);
    if (canPutBack(i) && i.shared_with.length) parts.push(`also used by ${plural(i.shared_with.length, 'other core')}`);
    return parts.join(' · ');
  }

  async function load(id: string) {
    if (!id) return;
    try {
      const list = await saveCopiesList(id);
      if (id === coreId) copies = list;
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function backUp() {
    busy = true;
    error = message = '';
    try {
      const { copy, already_backed_up } = await saveCopiesBackUp(card, coreId);
      message = already_backed_up
        ? `Nothing changed since the copy of ${when(copy.created_at)}.`
        : `${plural(copy.files.length, 'save')} copied to this computer.`;
      await load(coreId);
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function review(copy: SaveCopy) {
    busy = true;
    error = message = '';
    reviewing = copy;
    plan = null;
    try {
      plan = await saveCopiesPlanRestore(card, coreId, copy.id);
      // A save that is newer on the card is never picked for the user.
      chosen = new Set(plan.items.filter((i) => canPutBack(i) && !i.card_is_newer).map((i) => i.rel_path));
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  function toggle(rel: string) {
    if (!chosen.delete(rel)) chosen.add(rel);
    chosen = chosen;
  }

  function close() {
    reviewing = plan = null;
    error = '';
  }

  async function putBack() {
    if (!plan || !reviewing || !chosen.size) return;
    busy = true;
    error = '';
    try {
      const done = await saveCopiesRestore(card, coreId, reviewing.id, [...chosen], plan.id);
      const said = `${plural(done.added + done.replaced, 'save')} put back.${done.before ? ' The saves they replaced are in the list below.' : ''}`;
      close();
      if (done.stopped) error = `${done.stopped} ${said}`;
      else message = said;
      await load(coreId);
      changed();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<section class="sc" aria-labelledby="sc-title">
  <div class="sc-top">
    <div>
      <h3 id="sc-title">Copies on this computer</h3>
      <p class="sc-sub">Dated copies of this core’s saves and save states. Making one changes nothing on the card.</p>
    </div>
    <Button variant="secondary" size="sm" disabled={busy || !card || !hasSaves} on:click={backUp}>{busy && !reviewing ? 'Copying…' : 'Back up saves'}</Button>
  </div>
  {#if message}<p class="sc-msg" role="status">{message}</p>{/if}
  {#if error && !reviewing}<p class="sc-err" role="alert">{error}</p>{/if}
  {#if copies.length}
    <ul class="sc-list" aria-label="Copies on this computer">
      {#each shown as c (c.id)}
        <li>
          <span class="sc-what">
            <strong>{when(c.created_at)}</strong>
            <small title={c.folder}>{c.card_label} · {plural(c.files.length, 'save')} · {size(c.total_bytes)}</small>
          </span>
          {#if c.reason === 'before_restore'}<Badge>Replaced by a restore</Badge>{/if}
          <Button variant="ghost" size="sm" disabled={busy || !card} ariaLabel={`Put back saves from ${when(c.created_at)}`} on:click={() => review(c)}>Put back…</Button>
        </li>
      {/each}
    </ul>
    {#if copies.length > SHOWN}
      <Button variant="ghost" size="sm" on:click={() => (showAll = !showAll)}>{showAll ? 'Show fewer' : `Show all ${copies.length}`}</Button>
    {/if}
  {:else}
    <p class="sc-none">No copies yet.</p>
  {/if}
</section>

{#if reviewing}
  <Modal title="Put saves back on the card" size="lg" {busy} closeLabel="Cancel" autofocusClose={true} on:close={close}>
    <p class="sc-sub">Copy of {when(reviewing.created_at)}, from {reviewing.card_label}. Tick the saves to put back.</p>
    {#if error}<p class="sc-err" role="alert">{error}</p>{/if}
    {#if !plan && busy}
      <p class="sc-sub" role="status">Comparing with the card…</p>
    {:else if plan}
      {#if plan.blocked}<p class="sc-msg" role="status">{plan.blocked}</p>{/if}
      <ul class="sc-list" aria-label="Saves in this copy">
        {#each plan.items as i (i.rel_path)}
          {@const s = state(i)}
          <li class:off={!canPutBack(i)}>
            <input type="checkbox" aria-label={`Put back ${gameOf(i.rel_path)}`} checked={chosen.has(i.rel_path)} disabled={busy || !canPutBack(i)} on:change={() => toggle(i.rel_path)} />
            <span class="sc-what">
              <strong title={i.rel_path}>{gameOf(i.rel_path)}</strong>
              <small>{detail(i)}</small>
            </span>
            <Badge tone={s.tone}>{s.text}</Badge>
          </li>
        {/each}
      </ul>
      {#if replaces}<p class="sc-sub">{plural(replaces, 'save')} on the card will be replaced. What is there now is copied to this computer first, so you can go back.</p>{/if}
    {/if}
    <svelte:fragment slot="footer">
      {#if plan && !plan.blocked}
        <!-- Replacing a save is the user's call, so the button is only highlighted when nothing is lost. -->
        <Button variant={replaces ? 'secondary' : 'primary'} size="md" disabled={busy || !chosen.size} on:click={putBack}>
          {busy ? 'Putting back…' : replaces ? `Put back ${chosen.size}, replacing ${replaces}` : `Put back ${plural(chosen.size, 'save')}`}
        </Button>
      {/if}
    </svelte:fragment>
  </Modal>
{/if}

<style>
  .sc{display:grid;gap:10px;padding-top:18px;border-top:1px solid var(--border-subtle);justify-items:start}
  .sc-top{display:flex;align-items:start;justify-content:space-between;gap:16px;width:100%}
  h3{margin:0 0 2px;font-size:15px}
  .sc-sub{margin:0;font-size:12px;color:var(--text-muted);line-height:1.5}
  .sc-none{margin:0;font-size:12.5px;color:var(--text-muted)}
  .sc-msg,.sc-err{margin:0;padding:8px 12px;border-radius:9px;background:var(--bg-subtle);border:1px solid var(--border);font-size:12.5px;color:var(--accent-soft-text);width:100%;box-sizing:border-box}
  .sc-err{color:var(--danger-text)}
  .sc-list{list-style:none;margin:0;padding:0;border:1px solid var(--border-subtle);border-radius:10px;background:var(--bg-card);width:100%}
  .sc-list li{display:flex;align-items:center;gap:10px;padding:9px 12px;border-bottom:1px solid var(--bg-hover);font-size:12.5px}
  .sc-list li:last-child{border:0}
  .sc-list li.off{color:var(--text-muted)}
  .sc-what{flex:1;min-width:0;display:grid;gap:2px}
  .sc-what strong{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .sc-what small{color:var(--text-muted);font-size:11.5px}
</style>
