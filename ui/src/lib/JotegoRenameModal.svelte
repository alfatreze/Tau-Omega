<script lang="ts">
  // Review-and-apply for clean Jotego names on the card: lists what would change in Platforms/jt*.json,
  // what is kept, and applies (with a backup) or restores the original files.
  import { onMount } from 'svelte';
  import { Badge, Button, Icon, Modal } from '@ui';
  import { errorMessage } from './backend';
  import { jotegoRenameExecute, jotegoRenamePlan, jotegoRenameRestore } from './tau-api';
  import type { JotegoPlatformEntry, JotegoRenamePlan, JotegoRenameReport } from './types';

  /** The open card's root. */
  export let card = '';
  /** Called after a rename or a restore changed the card, so the caller refreshes its cores and drift. */
  export let onApplied: () => void = () => {};
  export let onClose: () => void = () => {};

  let plan: JotegoRenamePlan | null = null;
  let loading = true;
  let error = '';
  let busy = false;
  let applied: JotegoRenameReport | null = null;
  let restored: JotegoRenameReport | null = null;
  let confirmRestore = false;

  const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
  const detail = (e: JotegoPlatformEntry) => [e.target_manufacturer, e.target_year ?? ''].filter(Boolean).join(' · ');

  async function load() {
    loading = true; error = '';
    try { plan = await jotegoRenamePlan(card); }
    catch (e) { error = errorMessage(e); plan = null; }
    finally { loading = false; }
  }

  async function apply() {
    if (!plan || busy) return;
    busy = true; error = ''; restored = null;
    try {
      applied = await jotegoRenameExecute(card, plan.token);
      onApplied();
      await load();
    } catch (e) { error = errorMessage(e); }
    finally { busy = false; }
  }

  async function restore() {
    if (busy) return;
    busy = true; error = ''; confirmRestore = false;
    try {
      restored = await jotegoRenameRestore(card);
      applied = null;
      onApplied();
      await load();
    } catch (e) { error = errorMessage(e); }
    finally { busy = false; }
  }

  $: toUpdate = plan?.to_update ?? [];
  $: customized = plan?.skipped_customized ?? [];
  $: unmapped = plan?.skipped_unmapped ?? [];
  $: notes = [
    ...(plan?.external_manager_detected ? [`${plan.external_manager_detected} manages this card’s platform files. Tau Omega will not re-apply names automatically while it is detected, and it may reset them again after its next update.`] : []),
    ...(plan?.warnings ?? []),
  ];
  $: canRestore = !!restored || !!applied || (plan?.already_clean ?? 0) > 0;

  onMount(() => { void load(); });
</script>

