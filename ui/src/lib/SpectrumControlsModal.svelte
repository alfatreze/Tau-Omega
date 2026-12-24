<script lang="ts">
  // Per-game SpectrumDeck v1.2 (CTL1) control mapper: schemes, Menu Layer, Start Macro, and 8-way Quick Wheel.
  import { Badge, Button, Icon, Input, Modal, Select, Tabs } from '@ui';
  import type { TabItem } from '@ui';
  import {
    BIND_BEHAVIORS,
    BIND_KINDS,
    KEMPSTON_INPUTS,
    LAYER_BUTTONS,
    POCKET_BUTTONS,
    PRESETS,
    RADIAL_DIRECTIONS,
    SHIFT_CAPS,
    SHIFT_SYM,
    ZX_KEYS,
    cloneControls,
    defaultLayerBinds,
    makePresetControls,
    makePresetScheme,
    parseControls,
    utf8ByteLen,
    validateControls,
  } from './spectrumControls';
  import type { BindBehavior, BindKind, ControlBind, GameControls, PresetId } from './spectrumControls';

  export let gameTitle: string;
  export let savedJson: string | null = null;
  export let cardJson: string | null = null;
  /** The controls that come with Omega for this game, if any. */
  export let knownJson: string | null = null;
  export let busy = false;
  export let error = '';
  export let onSave: (controlsJson: string | null) => Promise<void>;
  export let onClose: () => void;

  type SectionTab = 'buttons' | 'layer' | 'macro' | 'radial';
  let activeTab: SectionTab = 'buttons';
  let activeScheme = 0;

  const initialSource = parseControls(savedJson)
    ? 'omega'
    : parseControls(cardJson)
      ? 'card'
      : parseControls(knownJson)
        ? 'known'
        : 'default';

  let draft: GameControls = cloneControls(
    parseControls(savedJson) ?? parseControls(cardJson) ?? parseControls(knownJson) ?? makePresetControls('kempston'),
  );
  activeScheme = Math.min(draft.defaultScheme, Math.max(0, draft.schemes.length - 1));

  // Pad radial list to 8 editable compass rows in UI; backend canonicalizer trims trailing empty slots.
  function paddedRadial() {
    return Array.from({ length: 8 }, (_, i) => ({
      label: draft.radial[i]?.label ?? '',
      bind: draft.radial[i]?.bind ?? { kind: 'none' as BindKind, behavior: 'hold' as BindBehavior, code: 0, flags: 0 },
    }));
  }

  let radialRows = paddedRadial();

  function syncRadial(nextRows: typeof radialRows) {
    radialRows = nextRows;
    draft = { ...draft, radial: nextRows.map((r) => ({ label: r.label, bind: { ...r.bind } })) };
  }

  $: known = parseControls(knownJson);
  $: isKnown = !!known && JSON.stringify(draft) === JSON.stringify(cloneControls(known));
  function useKnown() {
    if (!known) return;
    draft = cloneControls(known);
    activeScheme = Math.min(draft.defaultScheme, Math.max(0, draft.schemes.length - 1));
    radialRows = paddedRadial();
  }

  function applyPreset(id: PresetId) {
    const scheme = makePresetScheme(id);
    const schemes = draft.schemes.map((s, idx) => (idx === activeScheme ? scheme : s));
    draft = { ...draft, schemes };
  }

  function addSecondScheme() {
    if (draft.schemes.length >= 2) return;
    const alt = makePresetScheme(draft.schemes[0]?.name === 'QAOP+Spc' ? 'kempston' : 'qaop_space');
    draft = { ...draft, schemes: [...draft.schemes, alt] };
    activeScheme = 1;
  }

  function removeSecondScheme() {
    if (draft.schemes.length <= 1) return;
    draft = {
      ...draft,
      defaultScheme: 0,
      schemes: [draft.schemes[0]],
    };
    activeScheme = 0;
  }

  function patchBind(bind: ControlBind, patch: Partial<ControlBind>): ControlBind {
    const next: ControlBind = { ...bind, ...patch };
    if (patch.kind && patch.kind !== bind.kind) {
      if (patch.kind === 'zx') {
        next.code = bind.kind === 'zx' ? bind.code : 35; // SPACE
        next.flags = 0;
      } else if (patch.kind === 'kempston') {
        next.code = 4; // Fire 1
        next.flags = 0;
      } else {
        next.code = 0;
        next.flags = 0;
      }
      if (patch.kind === 'none') {
        next.behavior = 'hold';
      }
    }
    return next;
  }

  function updateSchemeName(name: string) {
    const schemes = draft.schemes.map((s, idx) => (idx === activeScheme ? { ...s, name } : s));
    draft = { ...draft, schemes };
  }

  function updateSchemeBind(buttonIdx: number, patch: Partial<ControlBind>) {
    const schemes = draft.schemes.map((s, idx) => {
      if (idx !== activeScheme) return s;
      const bindings = s.bindings.map((b, bi) => (bi === buttonIdx ? patchBind(b, patch) : b));
      return { ...s, bindings };
    });
    draft = { ...draft, schemes };
  }

  function updateLayerBind(layerIdx: number, patch: Partial<ControlBind>) {
    const layerBinds = draft.layerBinds.map((b, idx) => (idx === layerIdx ? patchBind(b, patch) : b));
    draft = { ...draft, layerBinds };
  }

  function resetLayerDefaults() {
    draft = { ...draft, layerBinds: defaultLayerBinds() };
  }

  function addMacroStep() {
    if (draft.macro.length >= 4) return;
    draft = {
      ...draft,
      macro: [...draft.macro, { code: 15, flags: 0, holdMs: 100, gapMs: 80 }],
    };
  }

  function updateMacroStep(idx: number, patch: Partial<GameControls['macro'][number]>) {
    const macro = draft.macro.map((m, mi) => (mi === idx ? { ...m, ...patch } : m));
    draft = { ...draft, macro };
  }

  function removeMacroStep(idx: number) {
    draft = { ...draft, macro: draft.macro.filter((_, mi) => mi !== idx) };
  }

  function updateRadial(idx: number, label: string | null, bindPatch: Partial<ControlBind> | null) {
    const next = radialRows.map((r, ri) => {
      if (ri !== idx) return r;
      return {
        label: label ?? r.label,
        bind: bindPatch ? patchBind(r.bind, bindPatch) : r.bind,
      };
    });
    syncRadial(next);
  }

  async function save() {
    if (validationError || busy) return;
    await onSave(JSON.stringify(draft));
  }

  async function clearOverride() {
    if (busy) return;
    await onSave(null);
  }

  $: currentScheme = draft.schemes[activeScheme] ?? draft.schemes[0];
  $: nameBytes = utf8ByteLen(currentScheme?.name.trim() ?? '');
  $: validationError = validateControls(draft);
  $: tabs = [
    { id: 'buttons', label: 'Buttons', count: draft.schemes.length },
    { id: 'layer', label: 'Menu Layer' },
    { id: 'macro', label: 'Start Macro', count: draft.macro.length || null },
    {
      id: 'radial',
      label: 'Quick Wheel',
      count: radialRows.filter((r) => r.bind.kind !== 'none' || r.label.trim().length > 0).length || null,
    },
  ] satisfies TabItem[];
