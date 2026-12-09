<script lang="ts">
  // Per-game artwork picker: search Libretro Thumbnails or pick a local image, with a
  // pinned Framing & Quality inspector supporting interactive crop adjustment and live preview.
  import { onDestroy, onMount } from 'svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import { Badge, Button, Icon, Modal, Tabs, ToggleSwitch } from '@ui';
  import { errorMessage } from './backend';
  import { showToast } from './toastStore';
  import {
    clearGameArtEntry,
    displayGameTitle,
    requestGameArt,
    setGameArtEntry,
  } from './gameArtStore';
  import {
    gameArtClearOverride,
    gameArtEnhanceConfigGet,
    gameArtPreviewEnhanced,
    gameArtPreviewLocal,
    gameArtSearch,
    gameArtSetOverride,
  } from './tau-api';
  import type {
    CoverEnhanceConfig,
    GameArtCandidate,
    GameArtEnhancePreview,
    GameArtKind,
    GameArtResult,
  } from './types';

  export let platformId = '';
  export let platformName = '';
  export let romName = '';
  export let current: GameArtResult | null = null;
  export let close: () => void = () => {};
  export let onChanged: (res: GameArtResult | null) => void = () => {};

  function cleanInitialQuery(name: string): string {
    return displayGameTitle(name)
      .replace(/^\d{1,5}\s*[-.]\s*/, '')
      .replace(/\s*(\([^)]*\)|\[[^\]]*\])/g, '')
      .replace(/\s+/g, ' ')
      .trim();
  }

  let tab: 'libretro' | 'url' | 'local' = 'libretro';
  let artKind: GameArtKind = current?.kind ?? 'boxart';
  let lookupPlatform = platformId;
  let query = cleanInitialQuery(romName);
  let candidates: GameArtCandidate[] = [];
  let loading = false;
  let searchError = '';
  let selectedCandidate: GameArtCandidate | null = null;

  let urlInput = '';
  let loadedUrl = '';
  let urlError = '';

  let localPath = '';
  let localPreviewUrl: string | null = null;
  let localLoading = false;
  let localError = '';

  let busy = false;
  let actionError = '';

  let enhanceReady = false;
  let globalCfg: CoverEnhanceConfig = { auto_frame: true, auto_optimize: true, min_short_side: 240 };
  let autoFrame = true;
  let autoOptimize = true;
  let customCrop: [number, number, number, number] | null = null;
  let preview: GameArtEnhancePreview | null = null;
  let previewLoading = false;
  let previewError = '';
  let previewSeq = 0;
  let previewTimer: ReturnType<typeof setTimeout> | null = null;

  type DragMode = 'move' | 'nw' | 'ne' | 'sw' | 'se';
  let stageEl: HTMLDivElement | null = null;
  let dragState: {
    mode: DragMode;
    startX: number;
    startY: number;
    stageW: number;
    stageH: number;
    init: [number, number, number, number];
  } | null = null;

  const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));
  const sameRect = (a: [number, number, number, number], b: [number, number, number, number]) =>
    Math.abs(a[0] - b[0]) < 0.005 &&
    Math.abs(a[1] - b[1]) < 0.005 &&
    Math.abs(a[2] - b[2]) < 0.005 &&
    Math.abs(a[3] - b[3]) < 0.005;

  $: activeRect = (customCrop ?? preview?.report.crop_rect ?? [0, 0, 1, 1]) as [
    number,
    number,
    number,
    number,
  ];
  $: sourceAspect = preview
    ? preview.report.source_width / Math.max(1, preview.report.source_height)
    : 1;
  $: canUseCurrent =
    tab === 'libretro' &&
    !selectedCandidate &&
    !!preview &&
    (autoFrame !== globalCfg.auto_frame ||
      autoOptimize !== globalCfg.auto_optimize ||
      customCrop !== null ||
      preview.modified);
  $: hasSelection =
    tab === 'libretro'
      ? !!selectedCandidate || canUseCurrent
      : tab === 'url'
        ? !!loadedUrl && !urlError && !!preview && !previewError
        : !!localPath && !localError;
  $: savePlatform = lookupPlatform.trim() || platformId.trim();

  function schedulePreview(delayMs = 0) {
    if (!enhanceReady) return;
    if (previewTimer) {
      clearTimeout(previewTimer);
      previewTimer = null;
    }
    if (delayMs <= 0) {
      void refreshPreview();
    } else {
      previewTimer = setTimeout(() => {
        previewTimer = null;
        void refreshPreview();
      }, delayMs);
    }
  }

  onDestroy(() => {
    if (previewTimer) clearTimeout(previewTimer);
  });

  async function runSearch() {
    const plat = savePlatform;
    const q = query.trim();
    selectedCandidate = null;
    customCrop = null;
    searchError = '';
    if (!plat || !q) {
      candidates = [];
      return;
    }
    loading = true;
    try {
      candidates = await gameArtSearch(plat, q, artKind, 18);
    } catch (e) {
      searchError = errorMessage(e);
      candidates = [];
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void gameArtEnhanceConfigGet()
      .then((c) => {
        globalCfg = c;
        autoFrame = c.auto_frame;
        autoOptimize = c.auto_optimize;
      })
      .catch(() => {})
      .finally(() => {
        enhanceReady = true;
        schedulePreview(0);
      });
    if (savePlatform && query) void runSearch();
  });

  async function refreshPreview() {
    if (!enhanceReady) return;
    const plat = savePlatform;
    const hasLibretro = tab === 'libretro' && !!selectedCandidate;
    const hasUrl = tab === 'url' && !!loadedUrl;
    const hasLocal = tab === 'local' && !!localPath && !localError;
    const hasCurrent = tab === 'libretro' && !hasLibretro && !!plat && !!romName;
    if (!plat || (!hasLibretro && !hasUrl && !hasLocal && !hasCurrent)) {
      preview = null;
      previewError = '';
      return;
    }
    const seq = ++previewSeq;
    previewLoading = true;
    previewError = '';
    if (hasUrl) urlError = '';
    try {
      const next = await gameArtPreviewEnhanced({
        platformId: plat,
        romName,
        libretroSystem: hasLibretro ? selectedCandidate?.system ?? null : null,
        libretroKind: hasLibretro ? selectedCandidate?.kind ?? artKind : null,
        libretroName: hasLibretro ? selectedCandidate?.name ?? null : null,
        sourcePath: hasLocal ? localPath : null,
        sourceUrl: hasUrl ? loadedUrl : null,
        useCurrent: hasCurrent,
        autoFrame,
        autoOptimize,
        cropRect: customCrop,
      });
      if (seq === previewSeq) preview = next;
    } catch (e) {
      if (seq === previewSeq) {
        if (!hasCurrent) preview = null;
        if (hasUrl) {
          urlError = errorMessage(e);
        } else if (hasLibretro || hasLocal) {
          previewError = errorMessage(e);
        }
      }
    } finally {
      if (seq === previewSeq) previewLoading = false;
    }
  }

  function selectCandidate(c: GameArtCandidate) {
    selectedCandidate = c;
    customCrop = null;
    schedulePreview(0);
  }

  function loadFromUrl() {
    urlError = '';
    actionError = '';
    const trimmed = urlInput.trim();
    if (!trimmed) {
      urlError = 'Enter an image URL first.';
      return;
    }
    if (!/^https?:\/\/\S+$/i.test(trimmed)) {
      urlError = 'Enter an http:// or https:// image URL.';
      return;
    }
    loadedUrl = trimmed;
    customCrop = null;
    schedulePreview(0);
  }

  function handleTabChange(next: string) {
    const resolved = next === 'local' ? 'local' : next === 'url' ? 'url' : 'libretro';
    if (resolved === tab) return;
    tab = resolved;
    customCrop = null;
    previewError = '';
    schedulePreview(0);
  }

  function switchKind(next: GameArtKind) {
    if (artKind === next) return;
    artKind = next;
    customCrop = null;
    void runSearch();
  }

  function toggleAutoFrame() {
    autoFrame = !autoFrame;
    customCrop = null;
    schedulePreview(0);
  }

  function toggleAutoOptimize() {
    autoOptimize = !autoOptimize;
    schedulePreview(0);
  }

  function applyPreset(preset: 'auto' | 'full' | 'right' | 'center') {
    if (preset === 'auto') {
      autoFrame = true;
      customCrop = null;
    } else if (preset === 'full') {
      customCrop = [0, 0, 1, 1];
    } else if (preset === 'right') {
      customCrop = sourceAspect >= 1.35 ? [0.55, 0, 0.45, 1] : [0.37, 0, 0.63, 1];
    } else if (preset === 'center') {
      customCrop = [0.38, 0, 0.34, 1];
    }
    schedulePreview(0);
  }

  function startDrag(e: PointerEvent, mode: DragMode) {
    if (!stageEl || busy) return;
    const rect = stageEl.getBoundingClientRect();
    if (rect.width < 20 || rect.height < 20) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement)?.setPointerCapture?.(e.pointerId);
    const base = [...activeRect] as [number, number, number, number];
    dragState = {
      mode,
      startX: e.clientX,
      startY: e.clientY,
      stageW: rect.width,
      stageH: rect.height,
      init: base,
    };
  }

  function onDragMove(e: PointerEvent) {
    if (!dragState) return;
    const dx = (e.clientX - dragState.startX) / dragState.stageW;
    const dy = (e.clientY - dragState.startY) / dragState.stageH;
    const [ix, iy, iw, ih] = dragState.init;
    const minW = 0.16;
    const minH = 0.16;
    let nx = ix;
    let ny = iy;
    let nw = iw;
    let nh = ih;

    if (dragState.mode === 'move') {
      nx = clamp(ix + dx, 0, 1 - iw);
      ny = clamp(iy + dy, 0, 1 - ih);
    } else {
      let x0 = ix;
      let y0 = iy;
      let x1 = ix + iw;
      let y1 = iy + ih;
      if (dragState.mode === 'nw' || dragState.mode === 'sw') {
        x0 = clamp(ix + dx, 0, x1 - minW);
      }
      if (dragState.mode === 'ne' || dragState.mode === 'se') {
        x1 = clamp(ix + iw + dx, x0 + minW, 1);
      }
      if (dragState.mode === 'nw' || dragState.mode === 'ne') {
        y0 = clamp(iy + dy, 0, y1 - minH);
      }
      if (dragState.mode === 'sw' || dragState.mode === 'se') {
        y1 = clamp(iy + ih + dy, y0 + minH, 1);
      }
      nx = x0;
      ny = y0;
      nw = x1 - x0;
      nh = y1 - y0;
    }

    customCrop = [
      Number(nx.toFixed(4)),
      Number(ny.toFixed(4)),
      Number(nw.toFixed(4)),
      Number(nh.toFixed(4)),
    ];
    schedulePreview(160);
  }

  function endDrag() {
    if (!dragState) return;
    dragState = null;
    schedulePreview(0);
  }

  function nudgeCropKey(e: KeyboardEvent) {
    if (!preview || busy) return;
    const step = e.shiftKey ? 0.05 : 0.02;
    const [x, y, w, h] = activeRect;
    let nx = x;
    let ny = y;
    if (e.key === 'ArrowLeft') nx = clamp(x - step, 0, 1 - w);
    else if (e.key === 'ArrowRight') nx = clamp(x + step, 0, 1 - w);
    else if (e.key === 'ArrowUp') ny = clamp(y - step, 0, 1 - h);
    else if (e.key === 'ArrowDown') ny = clamp(y + step, 0, 1 - h);
    else return;
    e.preventDefault();
    customCrop = [Number(nx.toFixed(4)), Number(ny.toFixed(4)), w, h];
    schedulePreview(120);
  }

  async function pickLocalFile() {
    localError = '';
    actionError = '';
    const picked = await open({
      directory: false,
      multiple: false,
      filters: [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif'] }],
    });
    if (!picked || Array.isArray(picked)) return;
    localPath = picked;
    customCrop = null;
    localLoading = true;
    try {
      localPreviewUrl = await gameArtPreviewLocal(picked);
      schedulePreview(0);
    } catch (e) {
      localError = errorMessage(e);
      localPreviewUrl = null;
      preview = null;
    } finally {
      localLoading = false;
    }
  }

  async function applySelection() {
    if (!hasSelection) return;
    const plat = platformId.trim() || savePlatform;
    if (!plat) {
      actionError = 'Enter a platform ID first (for example gba, snes, gb, nes).';
      return;
    }
    busy = true;
    actionError = '';
    try {
      const useCurrent = tab === 'libretro' && !selectedCandidate && canUseCurrent;
      const saved = await gameArtSetOverride({
        platformId: plat,
        romName,
        libretroSystem: !useCurrent && tab === 'libretro' ? selectedCandidate?.system ?? null : null,
        libretroKind: !useCurrent && tab === 'libretro' ? selectedCandidate?.kind ?? artKind : null,
        libretroName: !useCurrent && tab === 'libretro' ? selectedCandidate?.name ?? null : null,
        sourcePath: tab === 'local' ? localPath : null,
        sourceUrl: tab === 'url' ? loadedUrl : null,
        useCurrent,
        autoFrame,
        autoOptimize,
        cropRect: customCrop,
        saveNextToRom: tab === 'url' ? true : null,
      });
      setGameArtEntry(plat, romName, saved);
      const sidecarFile = saved.saved_sidecar_path?.split(/[/\\]/).pop();
      showToast(
        sidecarFile
          ? `Saved artwork and wrote ${sidecarFile} next to ROM.`
          : `Saved artwork for ${displayGameTitle(romName) || romName}.`,
      );
      onChanged(saved);
      close();
    } catch (e) {
      actionError = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function resetToAuto() {
    const plat = platformId.trim() || savePlatform;
    if (!plat) return;
    busy = true;
    actionError = '';
    try {
      await gameArtClearOverride(plat, romName);
      clearGameArtEntry(plat, romName);
      requestGameArt(plat, romName, true);
      showToast(`Reset artwork for ${displayGameTitle(romName) || romName} to automatic.`, 'info');
      onChanged(null);
      close();
    } catch (e) {
      actionError = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<svelte:window on:pointermove={onDragMove} on:pointerup={endDrag} on:pointercancel={endDrag} />

<Modal
  title={displayGameTitle(romName) || romName}
  titleId="gart-title"
  size="xl"
  flush={true}
  hideHeader={true}
  {busy}
  className="gart-sheet"
  on:close={close}
>
  <header class="gart-head">
    <div>
      <p class="eyebrow">GAME ARTWORK</p>
      <h2 id="gart-title">{displayGameTitle(romName) || romName}</h2>
      <p class="gart-sub">
        <code>{romName}</code> · Saved locally in Tau Omega — your SD card is untouched.
      </p>
    </div>
    <Button variant="ghost" size="sm" iconOnly={true} ariaLabel="Close artwork picker" on:click={close}>
      <Icon name="x" size={14} />
    </Button>
  </header>

  <Tabs
    ariaLabel="Game artwork source"
    idPrefix="gart"
    className="gart-tabs"
    items={[
      { id: 'libretro', label: 'Libretro Thumbnails' },
      { id: 'url', label: 'From URL' },
      { id: 'local', label: 'From computer' },
    ]}
    value={tab}
    on:change={(e) => handleTabChange(e.detail)}
  />

  <div class="gart-body">
    <div class="gart-workspace">
      <div class="gart-left">
        {#if tab === 'libretro'}
          <div class="gart-controls">
            <form class="gart-search" on:submit|preventDefault={() => void runSearch()}>
              <label class="sr" for="gart-query">Game title to search</label>
              <input
                id="gart-query"
                type="text"
                bind:value={query}
                placeholder="Game title (e.g. Dynamite Dan, Zaxxon)"
              />
              {#if !platformId}
                <label class="sr" for="gart-plat">Platform ID</label>
                <input
                  id="gart-plat"
                  class="gart-plat-input"
                  type="text"
                  bind:value={lookupPlatform}
                  placeholder="Platform (gba, snes…)"
                />
              {/if}
              <Button type="submit" disabled={loading}>Search</Button>
            </form>

            <div class="gart-kind-bar">
              <div class="gart-kinds" role="group" aria-label="Artwork type">
                {#each [['boxart', 'Boxart'], ['title', 'Title screen'], ['snap', 'Screenshot']] as [k, label]}
                  <button
                    type="button"
                    aria-pressed={artKind === k}
                    class:active={artKind === k}
                    on:click={() => switchKind(k as GameArtKind)}
                  >
                    {label}
                  </button>
                {/each}
              </div>
              {#if platformName || savePlatform}
                <span class="gart-plat-tag">{platformName || savePlatform}</span>
              {/if}
            </div>
          </div>

          {#if !savePlatform}
            <div class="gart-state">
              <strong>Platform unknown</strong>
              <p>Enter a platform ID above (such as <code>zxspectrum</code>, <code>gba</code>, or <code>snes</code>) to search Libretro Thumbnails, or upload under <b>From computer</b>.</p>
            </div>
          {:else if loading}
            <div class="gart-state">
              <span class="gart-spinner" aria-hidden="true"></span>
              <strong>Searching Libretro Thumbnails…</strong>
              <p>First-time platform indexes are cached on disk so future lookups are fast.</p>
            </div>
          {:else if searchError}
            <div class="gart-state err">
              <strong>Could not reach Libretro Thumbnails</strong>
              <p>{searchError}</p>
            </div>
          {:else if !candidates.length}
            <div class="gart-state">
              <strong>No matches for “{query || romName}”</strong>
              <p>Try a shorter title above, switch between Boxart / Title screen / Screenshot, or pick your own image under <b>From computer</b>.</p>
            </div>
          {:else}
            <p class="gart-count">{candidates.length} {candidates.length === 1 ? 'image' : 'images'} found</p>
            <div class="gart-grid" role="listbox" aria-label="Game artwork results">
              {#each candidates as c (`${c.system}|${c.kind}|${c.name}`)}
                <button
                  type="button"
                  class="gart-opt"
                  class:selected={selectedCandidate?.name === c.name && selectedCandidate?.system === c.system && selectedCandidate?.kind === c.kind}
                  on:click={() => selectCandidate(c)}
                >
                  <span class="gart-frame">
                    <img src={c.data_url} alt={c.name} />
                  </span>
                  <span class="gart-meta">
                    <strong title={c.name}>{c.name}</strong>
                    <small>{c.system}</small>
                  </span>
                </button>
              {/each}
            </div>
          {/if}
        {:else if tab === 'url'}
          <div class="gart-controls">
            <form class="gart-search" on:submit|preventDefault={loadFromUrl}>
              <label class="sr" for="gart-url">Cover image URL</label>
              <input
                id="gart-url"
                type="url"
                bind:value={urlInput}
                placeholder="https://example.com/cover.jpg"
              />
              <Button type="submit" disabled={previewLoading || !urlInput.trim()}>
                {previewLoading ? 'Loading…' : 'Load URL'}
              </Button>
            </form>
          </div>

          {#if urlError}
            <div class="gart-state err">
              <strong>Could not load image from URL</strong>
              <p>{urlError}</p>
            </div>
          {:else if loadedUrl && preview}
            <div class="gart-state">
              <Icon name="check" size={18} />
              <strong>Cover loaded from URL</strong>
              <p>Review framing &amp; quality on the right. Saving writes the framed cover right next to the ROM file in your Library.</p>
            </div>
          {:else}
            <div class="gart-state">
              <strong>Load cover art from a web link</strong>
              <p>Paste a direct PNG, JPEG, WebP, or GIF image URL. Tau Omega frames it and saves the image right beside the ROM in your Library folder.</p>
            </div>
          {/if}
        {:else}
          <div class="gart-local">
            <div class="gart-local-bar">
              <Button on:click={pickLocalFile}>Choose image…</Button>
              {#if localPath}<code class="gart-path">{localPath}</code>{/if}
            </div>

            {#if localLoading}
              <div class="gart-state">
                <span class="gart-spinner" aria-hidden="true"></span>
                <p>Reading image…</p>
              </div>
            {:else if localError}
              <div class="gart-state err">
                <strong>Could not open this image</strong>
                <p>{localError}</p>
              </div>
            {:else if localPath && localPreviewUrl}
              <div class="gart-state">
                <Icon name="check" size={18} />
                <strong>Local cover ready</strong>
                <p>Use the Framing &amp; Quality panel on the right to review tape auto-framing, adjust the crop box, and check image optimization before saving.</p>
              </div>
            {:else}
              <div class="gart-state">
                <strong>Choose a cover image from your computer</strong>
                <p>PNG, JPEG, GIF, or WebP up to 16 MB. Nothing is written to your SD card.</p>
              </div>
            {/if}
          </div>
        {/if}

        {#if actionError}
          <p class="gart-err" role="alert">{actionError}</p>
        {/if}
      </div>

      <aside class="gart-inspector" aria-label="Framing and quality inspector">
        <div class="gart-ins-head">
          <strong>Framing &amp; Quality</strong>
          {#if previewLoading}
            <Badge tone="info">Updating…</Badge>
          {:else if customCrop && !sameRect(customCrop, [0, 0, 1, 1])}
            <Badge tone="info">Custom crop</Badge>
          {:else if preview?.report.extracted_jcard_front}
            <Badge tone="accent">Auto-framed</Badge>
          {:else if preview?.report.trimmed_borders}
            <Badge tone="accent">Trimmed</Badge>
          {:else if preview}
            <Badge>Original</Badge>
          {/if}
        </div>

        <div class="gart-toggles">
          <div class="gart-toggle-row">
            <span>Auto-frame tape / borders</span>
            <ToggleSwitch
              label="Auto-frame tape or borders"
              checked={autoFrame}
              disabled={busy}
              on:click={toggleAutoFrame}
            />
          </div>
          <div class="gart-toggle-row">
            <span>Optimize low quality</span>
            <ToggleSwitch
              label="Optimize low-quality cover"
              checked={autoOptimize}
              disabled={busy}
              on:click={toggleAutoOptimize}
            />
          </div>
        </div>

        {#if preview}
          <div class="gart-ins-block">
            <div class="gart-ins-cap">
              <span>Original ({preview.report.source_width}×{preview.report.source_height})</span>
              <small>Drag box to crop</small>
            </div>
            <div class="gart-stage-wrap">
              <div class="gart-stage" bind:this={stageEl}>
                <img
                  class="gart-stage-img"
                  src={preview.original_data_url}
                  alt="Original cover source"
                  draggable="false"
                />
                <div
                  class="gart-crop-box"
                  style="left:{activeRect[0] * 100}%;top:{activeRect[1] * 100}%;width:{activeRect[2] * 100}%;height:{activeRect[3] * 100}%"
                >
                  <button
                    type="button"
                    class="gart-crop-move"
                    aria-label="Move framing crop box"
                    on:pointerdown={(e) => startDrag(e, 'move')}
                    on:keydown={nudgeCropKey}
                  ></button>
                  <button
                    type="button"
                    class="gart-handle nw"
                    aria-label="Resize top-left crop corner"
                    on:pointerdown|stopPropagation={(e) => startDrag(e, 'nw')}
                  ></button>
                  <button
                    type="button"
                    class="gart-handle ne"
                    aria-label="Resize top-right crop corner"
                    on:pointerdown|stopPropagation={(e) => startDrag(e, 'ne')}
                  ></button>
                  <button
                    type="button"
                    class="gart-handle sw"
                    aria-label="Resize bottom-left crop corner"
                    on:pointerdown|stopPropagation={(e) => startDrag(e, 'sw')}
                  ></button>
                  <button
                    type="button"
                    class="gart-handle se"
                    aria-label="Resize bottom-right crop corner"
                    on:pointerdown|stopPropagation={(e) => startDrag(e, 'se')}
                  ></button>
                </div>
              </div>
            </div>
            <div class="gart-presets" role="group" aria-label="Quick framing presets">
              <Button variant="ghost" size="xs" disabled={busy} on:click={() => applyPreset('auto')}>Auto</Button>
              <Button variant="ghost" size="xs" disabled={busy} on:click={() => applyPreset('full')}>Full</Button>
              <Button variant="ghost" size="xs" disabled={busy} on:click={() => applyPreset('right')}>Right cover</Button>
              {#if sourceAspect >= 1.65}
                <Button variant="ghost" size="xs" disabled={busy} on:click={() => applyPreset('center')}>Center</Button>
              {/if}
            </div>
          </div>

          <div class="gart-ins-block" class:updating={previewLoading}>
            <div class="gart-ins-cap">
              <span>Result ({preview.report.output_width}×{preview.report.output_height})</span>
              <Badge tone={preview.report.quality_score >= 72 ? 'accent' : 'warn'}>
                Quality {preview.report.quality_score}/100
              </Badge>
            </div>
            <div class="gart-frame gart-res-frame">
              <img src={preview.enhanced_data_url} alt="Conditioned cover result" />
            </div>
            <div class="gart-ba-badges">
              {#if preview.report.actions.length}
                {#each preview.report.actions as act (act)}
                  <Badge tone="info">{act}</Badge>
                {/each}
              {:else}
                <Badge>Passed untouched</Badge>
              {/if}
            </div>
          </div>

          {#if previewError}
            <p class="gart-sub">{previewError}</p>
          {/if}
        {:else if previewLoading}
          <div class="gart-ins-empty">
            <span class="gart-spinner" aria-hidden="true"></span>
            <p>Checking framing &amp; quality preview…</p>
          </div>
        {:else}
          <div class="gart-ins-empty">
            <Icon name="image" size={18} />
            <p>{previewError || 'Select an artwork or pick a local file to preview framing and quality.'}</p>
          </div>
        {/if}

        <p class="gart-sub">Saved cover is also synced to your devices/cores (including SpectrumDeck).</p>
      </aside>
    </div>
  </div>

  <footer class="gart-foot">
    <div class="gart-foot-left">
      {#if current?.has_override}
        <Button variant="ghost" disabled={busy} on:click={resetToAuto}>
          Reset to automatic
        </Button>
      {/if}
    </div>
    <div class="gart-foot-right">
      <Button variant="ghost" disabled={busy} on:click={close}>Cancel</Button>
      <Button
        variant="primary"
        disabled={busy || !hasSelection}
        on:click={applySelection}
      >
        {busy
          ? 'Saving…'
          : canUseCurrent
            ? 'Save framed cover'
            : 'Use selected artwork'}
      </Button>
    </div>
  </footer>
</Modal>

<style>
  :global(.gart-sheet) {
    width: min(980px, calc(100vw - 32px));
    max-height: min(90vh, 800px);
    background: var(--bg-subtle);
  }
  .gart-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 16px;
    padding: 20px 24px 12px;
  }
  .gart-head h2 {
    margin: 2px 0 4px;
    font-size: 20px;
  }
  .gart-sub {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
    line-height: 1.4;
  }
  :global(.gart-tabs) {
    padding: 0 24px;
    margin-bottom: 0;
  }
  .gart-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 18px 24px;
  }
  .gart-workspace {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 340px;
    gap: 18px;
    align-items: start;
  }
  .gart-left {
    display: grid;
    gap: 12px;
    min-width: 0;
  }
  .gart-controls {
    display: grid;
    gap: 10px;
  }
  .gart-search {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .gart-search input {
    flex: 1;
    min-width: 180px;
  }
  .gart-plat-input {
    flex: 0 0 150px !important;
    min-width: 120px !important;
  }
  .gart-kind-bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .gart-kinds {
    display: inline-flex;
    background: var(--bg-input);
    border: 1px solid var(--border);
    border-radius: 9px;
    padding: 2px;
    gap: 2px;
  }
  .gart-kinds button {
    background: transparent;
    color: var(--text-muted);
    border-radius: 7px;
    padding: 5px 11px;
    font-size: 12px;
  }
  .gart-kinds button.active {
    background: var(--bg-hover);
    color: var(--accent);
  }
  .gart-plat-tag {
    font-size: 11.5px;
    color: var(--text-muted);
    padding: 3px 9px;
    border-radius: 999px;
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }
  .gart-count {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
  }
  .gart-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 10px;
    max-height: 440px;
    overflow-y: auto;
    padding-right: 4px;
  }
  .gart-opt {
    display: grid;
    gap: 8px;
    padding: 8px;
    text-align: left;
    background: var(--bg-input);
    border: 1.5px solid var(--border-subtle);
    border-radius: 11px;
    color: var(--text);
    cursor: pointer;
    transition: border-color 0.14s ease, transform 0.14s ease;
  }
  .gart-opt:hover {
    border-color: var(--border-strong);
    transform: translateY(-1px);
  }
  .gart-opt.selected {
    border-color: var(--accent);
    background: var(--accent-soft-bg);
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--accent) 35%, transparent);
  }
  .gart-frame {
    display: grid;
    place-items: center;
    width: 100%;
    aspect-ratio: 1 / 1;
    border-radius: 7px;
    overflow: hidden;
    background: var(--bg-sidebar);
    padding: 4px;
    box-sizing: border-box;
  }
  .gart-frame img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .gart-meta {
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  .gart-meta strong {
    font-size: 12px;
    color: var(--text);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .gart-meta small {
    font-size: 11px;
    color: var(--text-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .gart-local {
    display: grid;
    gap: 14px;
  }
  .gart-local-bar {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .gart-path {
    font-size: 12px;
    color: var(--text-secondary);
    overflow-wrap: anywhere;
  }
  .gart-state {
    display: grid;
    justify-items: center;
    text-align: center;
    gap: 6px;
    padding: 28px 18px;
    background: var(--bg-input);
    border: 1px dashed var(--border);
    border-radius: 12px;
  }
  .gart-state.err {
    border-color: var(--danger-border);
    background: var(--danger-bg);
  }
  .gart-state p {
    margin: 0;
    max-width: 460px;
    font-size: 12.5px;
    color: var(--text-muted);
    line-height: 1.5;
  }
  .gart-spinner {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 2px solid var(--border-strong);
    border-top-color: var(--accent);
    animation: gart-spin 0.8s linear infinite;
  }
  @keyframes gart-spin {
    to {
      transform: rotate(360deg);
    }
  }
  .gart-err {
    margin: 0;
    padding: 10px 12px;
    border-radius: 9px;
    border: 1px solid var(--danger-border);
    background: var(--danger-bg);
    color: var(--danger-text);
    font-size: 12.5px;
  }
  .gart-inspector {
    position: sticky;
    top: 0;
    padding: 14px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--bg-input);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .gart-ins-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }
  .gart-toggles {
    display: grid;
    gap: 8px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--border-subtle);
  }
  .gart-toggle-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
    color: var(--text-secondary);
  }
  .gart-ins-block {
    display: flex;
    flex-direction: column;
    gap: 7px;
    transition: opacity 0.14s ease;
  }
  .gart-ins-block.updating {
    opacity: 0.65;
  }
  .gart-ins-cap {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    font-size: 11.5px;
    color: var(--text-muted);
  }
  .gart-ins-cap small {
    font-size: 11px;
    opacity: 0.85;
  }
  .gart-stage-wrap {
    display: flex;
    justify-content: center;
    align-items: center;
    padding: 8px;
    border-radius: 9px;
    background: var(--bg-sidebar);
    min-height: 120px;
  }
  .gart-stage {
    position: relative;
    display: inline-block;
    max-width: 100%;
    line-height: 0;
    overflow: hidden;
    border-radius: 4px;
    user-select: none;
    touch-action: none;
  }
  .gart-stage-img {
    display: block;
    max-width: 100%;
    max-height: 175px;
    width: auto;
    height: auto;
    pointer-events: none;
  }
  .gart-crop-box {
    position: absolute;
    box-sizing: border-box;
    border: 2px solid var(--accent);
    box-shadow: 0 0 0 9999px rgba(0, 0, 0, 0.5);
  }
  .gart-crop-move {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    cursor: move;
  }
  .gart-handle {
    position: absolute;
    width: 12px;
    height: 12px;
    padding: 0;
    border-radius: 999px;
    background: var(--accent);
    border: 2px solid #ffffff;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.45);
    z-index: 2;
  }
  .gart-handle.nw {
    top: -6px;
    left: -6px;
    cursor: nwse-resize;
  }
  .gart-handle.ne {
    top: -6px;
    right: -6px;
    cursor: nesw-resize;
  }
  .gart-handle.sw {
    bottom: -6px;
    left: -6px;
    cursor: nesw-resize;
  }
  .gart-handle.se {
    bottom: -6px;
    right: -6px;
    cursor: nwse-resize;
  }
  .gart-presets {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .gart-res-frame {
    aspect-ratio: auto;
    height: 175px;
    padding: 6px;
  }
  .gart-res-frame img {
    max-width: 100%;
    max-height: 163px;
    width: auto;
    height: auto;
    object-fit: contain;
  }
  .gart-ba-badges {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }
  .gart-ins-empty {
    display: grid;
    justify-items: center;
    text-align: center;
    gap: 8px;
    padding: 24px 14px;
    border: 1px dashed var(--border);
    border-radius: 9px;
    color: var(--text-muted);
  }
  .gart-ins-empty p {
    margin: 0;
    font-size: 12px;
    line-height: 1.45;
  }
  .gart-foot {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    padding: 14px 24px 18px;
    border-top: 1px solid var(--border-subtle);
    background: var(--bg-app);
  }
  .gart-foot-left,
  .gart-foot-right {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
  }
  code {
    font-size: 11.5px;
    background: var(--bg-input);
    border-radius: 5px;
    padding: 1px 5px;
  }
  @media (max-width: 840px) {
    .gart-workspace {
      grid-template-columns: 1fr;
    }
    .gart-inspector {
      position: static;
    }
  }
</style>
