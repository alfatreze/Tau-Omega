<script lang="ts">
  import { Badge, Button, Icon, Modal, Select } from '@ui';
  import type { CardLayoutMode } from './generated';
  import { cardConfirmBinding } from './tau-api';
  import {
    cardBindingStore,
    cardTargetInspectStore,
    cardWizardStore,
    closeCardWizard,
    packCatalogStore,
    refreshPackCatalog,
  } from './systemStore';
  import { errorMessage } from './backend';

  export let onConfirmed: (cardPath: string) => void = () => {};

  let hardwareId = 'analogue_pocket';
  let revisionId = '';
  let stackId = '';
  let layoutMode: CardLayoutMode = 'keep_existing';
  let busy = false;
  let error = '';
  let lastInitKey = '';

  $: open = $cardWizardStore.open;
  $: cardPath = $cardWizardStore.cardPath;
  $: detection = $cardWizardStore.detection;
  $: hardwarePacks = $packCatalogStore.filter((p) => p.kind === 'hardware');
  $: stackPacks = $packCatalogStore.filter((p) => p.kind === 'stack');

  $: if (open && cardPath && `${cardPath}:${detection?.binding?.confirmed_at ?? ''}` !== lastInitKey) {
    lastInitKey = `${cardPath}:${detection?.binding?.confirmed_at ?? ''}`;
    error = '';
    const existing = detection?.binding;
    const top = detection?.candidates?.[0];
    hardwareId = existing?.hardware_id ?? top?.hardware_id ?? hardwarePacks[0]?.id ?? 'analogue_pocket';
    const hw = hardwarePacks.find((h) => h.id === hardwareId);
    revisionId = existing?.revision_id ?? hw?.revisions[0]?.id ?? '';
    stackId = existing?.stack_id ?? top?.stack_id ?? hw?.compatible_stacks[0] ?? '';
    layoutMode = existing?.layout_mode ?? 'keep_existing';
  }
  $: if (!open) lastInitKey = '';

  $: selectedHw = hardwarePacks.find((h) => h.id === hardwareId) ?? null;
  $: compatibleStacks = selectedHw
    ? stackPacks.filter((s) => selectedHw.compatible_stacks.includes(s.id))
    : [];
  $: selectedRevision = selectedHw?.revisions.find((r) => r.id === revisionId) ?? null;
  $: stackBlocked = !!selectedRevision && !!stackId && selectedRevision.incompatible_stacks.includes(stackId);

  function onHardwareChange(nextId: string) {
    hardwareId = nextId;
    const hw = hardwarePacks.find((h) => h.id === nextId);
    revisionId = hw?.revisions[0]?.id ?? '';
    stackId = hw?.compatible_stacks[0] ?? '';
  }

  async function confirm() {
    if (!cardPath || !hardwareId || stackBlocked) return;
    busy = true;
    error = '';
    try {
      const inspect = await cardConfirmBinding({
        card: cardPath,
        hardwareId,
        revisionId: revisionId || null,
        stackId: stackId || null,
        layoutMode,
      });
      cardTargetInspectStore.set(inspect);
      cardBindingStore.set({
        card_key: detection?.card_key ?? cardPath,
        card_label: cardPath.split('/').filter(Boolean).pop() ?? cardPath,
        hardware_id: hardwareId,
        revision_id: revisionId || null,
        stack_id: stackId || null,
        layout_mode: layoutMode,
        confirmed_at: Math.floor(Date.now() / 1000),
      });
      await refreshPackCatalog();
      const targetPath = cardPath;
      closeCardWizard();
      onConfirmed(targetPath);
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if open}
  <Modal
    eyebrow="NEW CARD DETECTED"
    title="Identify & confirm card system"
    titleId="wiz-title"
    size="md"
    {busy}
    closeAriaLabel="Cancel card setup wizard"
    on:close={closeCardWizard}
  >
    <p class="wiz-path mono">{cardPath}</p>

    {#if detection?.candidates.length}
      {@const top = detection.candidates[0]}
      <div class="wiz-detect" data-testid="wiz-detect-banner">
        <div class="wiz-detect-head">
          <Icon name="check" size={15} />
          <strong>Auto-detected candidate</strong>
          <Badge tone={top.confidence === 'high' ? 'accent' : 'info'} size="sm">{top.confidence} confidence</Badge>
        </div>
        <p class="wiz-reasons">{top.reasons.join(' · ')}</p>
      </div>
    {:else}
      <div class="wiz-detect empty">
        <div class="wiz-detect-head">
          <Icon name="info" size={15} />
          <strong>No known system markers found yet</strong>
        </div>
        <p class="wiz-reasons">Select the hardware and software stack for this SD card, or prepare blank folder structure safely.</p>
      </div>
    {/if}

    <div class="wiz-fields">
      <label class="wiz-field">
        <span>Hardware device</span>
        <Select value={hardwareId} on:change={(e) => onHardwareChange(e.currentTarget.value)} aria-label="Hardware device">
          {#each hardwarePacks as hw (hw.id)}
            <option value={hw.id}>{hw.name} ({hw.manufacturer_or_repo})</option>
          {/each}
        </Select>
      </label>

      {#if selectedHw?.revisions.length}
        <label class="wiz-field">
          <span>Hardware revision</span>
          <Select bind:value={revisionId} aria-label="Hardware revision">
            {#each selectedHw.revisions as rev (rev.id)}
              <option value={rev.id}>{rev.label} — {rev.visual_cue}</option>
            {/each}
          </Select>
        </label>
      {/if}

      {#if compatibleStacks.length}
        <label class="wiz-field">
          <span>Software stack / loader</span>
          <Select bind:value={stackId} aria-label="Software stack">
            {#each compatibleStacks as st (st.id)}
              <option value={st.id}>{st.name} ({st.manufacturer_or_repo})</option>
            {/each}
          </Select>
        </label>
      {/if}

      <fieldset class="wiz-mode">
        <legend>SD card folders</legend>
        <label>
          <input type="radio" name="wiz-layout" value="keep_existing" bind:group={layoutMode} />
          <span><strong>Keep existing files</strong> (bind card without creating folders)</span>
        </label>
        <label>
          <input type="radio" name="wiz-layout" value="prepared_blank" bind:group={layoutMode} />
          <span><strong>Prepare card folders</strong> (create canonical ROM / loader directories via W1)</span>
        </label>
      </fieldset>
    </div>

    {#if selectedHw?.safety_notices.length}
      {#each selectedHw.safety_notices as note (note.id)}
        <div class="wiz-notice">
          <Icon name="warning" size={14} />
          <div>
            <strong>{note.title}</strong>
            <p>{note.body}</p>
          </div>
        </div>
      {/each}
    {/if}

    {#if stackBlocked}
      <p class="wiz-err" role="alert">Selected software stack is marked unsafe for this hardware revision.</p>
    {/if}
    {#if error}
      <p class="wiz-err" role="alert">{error}</p>
    {/if}

    <svelte:fragment slot="footer">
      <Button variant="ghost" size="sm" disabled={busy} on:click={closeCardWizard}>Cancel</Button>
      <Button variant="primary" size="sm" disabled={busy || stackBlocked} on:click={confirm}>
        {busy ? 'Saving…' : 'Confirm system'}
      </Button>
    </svelte:fragment>
  </Modal>
{/if}

<style>
  .wiz-path { margin: 0; font-size: 12px; color: var(--text-muted); word-break: break-all; }
  .wiz-detect { border: 1px solid var(--accent-soft-border); background: var(--accent-soft-bg); border-radius: 10px; padding: 10px 12px; display: grid; gap: 4px; }
  .wiz-detect.empty { border-color: var(--border); background: var(--bg-elevated); }
  .wiz-detect-head { display: flex; align-items: center; gap: 8px; font-size: 13px; }
  .wiz-reasons { margin: 0; font-size: 12px; color: var(--text-secondary); }
  .wiz-fields { display: grid; gap: 10px; }
  .wiz-field { display: grid; gap: 4px; font-size: 12px; color: var(--text-secondary); }
  .wiz-mode { border: 1px solid var(--border); border-radius: 10px; padding: 10px 12px; display: grid; gap: 6px; margin: 0; }
  .wiz-mode legend { font-size: 12px; color: var(--text-muted); padding: 0 4px; }
  .wiz-mode label { display: flex; align-items: flex-start; gap: 8px; font-size: 12.5px; color: var(--text); cursor: pointer; }
  .wiz-notice { display: flex; align-items: flex-start; gap: 8px; border: 1px solid var(--warn-border); background: var(--warn-bg); color: var(--warn-text); border-radius: 10px; padding: 9px 11px; font-size: 12px; }
  .wiz-notice p { margin: 2px 0 0; }
  .wiz-err { margin: 0; color: var(--danger-text); font-size: 12.5px; }
  .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }
</style>