<Modal eyebrow="SD CARD" title="Clean Jotego names" titleId="jt-title" size="lg" className="jt-modal" busy={busy} {onClose}>
  <div class="jt-body">
    <p class="jt-lede">
      Jotego’s cores ship with raw slugs like <code>jtbiocom</code> as their platform name. This review replaces them with the game’s real name, so the Pocket menu reads
      “Bionic Commando”, not the slug. Only the display details in <code>Platforms/jt*.json</code> change; <code>Cores/</code> is never touched.
      Original files are backed up before anything is written, and the Pocket’s platform cache (<code>System/platforms_cache.bin</code>) is cleared so the new names show right away.
    </p>

    {#if loading && !plan}
      <div class="jt-state" role="status" aria-busy="true" data-testid="jt-loading"><span class="jt-spin" aria-hidden="true"></span><span>Reading the platform files on the card…</span></div>
    {/if}

    {#if error}<p class="jt-err" role="alert" data-testid="jt-error">{error}</p>{/if}

    {#if notes.length}
      <div class="jt-warn" role="status" data-testid="jt-warning">
        <strong><Icon name="warning" size={14} /> Check before you continue</strong>
        <ul>{#each notes as n}<li>{n}</li>{/each}</ul>
      </div>
    {/if}

    {#if applied}
      <div class="jt-ok" role="status" data-testid="jt-success">
        <strong><Icon name="check" size={14} /> Renamed {plural(applied.updated, 'platform')}</strong>
        <p>
          {plural(applied.caches_cleared, 'platform cache', 'platform caches')} cleared{applied.skipped ? `, ${applied.skipped} kept as they were` : ''}.
          Originals saved in <code>{applied.backup_dir}</code>. You can put them back any time with Restore originals.
        </p>
      </div>
    {/if}
    {#if restored}
      <div class="jt-ok" role="status" data-testid="jt-restored">
        <strong><Icon name="check" size={14} /> Restored {plural(restored.updated, 'platform')} to their original names</strong>
        <p>{plural(restored.caches_cleared, 'platform cache', 'platform caches')} cleared so the Pocket picks the originals up again.</p>
      </div>
    {/if}

    {#if plan}
      <section aria-labelledby="jt-upd-title" class="jt-sec">
        <h3 id="jt-upd-title">To rename <Badge size="sm">{toUpdate.length}</Badge></h3>
        {#if toUpdate.length}
          <ul class="jt-rows" data-testid="jt-to-update">
            {#each toUpdate as e (e.slug)}
              <li class="jt-row" data-slug={e.slug}>
                <code class="jt-slug">{e.slug}</code>
                <span class="jt-from">{e.current_name}</span>
                <Icon name="arrow-right" size={14} />
                <span class="jt-to"><strong>{e.target_name}</strong>{#if detail(e)}<small>{detail(e)}</small>{/if}</span>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="jt-none">Nothing to rename. Every Jotego platform on this card already has a clean or custom name.</p>
        {/if}
      </section>

      {#if plan.already_clean || customized.length || unmapped.length}
        <section aria-label="Kept as they are" class="jt-sec">
          <h3>Kept as they are</h3>
          <p class="jt-kept" data-testid="jt-already-clean">{plural(plan.already_clean, 'platform')} already {plan.already_clean === 1 ? 'has' : 'have'} a clean name.</p>
          {#if customized.length}
            <details class="jt-det" open>
              <summary>{plural(customized.length, 'custom name')} preserved</summary>
              <ul class="jt-rows" data-testid="jt-customized">
                {#each customized as e (e.slug)}
                  <li class="jt-row" data-slug={e.slug}>
                    <code class="jt-slug">{e.slug}</code>
                    <span class="jt-to"><strong>{e.current_name}</strong></span>
                    <small class="jt-why">{e.reason}</small>
                  </li>
                {/each}
              </ul>
            </details>
          {/if}
          {#if unmapped.length}
            <details class="jt-det">
              <summary>{plural(unmapped.length, 'platform')} with no known clean name</summary>
              <ul class="jt-rows" data-testid="jt-unmapped">
                {#each unmapped as e (e.slug)}
                  <li class="jt-row"><code class="jt-slug">{e.slug}</code><small class="jt-why">{e.reason || 'No clean name is known for this slug yet.'}</small></li>
                {/each}
              </ul>
            </details>
          {/if}
        </section>
      {/if}

      {#if plan.caches_to_clear.length}
        <p class="jt-cache" data-testid="jt-cache"><Icon name="sd-card" size={14} /> Cache cleared after writing: {plan.caches_to_clear.map((c) => c).join(', ')}</p>
      {/if}
    {/if}

    {#if confirmRestore}
      <div class="jt-confirm" role="alertdialog" aria-label="Confirm restore" data-testid="jt-confirm-restore">
        <p>Put the original names back from the backup? Names you changed yourself since then will be overwritten by the backed-up copies.</p>
        <div class="jt-confirm-btns">
          <Button variant="primary" size="sm" disabled={busy} on:click={restore}>Yes, restore</Button>
          <Button variant="ghost" size="sm" on:click={() => (confirmRestore = false)}>Keep clean names</Button>
        </div>
      </div>
    {/if}
  </div>

  <svelte:fragment slot="footer">
    <div class="jt-foot">
      <div>
        {#if canRestore && !confirmRestore}
          <Button variant="ghost" size="sm" disabled={busy || loading} on:click={() => (confirmRestore = true)}><Icon name="arrow-clockwise" size={14} /> Restore originals</Button>
        {/if}
      </div>
      <div class="jt-foot-r">
        <Button variant="secondary" size="sm" disabled={busy} on:click={onClose}>{applied || restored ? 'Done' : 'Cancel'}</Button>
        <Button variant="primary" size="sm" disabled={busy || loading || !plan || toUpdate.length === 0} on:click={apply}>
          <Icon name="check" size={14} /> {busy ? 'Working…' : `Rename ${plural(toUpdate.length, 'platform')}`}
        </Button>
      </div>
    </div>
  </svelte:fragment>
</Modal>

<style>
  .jt-body { display: grid; gap: 14px; }
  .jt-lede { margin: 0; font-size: 13px; line-height: 1.6; color: var(--text-muted); }
  .jt-sec h3 { margin: 0 0 8px; font-size: 13px; color: var(--text-strong); display: flex; align-items: center; gap: 8px; }
  .jt-rows { list-style: none; margin: 0; padding: 0; display: grid; gap: 4px; max-height: 260px; overflow: auto; }
  .jt-row { display: flex; align-items: center; gap: 10px; padding: 7px 10px; border: 1px solid var(--border); border-radius: 8px; font-size: 13px; }
  .jt-slug { min-width: 96px; color: var(--text-muted); }
  .jt-from { color: var(--text-muted); text-decoration: line-through; }
  .jt-to { display: flex; align-items: baseline; gap: 8px; }
  .jt-to small, .jt-why { color: var(--text-muted); font-size: 12px; }
  .jt-why { margin-left: auto; text-align: right; }
  .jt-none, .jt-kept { margin: 0; font-size: 13px; color: var(--text-muted); }
  .jt-det { margin-top: 8px; font-size: 13px; }
  .jt-det summary { cursor: pointer; margin-bottom: 6px; color: var(--text-strong); }
  .jt-cache { margin: 0; display: flex; align-items: center; gap: 6px; font-size: 12.5px; color: var(--text-muted); }
  .jt-state { display: flex; align-items: center; gap: 10px; padding: 18px 4px; color: var(--text-muted); font-size: 13px; }
  .jt-spin { width: 14px; height: 14px; border: 2px solid var(--border); border-top-color: var(--accent); border-radius: 50%; animation: jt-spin 0.8s linear infinite; }
  @keyframes jt-spin { to { transform: rotate(360deg); } }
  .jt-err { margin: 0; padding: 10px 14px; border: 1px solid var(--danger-border); background: var(--danger-bg); color: var(--danger-text); border-radius: 10px; font-size: 12.5px; }
  .jt-warn, .jt-ok, .jt-confirm { padding: 10px 14px; border-radius: 10px; font-size: 12.5px; line-height: 1.55; }
  .jt-warn { border: 1px solid var(--warn-border); background: var(--warn-bg); color: var(--warn-text); }
  .jt-warn ul { margin: 6px 0 0; padding-left: 18px; }
  .jt-ok, .jt-confirm { border: 1px solid var(--border); background: var(--surface-2, var(--surface)); color: var(--text); }
  .jt-ok p, .jt-confirm p { margin: 4px 0 0; }
  .jt-confirm-btns { display: flex; gap: 8px; margin-top: 8px; }
  .jt-foot { display: flex; justify-content: space-between; align-items: center; gap: 10px; width: 100%; }
  .jt-foot-r { display: flex; gap: 8px; }
</style>
