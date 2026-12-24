<script lang="ts">
  // Sending a plugin's library to the open card (D-039): choose, review the plan, confirm. The card's own games stay.
  import { Button, Modal, ToggleSwitch } from '@ui';
  import { errorMessage } from './backend';
  import { plural, size } from './format';
  import type { PublishOptions, PublishPlan } from './generated';
  import { get } from 'svelte/store';
  import { conversionsOf, pluginSettings, providersOf } from './pluginSettingsStore';
  import { PLUGINS } from './pluginMatch';
  import { pluginPublishExecute, pluginPublishPlan } from './tau-api';
  import { showToast } from './toastStore';

  export let card = '';
  export let pluginId: string;
  export let onClose: () => void;
  export let onSent: () => void;

  const plugin = PLUGINS.find((p) => p.id === pluginId);
  let options: PublishOptions = {
    conversions: conversionsOf(get(pluginSettings), pluginId),
    providers: providersOf(get(pluginSettings), pluginId),
    covers: true,
    replace_covers: false,
    replace_controls: false,
    replace_unreadable: false,
  };
  let plan: PublishPlan | null = null;
  let planning = true;
  let sending = false;
  let error = '';
  let request = 0;

  async function review(o: PublishOptions) {
    const mine = ++request;
    planning = true;
    plan = null;
    error = '';
    try {
      const next = await pluginPublishPlan(pluginId, card, o);
      if (mine === request) plan = next;
    } catch (e) {
      if (mine === request) error = errorMessage(e);
    } finally {
      if (mine === request) planning = false;
    }
  }

  $: void review(options);

  async function send() {
    if (!plan) return;
    sending = true;
    error = '';
    try {
      const report = await pluginPublishExecute(pluginId, card, options, plan.plan_id);
      showToast(`${plugin?.library?.title ?? ''} library sent: ${plural(report.files_copied, 'file')} copied${report.backup_dir ? ', the old library backed up' : ''}.`);
      onSent();
    } catch (e) {
      const message = errorMessage(e);
      await review(options);
      error = message;
    } finally {
      sending = false;
    }
  }

  $: nothing = !!plan && !plan.files.length && !plan.writes_library;
  $: canSend = !!plan && !planning && !sending && !nothing && !plan.blockers.length;
</script>

<Modal eyebrow={(plugin?.name ?? '').toUpperCase()} title="Send games to this card" busy={sending} closeLabel="Cancel" on:close={onClose}>
  <div class="send" data-testid="plugin-send">
    <div class="send-option">
      <span>Add cover pictures</span>
      <ToggleSwitch label="Add cover pictures" checked={options.covers} disabled={sending} on:click={() => (options = { ...options, covers: !options.covers })} />
    </div>
    {#if options.covers}
      <div class="send-option">
        <span>Replace existing covers on card</span>
        <ToggleSwitch
          label="Replace existing covers on card"
          checked={options.replace_covers}
          disabled={sending}
          on:click={() => (options = { ...options, replace_covers: !options.replace_covers })}
        />
      </div>
    {/if}
    {#if plugin?.library?.controls_schema}
      <div class="send-option">
        <span>Replace controls on the card with Omega's<br /><small>Games without controls always get them. This also changes the ones already there, except your own.</small></span>
        <ToggleSwitch
          label="Replace controls on the card with Omega's"
          checked={options.replace_controls}
          disabled={sending}
          on:click={() => (options = { ...options, replace_controls: !options.replace_controls })}
        />
      </div>
    {/if}
    {#if plan?.unreadable || options.replace_unreadable}
      <div class="send-option">
        <span>Replace the library Omega cannot read (it is backed up first)</span>
        <ToggleSwitch label="Replace the unreadable library" checked={options.replace_unreadable} disabled={sending} on:click={() => (options = { ...options, replace_unreadable: !options.replace_unreadable })} />
      </div>
    {/if}

    {#if error}<p class="send-block" role="alert">{error}</p>{/if}
    {#if planning}
      <p class="send-note" role="status">Checking your files and the card…</p>
    {:else if plan}
      {#each plan.blockers as blocker}<p class="send-block" role="alert">{blocker}</p>{/each}
      {#if nothing}
        <p class="send-note" role="status">The card is already up to date.</p>
      {:else}
        <ul class="send-sum">
          <li>{plural(plan.games_added, 'new game')}, {plan.games_updated} updated</li>
          <li>{plural(plan.files.length, 'file')} to copy ({size(plan.bytes_to_write)})</li>
          <li>{plural(plan.covers_added, 'new cover')}</li>
          {#if plan.controls_count > 0}
            <li>{plural(plan.controls_count, 'game')} with its own controls{plan.controls_replaced ? `, ${plan.controls_replaced} replaced on the card` : ''}</li>
          {/if}
        </ul>
        <p class="send-note">Games already on the card stay. Controls you changed on the Pocket itself and system files are not touched.</p>
        {#if plan.files.length}
          <ul class="send-files" aria-label="Files to copy">
            {#each plan.files.slice(0, 50) as file (file.rel_path)}
              <li><span>{file.rel_path}</span><small>{size(file.bytes)}{file.copy_only ? ', copy only' : ''}</small></li>
            {/each}
          </ul>
          {#if plan.files.length > 50}<p class="send-note">…and {(plan.files.length - 50).toLocaleString()} more.</p>{/if}
        {/if}
      {/if}
      {#each plan.notes as note}<p class="send-note">{note}</p>{/each}
    {/if}
  </div>
  <svelte:fragment slot="footer">
    <Button variant="primary" disabled={!canSend} on:click={send}>{sending ? 'Sending…' : 'Send to card'}</Button>
  </svelte:fragment>
</Modal>

<style>
  .send {
    display: flex;
    flex-direction: column;
    gap: 10px;
    font-size: 13px;
  }
  .send-option {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .send-option small {
    color: var(--text-muted);
    font-size: 12px;
  }
  .send-note,
  .send-block {
    margin: 0;
  }
  .send-note {
    color: var(--text-secondary);
  }
  .send-block {
    background: var(--warn-bg);
    color: var(--warn-text);
    border-radius: 8px;
    padding: 8px 12px;
  }
  .send-sum {
    margin: 0;
    padding-left: 18px;
  }
  .send-files {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 200px;
    overflow: auto;
  }
  .send-files li {
    display: flex;
    justify-content: space-between;
    gap: 10px;
    padding: 3px 0;
  }
  .send-files span {
    overflow-wrap: anywhere;
  }
  .send-files small {
    color: var(--text-muted);
    white-space: nowrap;
  }
</style>
