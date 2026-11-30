<script lang="ts">
  // Plex-style alternative artwork picker: browse community image pack banners or choose a local image file.
  import { onMount } from 'svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import { Button, Icon, Modal, Tabs } from '@ui';
  import { errorMessage } from './backend';
  import { getCachedAlternatives, setCachedAlternatives } from './artworkCache';
  import { showToast } from './toastStore';
  import {
    artworkAlternatives,
    artworkClearOverride,
    artworkExecuteApply,
    artworkPlanApply,
    artworkPreviewLocal,
    artworkSetOverride,
  } from './tau-api';
  import type {
    ArtworkAlternative,
    ArtworkApplyPlan,
    ArtworkFit,
    ArtworkSlot,
    DeviceKind,
  } from './types';

  export let card = '';
  export let device: DeviceKind = 'analogue_pocket';
  export let title = 'Change artwork';
  export let platformId = '';
  export let targetId = '';
  export let slot: ArtworkSlot = 'banner';
  export let overrideKey = '';
  export let hasOverride = false;
  export let currentUrl: string | null = null;
  export let onApplied: (newUrl: string | null) => void = () => {};
  export let close: () => void = () => {};

  let tab: 'packs' | 'local' = 'packs';
  let lookupQuery = platformId;
  let alts: ArtworkAlternative[] = [];
  let loadingAlts = false;
  let altsError = '';

  let selectedAlt: ArtworkAlternative | null = null;
  let localPath = '';
  let localFit: ArtworkFit = 'cover';
  let localPreviewUrl: string | null = null;
  let localLoading = false;
  let localError = '';

  let plan: ArtworkApplyPlan | null = null;
  let busy = false;
  let actionError = '';

  $: effectiveTarget = targetId || platformId;
  $: canPocketWrite = device === 'analogue_pocket' && !!card && !!effectiveTarget;
  $: hasSelection = tab === 'packs' ? !!selectedAlt : !!localPath;

  async function loadAlternatives(pid: string) {
    const clean = pid.trim();
    plan = null;
    selectedAlt = null;
    altsError = '';
    if (!clean) {
      alts = [];
      return;
    }
    const hit = getCachedAlternatives(clean);
    if (hit) {
      alts = hit;
      loadingAlts = false;
      return;
    }
    loadingAlts = true;
    try {
      const list = await artworkAlternatives(clean, { includeAll: true });
      alts = list;
      setCachedAlternatives(clean, list);
    } catch (e) {
      altsError = errorMessage(e);
      alts = [];
    } finally {
      loadingAlts = false;
    }
  }

  onMount(() => {
    if (lookupQuery) void loadAlternatives(lookupQuery);
  });

  function choosePackAlt(alt: ArtworkAlternative) {
    selectedAlt = alt;
    plan = null;
    actionError = '';
  }

  async function pickLocalFile() {
    localError = '';
    plan = null;
    actionError = '';
    const picked = await open({
      directory: false,
      multiple: false,
      filters: [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg'] }],
    });
    if (!picked || Array.isArray(picked)) return;
    localPath = picked;
    await refreshLocalPreview();
  }

  async function refreshLocalPreview() {
    if (!localPath) return;
    localLoading = true;
    localError = '';
    plan = null;
    try {
      localPreviewUrl = await artworkPreviewLocal(
        localPath,
        slot,
        localFit,
        device === 'analogue_pocket',
      );
    } catch (e) {
      localError = errorMessage(e);
      localPreviewUrl = null;
    } finally {
      localLoading = false;
    }
  }

  function changeFit(next: ArtworkFit) {
    localFit = next;
    void refreshLocalPreview();
  }

  async function reviewPocketChange() {
    if (!canPocketWrite || !hasSelection) return;
    busy = true;
    actionError = '';
    try {
      plan = await artworkPlanApply({
        card,
        slot,
        targetId: effectiveTarget,
        packId: tab === 'packs' ? selectedAlt?.pack_id ?? null : null,
        packPlatformId: tab === 'packs' ? selectedAlt?.matched_platform || lookupQuery.trim() : null,
        sourcePath: tab === 'local' ? localPath : null,
        fit: tab === 'local' ? localFit : null,
      });
    } catch (e) {
      actionError = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function confirmPocketChange() {
    if (!plan || !canPocketWrite) return;
    busy = true;
    actionError = '';
    try {
      const appliedPreview = plan.preview_data_url;
      await artworkExecuteApply({
        card,
        slot,
        targetId: effectiveTarget,
        packId: tab === 'packs' ? selectedAlt?.pack_id ?? null : null,
        packPlatformId: tab === 'packs' ? selectedAlt?.matched_platform || lookupQuery.trim() : null,
        sourcePath: tab === 'local' ? localPath : null,
        fit: tab === 'local' ? localFit : null,
        confirmation: plan.id,
      });
      onApplied(appliedPreview);
      showToast(`Updated banner (${plan.target_rel}).`);
      window.dispatchEvent(
        new CustomEvent('tau-artwork-changed', {
          detail: { platformId: effectiveTarget, packId: selectedAlt?.pack_id ?? null },
        }),
      );
      close();
    } catch (e) {
      actionError = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function applyAppOverride() {
    if (!overrideKey || !hasSelection) return;
    busy = true;
    actionError = '';
    try {
      const url = await artworkSetOverride({
        overrideKey,
        packId: tab === 'packs' ? selectedAlt?.pack_id ?? null : null,
        platformId: tab === 'packs' ? selectedAlt?.matched_platform || lookupQuery.trim() : null,
        sourcePath: tab === 'local' ? localPath : null,
      });
      onApplied(url);
      showToast('Saved custom artwork banner.');
      window.dispatchEvent(
        new CustomEvent('tau-artwork-changed', {
          detail: { overrideKey, platformId: lookupQuery.trim() },
        }),
      );
      close();
    } catch (e) {
      actionError = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function resetOverride() {
    if (!overrideKey) return;
    busy = true;
    actionError = '';
    try {
      await artworkClearOverride(overrideKey);
      onApplied(null);
      showToast('Restored default banner artwork.', 'info');
      window.dispatchEvent(
        new CustomEvent('tau-artwork-changed', { detail: { overrideKey, reset: true } }),
      );
      close();
    } catch (e) {
      actionError = errorMessage(e);
    } finally {
      busy = false;
    }
  }

</script>

<Modal
  {title}
  titleId="art-picker-title"
  size="lg"
  flush={true}
  hideHeader={true}
  {busy}
  className="art-sheet"
  on:close={close}
>
  <header class="art-head">
    <div>
      <p class="eyebrow">ALTERNATIVE ARTWORK</p>
      <h2 id="art-picker-title">{title}</h2>
      <p class="art-sub">
        {#if device === 'analogue_pocket'}
          Writes <code>Platforms/_images/{effectiveTarget}.bin</code> on this card after review.
        {:else}
          Saved locally in Tau Omega as a custom banner for this core.
        {/if}
      </p>
    </div>
    <Button variant="ghost" size="sm" iconOnly={true} ariaLabel="Close artwork picker" on:click={close}>
      <Icon name="x" size={14} />
    </Button>
  </header>

  <Tabs
    ariaLabel="Artwork source"
    idPrefix="art"
    className="art-tabs"
    items={[
      { id: 'packs', label: 'Community packs' },
      { id: 'local', label: 'From computer' },
    ]}
    value={tab}
    on:change={(e) => {
      tab = e.detail === 'local' ? 'local' : 'packs';
      plan = null;
    }}
  />

  <div class="art-body">
    {#if tab === 'packs'}
      <form
        class="art-search"
        on:submit|preventDefault={() => void loadAlternatives(lookupQuery)}
      >
        <label class="sr" for="art-plat-search">Platform ID to search in packs</label>
        <input
          id="art-plat-search"
          type="text"
          bind:value={lookupQuery}
          placeholder="Platform id (e.g. gb, gba, snes, lynx)"
        />
        <Button type="submit" disabled={loadingAlts}>Search</Button>
      </form>

      {#if loadingAlts}
        <div class="art-state">
          <span class="art-spinner" aria-hidden="true"></span>
          <strong>Fetching alternative artwork…</strong>
          <p>First-time pack downloads are cached locally so switching images later is instant.</p>
        </div>
      {:else if altsError}
        <div class="art-state err">
          <strong>Could not load community packs</strong>
          <p>{altsError}</p>
        </div>
      {:else if !alts.length}
        <div class="art-state">
          <strong>No pack artwork found for “{lookupQuery || 'this platform'}”</strong>
          <p>
            None of the community packs include a matching banner for that ID. Try another
            platform ID above or upload your own image under <b>From computer</b>.
          </p>
        </div>
      {:else}
        <p class="art-count">{alts.length} {alts.length === 1 ? 'banner' : 'banners'} found</p>
        <div class="art-grid" role="listbox" aria-label="Available banners">
          {#each alts as alt (alt.pack_id)}
            <button
              type="button"
              class="art-opt"
              class:selected={selectedAlt?.pack_id === alt.pack_id}
              on:click={() => choosePackAlt(alt)}
            >
              <span class="art-frame" class:is-pocket-art={device === 'analogue_pocket'}>
                <img src={alt.data_url} alt={`${alt.pack_name} banner`} />
              </span>
              <span class="art-meta">
                <strong>{alt.owner}{alt.variant ? ` · ${alt.variant.replace(/_/g, ' ')}` : ''}</strong>
                <small>{alt.matched_platform}.bin</small>
              </span>
            </button>
          {/each}
        </div>
      {/if}
    {:else}
      <div class="art-local">
        <div class="art-local-bar">
          <Button on:click={pickLocalFile}>Choose PNG or JPEG…</Button>
          {#if localPath}<code class="art-path">{localPath}</code>{/if}
        </div>

        {#if device === 'analogue_pocket'}
          <div class="art-fit" role="group" aria-label="Image fit">
            <span>Fit</span>
            {#each [['contain', 'Contain'], ['cover', 'Cover'], ['stretch', 'Stretch']] as [mode, label]}
              <button
                type="button"
                class:active={localFit === mode}
                on:click={() => changeFit(mode as ArtworkFit)}
              >
                {label}
              </button>
            {/each}
          </div>
        {/if}

        {#if localLoading}
          <div class="art-state">
            <span class="art-spinner" aria-hidden="true"></span>
            <p>Preparing preview…</p>
          </div>
        {:else if localError}
          <div class="art-state err">
            <strong>Could not preview this image</strong>
            <p>{localError}</p>
          </div>
        {:else if localPreviewUrl}
          <div class="art-preview-box">
            <span class="art-frame large" class:is-pocket-art={device === 'analogue_pocket'}>
              <img src={localPreviewUrl} alt="Local artwork preview" />
            </span>
            <p>
              {#if device === 'analogue_pocket'}
                Live 521×165 monochrome Pocket preview ({localFit}).
              {:else}
                Preview of your selected banner image.
              {/if}
            </p>
          </div>
        {:else if currentUrl}
          <div class="art-preview-box muted">
            <span class="art-frame large" class:is-pocket-art={device === 'analogue_pocket'}>
              <img src={currentUrl} alt="Current artwork" />
            </span>
            <p>Current artwork. Choose a PNG or JPEG above to replace it.</p>
          </div>
        {:else}
          <div class="art-state">
            <strong>Choose a PNG or JPEG from your computer</strong>
            <p>
              {#if device === 'analogue_pocket'}
                Tau Omega converts it to a 521×165 Pocket banner and lets you preview it before
                writing to your card.
              {:else}
                Your image will be stored locally and shown as this core’s banner.
              {/if}
            </p>
          </div>
        {/if}
      </div>
    {/if}

    {#if plan}
      <div class="art-plan" role="region" aria-label="Artwork change review">
        <div>
          <strong>Ready to write <code>{plan.target_rel}</code></strong>
          <p>
            {plan.target_exists
              ? 'Your existing banner will be backed up outside the card first.'
              : 'No banner exists yet — this adds a new image file.'}
          </p>
        </div>
        <span class="art-frame thumb" class:is-pocket-art={device === 'analogue_pocket'}>
          <img src={plan.preview_data_url} alt="Planned banner preview" />
        </span>
      </div>
    {/if}

    {#if actionError}
      <p class="art-err" role="alert">{actionError}</p>
    {/if}
  </div>

  <footer class="art-foot">
    <div class="art-foot-left">
      {#if device !== 'analogue_pocket' && hasOverride}
        <Button variant="ghost" disabled={busy} on:click={resetOverride}>
          Reset to default
        </Button>
      {/if}
    </div>
    <div class="art-foot-right">
      <Button variant="ghost" disabled={busy} on:click={close}>Cancel</Button>
      {#if device === 'analogue_pocket'}
        {#if plan}
          <Button variant="primary" disabled={busy} on:click={confirmPocketChange}>
            {busy ? 'Applying…' : 'Apply to card'}
          </Button>
        {:else}
          <Button
            variant="primary"
            disabled={busy || !hasSelection || !canPocketWrite}
            on:click={reviewPocketChange}
          >
            {busy ? 'Planning…' : 'Review change'}
          </Button>
        {/if}
      {:else}
        <Button
          variant="primary"
          disabled={busy || !hasSelection || !overrideKey}
          on:click={applyAppOverride}
        >
          {busy ? 'Saving…' : 'Use this image'}
        </Button>
      {/if}
    </div>
  </footer>
</Modal>

<style>
  :global(.art-sheet) {
    width: min(760px, calc(100vw - 32px));
    max-height: min(86vh, 760px);
    background: var(--bg-subtle);
  }
  .art-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 16px;
    padding: 20px 24px 12px;
  }
  .art-head h2 {
    margin: 2px 0 4px;
    font-size: 20px;
  }
  .art-sub {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-muted);
  }
  :global(.art-tabs) {
    padding: 0 24px;
    margin-bottom: 0;
  }
  .art-body {
    flex: 1;
    min-height: 220px;
    overflow: auto;
    padding: 18px 24px;
    display: grid;
    gap: 14px;
    align-content: start;
  }
  .art-search {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .art-count {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
  }
  .art-search input {
    flex: 1;
    min-width: 0;
    font: inherit;
    font-size: 13px;
    color: var(--text);
    background: var(--bg-input);
    border: 1px solid var(--border-strong);
    border-radius: 9px;
    padding: 8px 12px;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }
  .art-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(290px, 1fr));
    gap: 12px;
  }
  .art-opt {
    display: grid;
    gap: 8px;
    padding: 10px;
    text-align: left;
    background: var(--bg-card);
    border: 1.5px solid var(--border);
    border-radius: 11px;
    color: inherit;
    cursor: pointer;
  }
  .art-opt:hover {
    border-color: var(--border-strong);
  }
  .art-opt.selected {
    border-color: var(--accent);
    background: var(--accent-soft-bg);
  }
  .art-frame {
    display: block;
    background: #000;
    border: 1px solid var(--border-subtle);
    border-radius: 8px;
    overflow: hidden;
  }
  .art-frame.is-pocket-art {
    background: var(--pocket-art-bg);
  }
  .art-frame img {
    display: block;
    width: 100%;
    height: auto;
    aspect-ratio: 521 / 165;
    object-fit: contain;
  }
  .art-frame.is-pocket-art img {
    filter: var(--pocket-art-filter);
  }
  .art-frame.large img {
    max-height: 180px;
  }
  .art-frame.thumb {
    width: 148px;
    flex: none;
  }
  .art-meta {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }
  .art-meta strong {
    font-size: 12.5px;
    color: var(--text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .art-meta small {
    font-size: 11px;
    color: var(--text-muted);
    flex: none;
  }
  .art-local {
    display: grid;
    gap: 12px;
  }
  .art-local-bar {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap:wrap;
  }
  .art-path {
    font-size: 11.5px;
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
  .art-fit {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .art-fit span {
    font-size: 12px;
    color: var(--text-muted);
    margin-right: 4px;
  }
  .art-fit button {
    padding: 5px 11px;
    font-size: 12px;
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: 7px;
    color: var(--text-secondary);
  }
  .art-fit button.active {
    border-color: var(--accent);
    color: var(--accent);
    background: var(--accent-soft-bg);
  }
  .art-preview-box {
    display: grid;
    gap: 8px;
  }
  .art-preview-box p {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
  }
  .art-state {
    display: grid;
    justify-items: center;
    text-align: center;
    gap: 6px;
    padding: 32px 20px;
    border: 1px dashed var(--border-strong);
    border-radius: 12px;
    background: var(--bg-input);
  }
  .art-state strong {
    font-size: 14px;
    color: var(--text);
  }
  .art-state p {
    margin: 0;
    max-width: 440px;
    font-size: 12.5px;
    color: var(--text-muted);
    line-height: 1.5;
  }
  .art-state.err {
    border-color: var(--danger-border);
    background: var(--danger-bg);
  }
  .art-spinner {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 2px solid var(--border-strong);
    border-top-color: var(--accent);
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .art-plan {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    padding: 12px 14px;
    border-radius: 11px;
    border: 1px solid var(--accent-soft-border);
    background: var(--accent-soft-bg);
  }
  .art-plan strong {
    display: block;
    font-size: 13px;
    color: var(--text);
    margin-bottom: 3px;
  }
  .art-plan p {
    margin: 0;
    font-size: 12px;
    color: var(--text-secondary);
  }
  .art-err {
    margin: 0;
    padding: 9px 12px;
    border-radius: 9px;
    border: 1px solid var(--danger-border);
    background: var(--danger-bg);
    color: var(--danger-text);
    font-size: 12.5px;
  }
  .art-foot {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    padding: 14px 24px 18px;
    border-top: 1px solid var(--border-subtle);
  }
  .art-foot-right {
    display: flex;
    gap: 8px;
  }
</style>