</script>

<Modal
  size="xl"
  eyebrow="SPECTRUMDECK"
  title={`Controls — ${gameTitle}`}
  {busy}
  closeLabel="Cancel"
  on:close={onClose}
>
  <div class="ctl" data-testid="spectrum-controls-modal">
    <div class="ctl-banner">
      <div class="ctl-banner-text">
        {#if initialSource === 'omega'}
          <Badge tone="accent">Your own</Badge>
          <span>They go to the card the next time you send games.</span>
        {:else if initialSource === 'card'}
          <Badge tone="info">From the card</Badge>
          <span>These are on the card now. Save them to make them your own.</span>
        {:else if initialSource === 'known'}
          <Badge tone="info">Come with Omega</Badge>
          <span>Omega knows this game. These go to the card unless you change them.</span>
        {:else}
          <Badge>None yet</Badge>
          <span>This starts from Kempston joystick controls. Save to use them for this game.</span>
        {/if}
      </div>
      {#if known && !isKnown}
        <Button variant="secondary" size="xs" disabled={busy} on:click={useKnown}>Use Omega's controls for this game</Button>
      {/if}
    </div>

    <div class="ctl-presets">
      <span class="ctl-label">Apply preset to {draft.schemes.length > 1 ? `Scheme ${activeScheme + 1}` : 'scheme'}:</span>
      <div class="ctl-preset-btns">
        {#each PRESETS as preset (preset.id)}
          <Button variant="secondary" size="xs" disabled={busy} on:click={() => applyPreset(preset.id)}>
            {preset.label}
          </Button>
        {/each}
      </div>
    </div>

    <Tabs
      items={tabs}
      value={activeTab}
      ariaLabel="Control mapping sections"
      idPrefix="ctl-sec"
      on:change={(e) => (activeTab = e.detail as SectionTab)}
    />

    {#if activeTab === 'buttons'}
      <div class="ctl-scheme-bar">
        <div class="ctl-scheme-tabs">
          {#each draft.schemes as s, si (si)}
            <Button
              variant={activeScheme === si ? 'primary' : 'secondary'}
              size="xs"
              disabled={busy}
              on:click={() => (activeScheme = si)}
            >
              {`Scheme ${si + 1}: ${s.name.trim() || 'Unnamed'}`}
              {#if draft.defaultScheme === si}
                <Badge tone="accent">Default</Badge>
              {/if}
            </Button>
          {/each}
          {#if draft.schemes.length < 2}
            <Button variant="ghost" size="xs" disabled={busy} on:click={addSecondScheme}>
              <Icon name="plus" size={13} /> Add 2nd scheme
            </Button>
          {:else if activeScheme === 1}
            <Button variant="ghost" size="xs" disabled={busy} on:click={removeSecondScheme}>
              <Icon name="trash" size={13} /> Remove 2nd scheme
            </Button>
          {/if}
        </div>

        <div class="ctl-scheme-meta">
          <label class="ctl-field">
            <span>Scheme name <small>({nameBytes} of 11)</small></span>
            <Input
              size="xs"
              maxlength={11}
              value={currentScheme.name}
              placeholder="e.g. Kempston"
              disabled={busy}
              on:input={(e) => updateSchemeName(e.currentTarget.value)}
            />
          </label>
          {#if draft.schemes.length > 1 && draft.defaultScheme !== activeScheme}
            <Button
              variant="secondary"
              size="xs"
              disabled={busy}
              on:click={() => (draft = { ...draft, defaultScheme: activeScheme })}
            >
              Make default on boot
            </Button>
          {/if}
        </div>
      </div>

      <div class="ctl-grid" role="group" aria-label="Pocket button mappings">
        {#each currentScheme.bindings as bind, bi (bi)}
          <div class="ctl-row">
            <span class="ctl-btn-name">{POCKET_BUTTONS[bi]}</span>
            <Select
              size="xs"
              ariaLabel={`${POCKET_BUTTONS[bi]} kind`}
              value={bind.kind}
              disabled={busy}
              on:change={(e) => updateSchemeBind(bi, { kind: e.currentTarget.value as BindKind })}
            >
              {#each BIND_KINDS as k}<option value={k.value}>{k.label}</option>{/each}
            </Select>

            {#if bind.kind === 'zx'}
              <Select
                size="xs"
                ariaLabel={`${POCKET_BUTTONS[bi]} ZX key`}
                value={bind.code}
                disabled={busy}
                on:change={(e) => updateSchemeBind(bi, { code: Number(e.currentTarget.value) })}
              >
                {#each ZX_KEYS as k}<option value={k.code}>{k.label}</option>{/each}
              </Select>
            {:else if bind.kind === 'kempston'}
              <Select
                size="xs"
                ariaLabel={`${POCKET_BUTTONS[bi]} Kempston input`}
                value={bind.code}
                disabled={busy}
                on:change={(e) => updateSchemeBind(bi, { code: Number(e.currentTarget.value) })}
              >
                {#each KEMPSTON_INPUTS as k}<option value={k.code}>{k.label}</option>{/each}
              </Select>
            {:else}
              <span class="ctl-muted">—</span>
            {/if}

            {#if bind.kind !== 'none'}
              <Select
                size="xs"
                ariaLabel={`${POCKET_BUTTONS[bi]} behavior`}
                value={bind.behavior}
                disabled={busy}
                on:change={(e) => updateSchemeBind(bi, { behavior: e.currentTarget.value as BindBehavior })}
              >
                {#each BIND_BEHAVIORS as b}<option value={b.value}>{b.label}</option>{/each}
              </Select>
            {:else}
              <span class="ctl-muted">—</span>
            {/if}

            {#if bind.kind === 'zx'}
              <div class="ctl-shifts">
                <label>
                  <input
                    type="checkbox"
                    checked={(bind.flags & SHIFT_CAPS) !== 0}
                    disabled={busy}
                    on:change={(e) =>
                      updateSchemeBind(bi, {
                        flags: e.currentTarget.checked ? bind.flags | SHIFT_CAPS : bind.flags & ~SHIFT_CAPS,
                      })}
                  />
                  CAPS
                </label>
                <label>
                  <input
                    type="checkbox"
                    checked={(bind.flags & SHIFT_SYM) !== 0}
                    disabled={busy}
                    on:change={(e) =>
                      updateSchemeBind(bi, {
                        flags: e.currentTarget.checked ? bind.flags | SHIFT_SYM : bind.flags & ~SHIFT_SYM,
                      })}
                  />
                  SYM
                </label>
              </div>
            {:else}
              <span class="ctl-muted"></span>
            {/if}
          </div>
        {/each}
      </div>
      <p class="ctl-hint">In SpectrumDeck, leaving <strong>L</strong> as None defaults to Quick Wheel, and leaving <strong>R</strong> as None defaults to Space.</p>
    {:else if activeTab === 'layer'}
      <div class="ctl-subhead">
        <p class="ctl-hint">Overrides for A, B, X, Y while a button bound to <strong>Menu Layer</strong> is held.</p>
        <Button variant="ghost" size="xs" disabled={busy} on:click={resetLayerDefaults}>
          <Icon name="arrow-clockwise" size={13} /> Reset defaults (1 / 2 / 0 / ENTER)
        </Button>
      </div>
      <div class="ctl-grid" role="group" aria-label="Menu Layer overrides">
        {#each draft.layerBinds as bind, li (li)}
          <div class="ctl-row">
            <span class="ctl-btn-name">{LAYER_BUTTONS[li]}</span>
            <Select
              size="xs"
              ariaLabel={`Menu Layer ${LAYER_BUTTONS[li]} kind`}
              value={bind.kind}
              disabled={busy}
              on:change={(e) => updateLayerBind(li, { kind: e.currentTarget.value as BindKind })}
            >
              {#each BIND_KINDS as k}<option value={k.value}>{k.label}</option>{/each}
            </Select>
            {#if bind.kind === 'zx'}
              <Select
                size="xs"
                ariaLabel={`Menu Layer ${LAYER_BUTTONS[li]} ZX key`}
                value={bind.code}
                disabled={busy}
                on:change={(e) => updateLayerBind(li, { code: Number(e.currentTarget.value) })}
              >
                {#each ZX_KEYS as k}<option value={k.code}>{k.label}</option>{/each}
              </Select>
            {:else if bind.kind === 'kempston'}
              <Select
                size="xs"
                ariaLabel={`Menu Layer ${LAYER_BUTTONS[li]} Kempston input`}
                value={bind.code}
                disabled={busy}
                on:change={(e) => updateLayerBind(li, { code: Number(e.currentTarget.value) })}
              >
                {#each KEMPSTON_INPUTS as k}<option value={k.code}>{k.label}</option>{/each}
              </Select>
            {:else}
              <span class="ctl-muted">—</span>
            {/if}
            {#if bind.kind !== 'none'}
              <Select
                size="xs"
                ariaLabel={`Menu Layer ${LAYER_BUTTONS[li]} behavior`}
                value={bind.behavior}
                disabled={busy}
                on:change={(e) => updateLayerBind(li, { behavior: e.currentTarget.value as BindBehavior })}
              >
                {#each BIND_BEHAVIORS as b}<option value={b.value}>{b.label}</option>{/each}
              </Select>
            {:else}
              <span class="ctl-muted">—</span>
            {/if}
            {#if bind.kind === 'zx'}
              <div class="ctl-shifts">
                <label>
                  <input
                    type="checkbox"
                    checked={(bind.flags & SHIFT_CAPS) !== 0}
                    disabled={busy}
                    on:change={(e) =>
                      updateLayerBind(li, {
                        flags: e.currentTarget.checked ? bind.flags | SHIFT_CAPS : bind.flags & ~SHIFT_CAPS,
                      })}
                  />
                  CAPS
                </label>
                <label>
                  <input
                    type="checkbox"
                    checked={(bind.flags & SHIFT_SYM) !== 0}
                    disabled={busy}
                    on:change={(e) =>
                      updateLayerBind(li, {
                        flags: e.currentTarget.checked ? bind.flags | SHIFT_SYM : bind.flags & ~SHIFT_SYM,
                      })}
                  />
                  SYM
                </label>
              </div>
            {:else}
              <span class="ctl-muted"></span>
            {/if}
          </div>
        {/each}
      </div>
    {:else if activeTab === 'macro'}
      <div class="ctl-subhead">
        <p class="ctl-hint">Timed ZX key sequence triggered by a <strong>Start Macro</strong> button (up to 4 steps, 10 ms resolution).</p>
        <Button variant="secondary" size="xs" disabled={busy || draft.macro.length >= 4} on:click={addMacroStep}>
          <Icon name="plus" size={13} /> Add step
        </Button>
      </div>
      {#if !draft.macro.length}
        <p class="ctl-empty">No start macro steps configured.</p>
      {:else}
        <div class="ctl-macro-list">
          {#each draft.macro as step, mi (mi)}
            <div class="ctl-macro-row">
              <span class="ctl-btn-name">#{mi + 1}</span>
              <Select
                size="xs"
                ariaLabel={`Macro step ${mi + 1} key`}
                value={step.code}
                disabled={busy}
                on:change={(e) => updateMacroStep(mi, { code: Number(e.currentTarget.value) })}
              >
                {#each ZX_KEYS as k}<option value={k.code}>{k.label}</option>{/each}
              </Select>
              <div class="ctl-shifts">
                <label>
                  <input
                    type="checkbox"
                    checked={(step.flags & SHIFT_CAPS) !== 0}
                    disabled={busy}
                    on:change={(e) =>
                      updateMacroStep(mi, {
                        flags: e.currentTarget.checked ? step.flags | SHIFT_CAPS : step.flags & ~SHIFT_CAPS,
                      })}
                  />
                  CAPS
                </label>
                <label>
                  <input
                    type="checkbox"
                    checked={(step.flags & SHIFT_SYM) !== 0}
                    disabled={busy}
                    on:change={(e) =>
                      updateMacroStep(mi, {
                        flags: e.currentTarget.checked ? step.flags | SHIFT_SYM : step.flags & ~SHIFT_SYM,
                      })}
                  />
                  SYM
                </label>
              </div>
              <label class="ctl-num">
                <span>Hold (ms)</span>
                <Input
                  type="number"
                  size="xs"
                  min={10}
                  max={2550}
                  step={10}
                  value={String(step.holdMs)}
                  disabled={busy}
                  on:change={(e) => updateMacroStep(mi, { holdMs: Number(e.currentTarget.value) })}
                />
              </label>
              <label class="ctl-num">
                <span>Gap (ms)</span>
                <Input
                  type="number"
                  size="xs"
                  min={0}
                  max={2550}
                  step={10}
                  value={String(step.gapMs)}
                  disabled={busy}
                  on:change={(e) => updateMacroStep(mi, { gapMs: Number(e.currentTarget.value) })}
                />
              </label>
              <Button variant="ghost" size="xs" iconOnly ariaLabel={`Remove step ${mi + 1}`} disabled={busy} on:click={() => removeMacroStep(mi)}>
                <Icon name="trash" size={13} />
              </Button>
            </div>
          {/each}
        </div>
      {/if}
    {:else}
      <p class="ctl-hint">8 compass slots clockwise (N, NE, E, SE, S, SW, W, NW) shown in the Quick Wheel. Labels are up to 7 UTF-8 bytes.</p>
      <div class="ctl-radial-grid">
        {#each radialRows as slot, ri (ri)}
          <div class="ctl-radial-row">
            <span class="ctl-btn-name">{RADIAL_DIRECTIONS[ri]}</span>
            <Input
              size="xs"
              maxlength={7}
              ariaLabel={`${RADIAL_DIRECTIONS[ri]} label`}
              placeholder="Label (7B)"
              value={slot.label}
              disabled={busy}
              on:input={(e) => updateRadial(ri, e.currentTarget.value, null)}
            />
            <Select
              size="xs"
              ariaLabel={`${RADIAL_DIRECTIONS[ri]} kind`}
              value={slot.bind.kind}
              disabled={busy}
              on:change={(e) => updateRadial(ri, null, { kind: e.currentTarget.value as BindKind })}
            >
              {#each BIND_KINDS as k}<option value={k.value}>{k.label}</option>{/each}
            </Select>
            {#if slot.bind.kind === 'zx'}
              <Select
                size="xs"
                ariaLabel={`${RADIAL_DIRECTIONS[ri]} ZX key`}
                value={slot.bind.code}
                disabled={busy}
                on:change={(e) => updateRadial(ri, null, { code: Number(e.currentTarget.value) })}
              >
                {#each ZX_KEYS as k}<option value={k.code}>{k.label}</option>{/each}
              </Select>
            {:else if slot.bind.kind === 'kempston'}
              <Select
                size="xs"
                ariaLabel={`${RADIAL_DIRECTIONS[ri]} Kempston input`}
                value={slot.bind.code}
                disabled={busy}
                on:change={(e) => updateRadial(ri, null, { code: Number(e.currentTarget.value) })}
              >
                {#each KEMPSTON_INPUTS as k}<option value={k.code}>{k.label}</option>{/each}
              </Select>
            {:else}
              <span class="ctl-muted">—</span>
            {/if}
            {#if slot.bind.kind !== 'none'}
              <Select
                size="xs"
                ariaLabel={`${RADIAL_DIRECTIONS[ri]} behavior`}
                value={slot.bind.behavior}
                disabled={busy}
                on:change={(e) => updateRadial(ri, null, { behavior: e.currentTarget.value as BindBehavior })}
              >
                {#each BIND_BEHAVIORS as b}<option value={b.value}>{b.label}</option>{/each}
              </Select>
            {:else}
              <span class="ctl-muted">—</span>
            {/if}
            {#if slot.bind.kind === 'zx'}
              <div class="ctl-shifts">
                <label>
                  <input
                    type="checkbox"
                    checked={(slot.bind.flags & SHIFT_CAPS) !== 0}
                    disabled={busy}
                    on:change={(e) =>
                      updateRadial(ri, null, {
                        flags: e.currentTarget.checked ? slot.bind.flags | SHIFT_CAPS : slot.bind.flags & ~SHIFT_CAPS,
                      })}
                  />
                  CAPS
                </label>
                <label>
                  <input
                    type="checkbox"
                    checked={(slot.bind.flags & SHIFT_SYM) !== 0}
                    disabled={busy}
                    on:change={(e) =>
                      updateRadial(ri, null, {
                        flags: e.currentTarget.checked ? slot.bind.flags | SHIFT_SYM : slot.bind.flags & ~SHIFT_SYM,
                      })}
                  />
                  SYM
                </label>
              </div>
            {:else}
              <span class="ctl-muted"></span>
            {/if}
          </div>
        {/each}
      </div>
    {/if}

    {#if validationError || error}
      <p class="ctl-error" role="alert">
        <Icon name="warning" size={14} /> {validationError || error}
      </p>
    {/if}
  </div>

  <svelte:fragment slot="footer">
    {#if savedJson}
      <Button variant="ghost" size="sm" disabled={busy} on:click={clearOverride}>
        Remove my controls
      </Button>
    {/if}
    <Button variant="primary" size="sm" disabled={busy || !!validationError} on:click={save}>
      <Icon name="check" size={14} /> {busy ? 'Saving…' : 'Save controls'}
    </Button>
  </svelte:fragment>
</Modal>

<style>
  .ctl {
    display: flex;
    flex-direction: column;
    gap: 12px;
    font-size: 13px;
  }
  .ctl-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 10px;
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-radius: 8px;
  }
  .ctl-banner-text {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    color: var(--text-secondary);
  }
  .ctl-presets {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .ctl-label {
    color: var(--text-secondary);
    font-weight: 500;
  }
  .ctl-preset-btns {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .ctl-scheme-bar {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px 10px;
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-radius: 8px;
  }
  .ctl-scheme-tabs,
  .ctl-scheme-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 8px;
  }
  .ctl-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 180px;
  }
  .ctl-field span {
    font-size: 12px;
    color: var(--text-secondary);
  }
  .ctl-grid,
  .ctl-radial-grid,
  .ctl-macro-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .ctl-row {
    display: grid;
    grid-template-columns: 56px 124px 136px 128px auto;
    align-items: center;
    gap: 8px;
  }
  .ctl-radial-row {
    display: grid;
    grid-template-columns: 38px 104px 120px 128px 124px auto;
    align-items: center;
    gap: 8px;
  }
  .ctl-macro-row {
    display: grid;
    grid-template-columns: 32px 130px auto 96px 96px auto;
    align-items: center;
    gap: 8px;
  }
  .ctl-btn-name {
    font-weight: 600;
    color: var(--text);
  }
  .ctl-muted {
    color: var(--text-faint);
    font-size: 12px;
  }
  .ctl-shifts {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    font-size: 12px;
    color: var(--text-secondary);
  }
  .ctl-shifts label {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    cursor: pointer;
  }
  .ctl-num {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 11px;
    color: var(--text-secondary);
  }
  .ctl-subhead {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .ctl-hint {
    margin: 0;
    color: var(--text-secondary);
    font-size: 12px;
  }
  .ctl-empty {
    margin: 4px 0;
    color: var(--text-muted);
    font-size: 13px;
  }
  .ctl-error {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 8px 10px;
    border-radius: 8px;
    background: var(--warn-bg);
    color: var(--warn-text);
  }
</style>
