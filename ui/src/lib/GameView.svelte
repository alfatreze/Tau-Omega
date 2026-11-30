<script lang="ts">
  /**
   * RomM-inspired per-game view scoped strictly to Tau Omega's real features:
   * - Top coverflow strip over a blurred cover backdrop to switch quickly between games
   * - Header with title, metadata chips, and real actions (Change artwork, Add variation, Remove)
   * - Accessible underline tabs: Overview (overview + metadata), Files (variations), Media
   *   (artwork + filtered Pocket screenshots), Notes (local host-only), Save data (filtered),
   *   and Patcher (blank preview tab for known ROM platforms).
   */
  import { onDestroy, onMount, tick } from 'svelte';
  import Icon from './Icon.svelte';
  import Lightbox from './Lightbox.svelte';
  import { errorMessage } from './backend';
  import { day, plural, size } from './coresFormat';
  import { gameArtCacheKey, gameArtMap, lazyGameArt } from './gameArtStore';
  import { addGameNote, deleteGameNote, gameNotesKey, gameNotesMap, updateGameNote } from './gameNotesStore';
  import { isKnownPatcherPlatform, matchesGameGroup, type GameGroup, type GameSaveItem, type GameVariantFile } from './gameVariants';
  import { coreScreenshots, gameDetailsRead, screenshotThumbnail } from './tau-api';
  import type { GameDetailsView, Shot } from './types';

  export let card = '';
  export let coreId = '';
  export let games: GameGroup[] = [];
  export let activeKey = '';
  export let initialVariantRel = '';
  export let allSaves: GameSaveItem[] = [];
  export let supportsCardScreenshots = true;
  export let canAddVariation = true;
  export let canRemove = true;
  export let onSelectGame: (key: string) => void = () => {};
  export let onBack: () => void = () => {};
  export let onOpenArtwork: (platformId: string, platformName: string, romName: string) => void = () => {};
  export let onAddVariation: (variant: GameVariantFile) => void = () => {};
  export let onRemoveFiles: (relPaths: string[]) => void = () => {};

  type TabId = 'overview' | 'files' | 'media' | 'notes' | 'saves' | 'patcher';

  let activeTab: TabId = 'overview';
  let selectedVariantRel = '';
  let lastActiveKeyForVariant = '';

  let details: GameDetailsView | null = null;
  let detailsLoading = false;
  let detailsError = '';
  let detailsLoadedFor = '';

  let coreShots: Shot[] = [];
  let shotsLoadedFor = '';
  let shotsLoading = false;
  let shotThumbs: Record<string, string> = {};
  const shotThumbRequested = new Set<string>();

  let filesFilter = 'all';
  let mediaFilter: 'all' | 'artwork' | 'screenshots' = 'all';
  let savesFilter: 'all' | 'save' | 'state' = 'all';

  let noteComposerOpen = false;
  let noteDraft = '';
  let editingNoteId: string | null = null;
  let editDraft = '';

  let lightboxItems: { src: string; alt: string }[] = [];
  let lightboxIndex: number | null = null;

  // Coverflow scroll, drag & live visual-focus state (committed details update on settle/release)
  let cfTrack: HTMLDivElement | undefined;
  let cfStatus = '';
  let cfScrollTimer: ReturnType<typeof setTimeout> | null = null;
  let cfScrollRaf = 0;
  let suppressScrollUntil = 0;
  let suppressClickUntil = 0;
  let cfDragging = false;
  let visualIndex = 0;
  let lastSyncedActive = -1;
  let lastCenteredKey = '';

  $: activeIndexRaw = games.findIndex((g) => g.key === activeKey);
  $: activeIndex = activeIndexRaw >= 0 ? activeIndexRaw : 0;
  $: activeGame = games[activeIndex] ?? null;
  $: if (!cfDragging && activeIndex !== lastSyncedActive) {
    lastSyncedActive = activeIndex;
    visualIndex = activeIndex;
  }
  $: visualGame = games[visualIndex] ?? activeGame;

  $: if (activeGame && activeGame.key !== lastActiveKeyForVariant) {
    lastActiveKeyForVariant = activeGame.key;
    const matchedInit = initialVariantRel && activeGame.variants.find((v) => v.relPath === initialVariantRel);
    selectedVariantRel = matchedInit ? matchedInit.relPath : activeGame.primary.relPath;
    filesFilter = 'all';
    mediaFilter = 'all';
    savesFilter = 'all';
    noteComposerOpen = false;
    editingNoteId = null;
    lightboxIndex = null;
  }

  $: activeVariant =
    activeGame?.variants.find((v) => v.relPath === selectedVariantRel) ?? activeGame?.primary ?? null;

  $: showPatcher = activeGame ? isKnownPatcherPlatform(activeGame.platformId) : false;
  $: if (activeTab === 'patcher' && !showPatcher) activeTab = 'overview';

  $: activeHeroUrl = visualGame
    ? ($gameArtMap[
        gameArtCacheKey(
          visualGame.platformId,
          visualGame.key === activeGame?.key ? (activeVariant?.name ?? visualGame.primary.name) : visualGame.primary.name,
        )
      ]?.data_url ??
       $gameArtMap[gameArtCacheKey(visualGame.platformId, visualGame.primary.name)]?.data_url ??
       (visualGame.key === activeGame?.key ? details?.images[0]?.data_url : null) ??
       null)
    : null;

  async function loadDetails(plat: string, rom: string) {
    const key = `${plat}|${rom}`;
    detailsLoadedFor = key;
    detailsLoading = true;
    detailsError = '';
    details = null;
    if (!plat || !rom) {
      detailsLoading = false;
      return;
    }
    try {
      const res = await gameDetailsRead(plat, rom);
      if (detailsLoadedFor === key) details = res;
    } catch (e) {
      if (detailsLoadedFor === key) detailsError = errorMessage(e);
    } finally {
      if (detailsLoadedFor === key) detailsLoading = false;
    }
  }

  $: if (activeVariant && `${activeVariant.platformId}|${activeVariant.name}` !== detailsLoadedFor) {
    void loadDetails(activeVariant.platformId, activeVariant.name);
  }

  function onArtChanged(e: Event) {
    const d = (e as CustomEvent<{ platformId?: string; romName?: string }>).detail;
    if (activeVariant && (!d?.romName || d.romName === activeVariant.name)) {
      void loadDetails(activeVariant.platformId, activeVariant.name);
    }
  }

  async function loadCoreShots(c: string, id: string) {
    const key = `${c}|${id}`;
    shotsLoadedFor = key;
    shotsLoading = true;
    coreShots = [];
    shotThumbs = {};
    shotThumbRequested.clear();
    try {
      const res = await coreScreenshots(c, id);
      if (shotsLoadedFor === key) coreShots = res.shots.filter((s) => s.recorded || s.likely);
    } catch {
      if (shotsLoadedFor === key) coreShots = [];
    } finally {
      if (shotsLoadedFor === key) shotsLoading = false;
    }
  }

  $: if (supportsCardScreenshots && card && coreId && `${card}|${coreId}` !== shotsLoadedFor) {
    void loadCoreShots(card, coreId);
  }

  $: gameScreenshots = activeGame
    ? coreShots.filter((s) => matchesGameGroup(activeGame, s.meta?.loaded_file))
    : [];

  $: if (card && gameScreenshots.length) {
    for (const s of gameScreenshots) {
      if (shotThumbRequested.has(s.file)) continue;
      shotThumbRequested.add(s.file);
      const targetFile = s.file;
      const targetCard = card;
      screenshotThumbnail(targetCard, targetFile, 320)
        .then((u) => {
          if (card === targetCard) shotThumbs = { ...shotThumbs, [targetFile]: u };
        })
        .catch(() => {});
    }
  }

  $: gameSaves = activeGame
    ? allSaves.filter((s) => matchesGameGroup(activeGame, s.gameHint || s.name, s.matchedRom))
    : [];
  $: ramSaves = gameSaves.filter((s) => s.kind === 'save');
  $: stateSaves = gameSaves.filter((s) => s.kind === 'state');
  $: visibleSaves =
    savesFilter === 'all' ? gameSaves : gameSaves.filter((s) => s.kind === savesFilter);

  $: notesKey = activeGame ? gameNotesKey(activeGame.platformId, activeGame.key) : '';
  $: notes = notesKey ? ($gameNotesMap[notesKey] ?? []) : [];

  $: artworkImages = details?.images ?? [];
  $: mediaTotal = artworkImages.length + (supportsCardScreenshots ? gameScreenshots.length : 0);

  $: filteredVariants = (() => {
    if (!activeGame) return [];
    if (filesFilter === 'all') return activeGame.variants;
    if (filesFilter === 'original') return activeGame.variants.filter((v) => !v.isPatched);
    if (filesFilter === 'patched') return activeGame.variants.filter((v) => v.isPatched);
    return activeGame.variants.filter((v) => v.regions.includes(filesFilter));
  })();

  function kindLabel(k: string): string {
    if (k === 'title') return 'Title screen';
    if (k === 'snap') return 'Screenshot';
    return 'Boxart';
  }

  $: overviewDescription = (() => {
    if (!activeGame) return '';
    const bits: string[] = [];
    const genre = details?.meta.genre;
    const year = details?.meta.release_year;
    const dev = details?.meta.developer;
    const pub = details?.meta.publisher;
    const article = genre && (/^[aeiou]/i.test(genre) || /^rpg$/i.test(genre.trim())) ? 'an' : 'a';
    const lead = genre
      ? `${activeGame.title} is ${article} ${genre.toLowerCase()} title for ${activeGame.platformName}`
      : `${activeGame.title} for ${activeGame.platformName}`;
    bits.push(year ? `${lead}, released in ${year}.` : `${lead}.`);
    if (dev && pub && dev !== pub) bits.push(`Developed by ${dev} and published by ${pub}.`);
    else if (dev) bits.push(`Developed by ${dev}.`);
    else if (pub) bits.push(`Published by ${pub}.`);
    if (activeGame.variants.length > 1) {
      const regionStr = activeGame.regions.length ? ` across ${activeGame.regions.join(', ')}` : '';
      bits.push(`${activeGame.variants.length} game variations are on this card${regionStr}.`);
    }
    return bits.join(' ');
  })();

  $: tabs = (() => {
    const base: { id: TabId; label: string; count?: number; preview?: boolean }[] = [
      { id: 'overview', label: 'Overview' },
      { id: 'files', label: 'Files', count: activeGame?.variants.length ?? 0 },
      { id: 'media', label: 'Media', count: mediaTotal },
      { id: 'notes', label: 'Notes', count: notes.length || undefined },
      { id: 'saves', label: 'Save data', count: gameSaves.length },
    ];
    if (showPatcher) base.push({ id: 'patcher', label: 'Patcher', preview: true });
    return base;
  })();

  function tabKey(e: KeyboardEvent) {
    const i = tabs.findIndex((t) => t.id === activeTab);
    const next =
      e.key === 'ArrowRight'
        ? (i + 1) % tabs.length
        : e.key === 'ArrowLeft'
          ? (i + tabs.length - 1) % tabs.length
          : e.key === 'Home'
            ? 0
            : e.key === 'End'
              ? tabs.length - 1
              : -1;
    if (next < 0) return;
    e.preventDefault();
    activeTab = tabs[next].id;
    tick().then(() => {
      const el = document.getElementById(`gv-tab-${activeTab}`);
      el?.focus();
      el?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    });
  }

  function updateCoverflow3D() {
    if (!cfTrack) return;
    const slides = [...cfTrack.querySelectorAll<HTMLElement>('.gv-cf-slide')];
    if (!slides.length) return;
    const trackCenter = cfTrack.scrollLeft + cfTrack.clientWidth / 2;
    const stride =
      slides.length > 1
        ? Math.max(48, Math.abs(slides[1].offsetLeft - slides[0].offsetLeft))
        : 96;
    const reduced =
      typeof window !== 'undefined' &&
      window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;

    for (const slide of slides) {
      const slideCenter = slide.offsetLeft + slide.offsetWidth / 2;
      const rel = (slideCenter - trackCenter) / stride;
      const abs = Math.abs(rel);
      slide.style.zIndex = String(Math.max(1, 50 - Math.round(abs * 10)));

      if (abs < 0.04) {
        slide.style.transform = 'none';
        slide.style.opacity = '1';
      } else if (reduced) {
        const sc = 1 - Math.min(0.24, abs * 0.12);
        slide.style.transform = `scale(${sc.toFixed(3)})`;
        slide.style.opacity = String(Math.max(0.4, 1 - Math.max(0, abs - 0.7) * 0.18).toFixed(3));
      } else {
        const dir = rel < 0 ? -1 : 1;
        const ry = -Math.tanh(rel * 1.35) * 50;
        const sc = 1 - Math.min(0.24, Math.pow(Math.min(abs, 3), 0.8) * 0.13);
        const tz = -Math.min(90, abs * 36);
        const tx = dir * Math.min(20, Math.pow(Math.min(abs, 1), 0.75) * 20);
        slide.style.transform = `perspective(900px) translateX(${tx.toFixed(1)}px) translateZ(${tz.toFixed(1)}px) rotateY(${ry.toFixed(1)}deg) scale(${sc.toFixed(3)})`;
        slide.style.opacity = String(Math.max(0.35, 1 - Math.max(0, abs - 0.7) * 0.18).toFixed(3));
      }
    }
  }

  function centerCoverIndex(idx: number, smooth = true) {
    if (!cfTrack) return;
    const slides = cfTrack.querySelectorAll<HTMLElement>('.gv-cf-slide');
    const slide = slides[idx];
    if (!slide) return;
    const targetLeft = slide.offsetLeft + slide.offsetWidth / 2 - cfTrack.clientWidth / 2;
    const reduced =
      typeof window !== 'undefined' &&
      window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
    const target = Math.max(0, targetLeft);
    suppressScrollUntil = Date.now() + (smooth && !reduced ? 450 : 60);
    if (smooth && !reduced) {
      cfTrack.scrollTo({ left: target, behavior: 'smooth' });
    } else {
      cfTrack.scrollLeft = target;
    }
    updateCoverflow3D();
  }

  function selectGameAt(idx: number, announce = true) {
    if (!games.length) return;
    const wrapped = (idx + games.length) % games.length;
    const target = games[wrapped];
    if (!target) return;
    visualIndex = wrapped;
    lastSyncedActive = wrapped;
    lastCenteredKey = target.key;
    if (target.key !== activeGame?.key) {
      onSelectGame(target.key);
      if (announce) cfStatus = `${target.title}, ${wrapped + 1} of ${games.length}`;
    }
    tick().then(() => centerCoverIndex(wrapped, true));
  }

  function stepCover(delta: number) {
    if (games.length <= 1) return;
    selectGameAt(activeIndex + delta, true);
  }

  function coverflowKey(e: KeyboardEvent) {
    if (games.length <= 1) return;
    if (e.key === 'ArrowRight') {
      e.preventDefault();
      stepCover(1);
    } else if (e.key === 'ArrowLeft') {
      e.preventDefault();
      stepCover(-1);
    }
  }

  function nearestIndexFromScroll(): number {
    if (!cfTrack) return visualIndex;
    const slides = [...cfTrack.querySelectorAll<HTMLElement>('.gv-cf-slide')];
    if (!slides.length) return visualIndex;
    const centerX = cfTrack.scrollLeft + cfTrack.clientWidth / 2;
    let bestIdx = visualIndex;
    let bestDist = Infinity;
    for (let i = 0; i < slides.length; i++) {
      const s = slides[i];
      const d = Math.abs(s.offsetLeft + s.offsetWidth / 2 - centerX);
      if (d < bestDist) {
        bestDist = d;
        bestIdx = i;
      }
    }
    return bestIdx;
  }

  function handleTrackSettle() {
    updateCoverflow3D();
    if (!cfTrack || cfDragging || Date.now() < suppressScrollUntil) return;
    const bestIdx = nearestIndexFromScroll();
    visualIndex = bestIdx;
    if (bestIdx !== activeIndex && games[bestIdx]) {
      lastSyncedActive = bestIdx;
      lastCenteredKey = games[bestIdx].key;
      onSelectGame(games[bestIdx].key);
      cfStatus = `${games[bestIdx].title}, ${bestIdx + 1} of ${games.length}`;
    }
  }

  function onTrackScroll() {
    if (!cfScrollRaf && typeof requestAnimationFrame !== 'undefined') {
      cfScrollRaf = requestAnimationFrame(() => {
        cfScrollRaf = 0;
        updateCoverflow3D();
        if (cfTrack && !cfDragging && Date.now() >= suppressScrollUntil) {
          visualIndex = nearestIndexFromScroll();
        }
      });
    } else {
      updateCoverflow3D();
    }
    if (cfDragging || Date.now() < suppressScrollUntil) return;
    if (cfScrollTimer) clearTimeout(cfScrollTimer);
    cfScrollTimer = setTimeout(handleTrackSettle, 140);
  }

  function dragTrack(node: HTMLElement) {
    let pointerId: number | null = null;
    let startX = 0;
    let startScroll = 0;
    let moved = false;

    const onDown = (e: PointerEvent) => {
      if (e.button !== 0 && e.pointerType === 'mouse') return;
      pointerId = e.pointerId;
      startX = e.clientX;
      startScroll = node.scrollLeft;
      moved = false;
    };

    const onMove = (e: PointerEvent) => {
      if (pointerId !== e.pointerId) return;
      const dx = e.clientX - startX;
      if (!moved && Math.abs(dx) > 5) {
        moved = true;
        cfDragging = true;
        try { node.setPointerCapture(e.pointerId); } catch {}
      }
      if (moved) {
        node.scrollLeft = startScroll - dx;
        visualIndex = nearestIndexFromScroll();
        updateCoverflow3D();
      }
    };

    const finish = (e: PointerEvent) => {
      if (pointerId !== e.pointerId) return;
      const wasMoved = moved;
      pointerId = null;
      moved = false;
      if (cfDragging) {
        cfDragging = false;
        try { node.releasePointerCapture(e.pointerId); } catch {}
      }
      if (wasMoved) {
        suppressClickUntil = Date.now() + 250;
        const bestIdx = nearestIndexFromScroll();
        tick().then(() => selectGameAt(bestIdx, true));
      }
    };

    node.addEventListener('pointerdown', onDown);
    node.addEventListener('pointermove', onMove);
    node.addEventListener('pointerup', finish);
    node.addEventListener('pointercancel', finish);
    return {
      destroy() {
        node.removeEventListener('pointerdown', onDown);
        node.removeEventListener('pointermove', onMove);
        node.removeEventListener('pointerup', finish);
        node.removeEventListener('pointercancel', finish);
      },
    };
  }

  function onResize() {
    centerCoverIndex(visualIndex, false);
  }

  $: if (cfTrack && activeGame && activeGame.key !== lastCenteredKey && !cfDragging) {
    lastCenteredKey = activeGame.key;
    tick().then(() => centerCoverIndex(activeIndex, false));
  }

  onMount(() => {
    window.addEventListener('tau-game-art-changed', onArtChanged);
    window.addEventListener('resize', onResize);
    if (activeGame) lastCenteredKey = activeGame.key;
    tick().then(() => centerCoverIndex(activeIndex, false));
  });
  onDestroy(() => {
    if (cfScrollTimer) clearTimeout(cfScrollTimer);
    if (cfScrollRaf && typeof cancelAnimationFrame !== 'undefined') cancelAnimationFrame(cfScrollRaf);
    window.removeEventListener('tau-game-art-changed', onArtChanged);
    window.removeEventListener('resize', onResize);
  });

  function openGallery(items: { src: string; alt: string }[], index: number) {
    if (!items.length) return;
    lightboxItems = items;
    lightboxIndex = Math.max(0, Math.min(index, items.length - 1));
  }

  $: overviewShotItems = [
    ...artworkImages.map((img) => ({ src: img.data_url, alt: `${kindLabel(img.kind)} · ${img.name}` })),
    ...(supportsCardScreenshots
      ? gameScreenshots
          .filter((s) => !!shotThumbs[s.file])
          .map((s) => ({ src: shotThumbs[s.file], alt: `Pocket screenshot · ${s.taken || s.file}` }))
      : []),
  ];

  function submitNote() {
    if (!notesKey) return;
    const saved = addGameNote(notesKey, noteDraft);
    if (saved) {
      noteDraft = '';
      noteComposerOpen = false;
    }
  }

  function startEditNote(id: string, text: string) {
    editingNoteId = id;
    editDraft = text;
  }

  function saveEditNote(id: string) {
    if (!notesKey) return;
    updateGameNote(notesKey, id, editDraft);
    editingNoteId = null;
    editDraft = '';
  }

  const whenDate = (unix: number) =>
    unix ? new Date(unix * 1000).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' }) : 'Unknown date';
</script>

{#if activeGame && activeVariant}
  <div class="gv">
    <div class="gv-hero-shell">
      {#if activeHeroUrl}
        <div class="gv-backdrop" aria-hidden="true">
          <img src={activeHeroUrl} alt="" />
        </div>
      {/if}

      <div class="gv-topbar">
        <button type="button" class="quiet gv-back" on:click={onBack}>
          ← Back to Files
        </button>
        <span class="gv-pos">{visualIndex + 1} of {games.length}</span>
      </div>

      <!-- Coverflow strip -->
      <section
        class="gv-cf-wrap"
        aria-roledescription="carousel"
        aria-label="Games in this core"
      >
        <button
          type="button"
          class="gv-cf-nav gv-cf-prev"
          aria-label="Previous game"
          disabled={games.length <= 1}
          on:click={() => stepCover(-1)}
          on:keydown={coverflowKey}
        >
          ‹
        </button>

        <div
          class="gv-cf-track"
          class:is-dragging={cfDragging}
          bind:this={cfTrack}
          use:dragTrack
          role="group"
          aria-label="Game covers"
          on:scroll={onTrackScroll}
          on:scrollend={handleTrackSettle}
        >
          {#each games as g, i (g.key)}
            {@const offset = Math.max(-4, Math.min(4, i - visualIndex))}
            {@const art = $gameArtMap[gameArtCacheKey(g.platformId, g.primary.name)]}
            <div
              class="gv-cf-slide"
              class:is-active={i === visualIndex}
              style={`--cf-offset:${offset};--cf-abs:${Math.abs(offset)};`}
              role="group"
              aria-roledescription="slide"
              aria-label={`${i + 1} of ${games.length}: ${g.title}`}
              use:lazyGameArt={{ platformId: g.platformId, romName: g.primary.name }}
            >
              <button
                type="button"
                class="gv-cf-card"
                aria-current={i === visualIndex ? 'true' : undefined}
                aria-label={`${g.title}${g.variants.length > 1 ? ` (${g.variants.length} variations)` : ''}`}
                title={g.title}
                on:click={() => {
                  if (Date.now() < suppressClickUntil) return;
                  selectGameAt(i, true);
                }}
                on:keydown={coverflowKey}
              >
                <span class="gv-cf-art">
                  {#if art?.data_url}
                    <img src={art.data_url} alt="" draggable="false" />
                  {:else}
                    <span class="gv-cf-fallback">
                      <Icon name="game-controller" size={28} />
                    </span>
                  {/if}
                  {#if g.variants.length > 1}
                    <span class="gv-cf-var">{g.variants.length}</span>
                  {/if}
                </span>
                <span class="gv-cf-reflect" aria-hidden="true">
                  {#if art?.data_url}
                    <img src={art.data_url} alt="" draggable="false" />
                  {:else}
                    <span class="gv-cf-reflect-fill"></span>
                  {/if}
                </span>
              </button>
            </div>
          {/each}
        </div>

        <button
          type="button"
          class="gv-cf-nav gv-cf-next"
          aria-label="Next game"
          disabled={games.length <= 1}
          on:click={() => stepCover(1)}
          on:keydown={coverflowKey}
        >
          ›
        </button>

        <p class="sr" role="status" aria-live="polite">{cfStatus}</p>
      </section>

      <!-- RomM-inspired game title + metadata -->
      <header class="gv-header">
        <div class="gv-title-block">
          <div class="gv-eyebrow-row">
            <span class="gv-plat-chip">{activeGame.platformName}</span>
            {#if details?.meta.release_year}
              <span class="gv-year">{details.meta.release_year}</span>
            {/if}
            {#if details?.meta.genre}
              <span class="chip">{details.meta.genre}</span>
            {/if}
            {#each activeGame.regions as r}
              <span class="chip">{r}</span>
            {/each}
            {#if activeGame.variants.length > 1}
              <span class="chip capable">{activeGame.variants.length} variations</span>
            {/if}
          </div>
          <h1 class="gv-title">{activeGame.title}</h1>
          {#if activeGame.variants.length > 1}
            <p class="gv-active-file">Showing details for <code>{activeVariant.name}</code></p>
          {/if}
        </div>
      </header>

      <!-- Accessible horizontal underline tabs -->
      <div class="gv-tabs" role="tablist" aria-label="Game sections" tabindex="-1" on:keydown={tabKey}>
        {#each tabs as t (t.id)}
          <button
            id={`gv-tab-${t.id}`}
            type="button"
            role="tab"
            aria-selected={activeTab === t.id}
            tabindex={activeTab === t.id ? 0 : -1}
            on:click={() => (activeTab = t.id)}
          >
            <span>{t.label}</span>
            {#if t.count !== undefined}
              <span class="gv-tab-count">{t.count}</span>
            {/if}
            {#if t.preview}
              <span class="gv-preview-pill">Preview</span>
            {/if}
          </button>
        {/each}
      </div>
    </div>

    <!-- Active Tab Panel -->
    <div
      class="gv-panel"
      id={`gv-panel-${activeTab}`}
      role="tabpanel"
      aria-labelledby={`gv-tab-${activeTab}`}
      tabindex="-1"
    >
      {#if activeTab === 'overview'}
        <div class="gv-overview-grid">
          <div class="gv-ov-main">
            <section class="gv-card">
              <div class="gv-card-head">
                <h2>Overview</h2>
                <button
                  type="button"
                  class="quiet"
                  on:click={() => onOpenArtwork(activeVariant.platformId, activeVariant.platformName, activeVariant.name)}
                >
                  {details?.has_override ? 'Change custom artwork…' : 'Change artwork…'}
                </button>
              </div>
              <p class="gv-desc">{overviewDescription}</p>
              {#if notes.length}
                <div class="gv-note-snippet">
                  <div class="gv-note-snippet-head">
                    <strong>Latest local note</strong>
                    <button type="button" class="quiet" on:click={() => (activeTab = 'notes')}>
                      View all ({notes.length})
                    </button>
                  </div>
                  <p>{notes[0].text}</p>
                </div>
              {:else}
                <div class="gv-note-prompt">
                  <span>Keep track of progress, patch info, or reminders for this game.</span>
                  <button
                    type="button"
                    class="quiet"
                    on:click={() => {
                      activeTab = 'notes';
                      noteComposerOpen = true;
                    }}
                  >
                    Add a note
                  </button>
                </div>
              {/if}
            </section>

            <section class="gv-card">
              <div class="gv-card-head">
                <h2>Screenshots &amp; Artwork</h2>
                {#if mediaTotal > 0}
                  <button type="button" class="quiet" on:click={() => (activeTab = 'media')}>
                    Open Media ({mediaTotal})
                  </button>
                {/if}
              </div>
              {#if detailsLoading}
                <p class="gv-muted">Checking artwork &amp; metadata…</p>
              {:else if overviewShotItems.length}
                <div class="gv-shots-strip">
                  {#each overviewShotItems.slice(0, 6) as item, idx}
                    <button
                      type="button"
                      class="gv-shot-thumb"
                      on:click={() => openGallery(overviewShotItems, idx)}
                    >
                      <img src={item.src} alt={item.alt} />
                    </button>
                  {/each}
                </div>
              {:else}
                <p class="gv-muted">No artwork or card screenshots found yet.</p>
              {/if}
            </section>
          </div>

          <aside class="gv-card gv-meta-card" aria-label="About & Metadata">
            <h2>About &amp; Metadata</h2>
            {#if detailsError}
              <p class="gv-error">{detailsError}</p>
            {/if}
            <dl class="gv-dl">
              <div><dt>Platform</dt><dd>{activeGame.platformName}</dd></div>
              <div><dt>Genre</dt><dd>{details?.meta.genre || '—'}</dd></div>
              <div><dt>Released</dt><dd>{details?.meta.release_year || '—'}</dd></div>
              <div><dt>Developer</dt><dd>{details?.meta.developer || '—'}</dd></div>
              <div><dt>Publisher</dt><dd>{details?.meta.publisher || '—'}</dd></div>
              <div>
                <dt>Regions</dt>
                <dd>{activeGame.regions.length ? activeGame.regions.join(', ') : (details?.meta.region || '—')}</dd>
              </div>
              <div>
                <dt>Variations</dt>
                <dd>{plural(activeGame.variants.length, 'file')} · {size(activeGame.totalBytes)}</dd>
              </div>
              <div>
                <dt>Primary file</dt>
                <dd>
                  <code>{activeVariant.name}</code>
                  <small class="gv-dl-sub">{size(activeVariant.bytes)} · {day(activeVariant.modified)}</small>
                </dd>
              </div>
              <div>
                <dt>Source</dt>
                <dd>
                  {details?.has_override ? 'Custom artwork override' : 'Libretro Database & Thumbnails'}
                  {#if details?.meta.matched_name}
                    <small class="gv-dl-sub">Matched: {details.meta.matched_name}</small>
                  {/if}
                </dd>
              </div>
            </dl>
          </aside>
        </div>

      {:else if activeTab === 'files'}
        <section class="gv-card">
          <div class="gv-card-head">
            <div>
              <h2>Game files &amp; variations</h2>
              <p class="gv-muted">
                {plural(activeGame.variants.length, 'variation')} · {size(activeGame.totalBytes)} total
              </p>
            </div>
            {#if canAddVariation}
              <button type="button" class="quiet" on:click={() => onAddVariation(activeVariant)}>
                Add variation…
              </button>
            {/if}
          </div>

          {#if activeGame.variants.length > 1}
            <div class="gv-filter-row" role="group" aria-label="Filter variations">
              <button
                type="button"
                class="chip toggle"
                aria-pressed={filesFilter === 'all'}
                on:click={() => (filesFilter = 'all')}
              >
                All ({activeGame.variants.length})
              </button>
              <button
                type="button"
                class="chip toggle"
                aria-pressed={filesFilter === 'original'}
                on:click={() => (filesFilter = 'original')}
              >
                Original ({activeGame.variants.filter((v) => !v.isPatched).length})
              </button>
              {#if activeGame.hasPatched}
                <button
                  type="button"
                  class="chip toggle"
                  aria-pressed={filesFilter === 'patched'}
                  on:click={() => (filesFilter = 'patched')}
                >
                  Patched / Hacks ({activeGame.variants.filter((v) => v.isPatched).length})
                </button>
              {/if}
              {#if activeGame.regions.length > 1}
                {#each activeGame.regions as reg}
                  <button
                    type="button"
                    class="chip toggle"
                    aria-pressed={filesFilter === reg}
                    on:click={() => (filesFilter = reg)}
                  >
                    {reg}
                  </button>
                {/each}
              {/if}
            </div>
          {/if}

          <ul class="gv-var-list">
            {#each filteredVariants as v (v.relPath)}
              {@const isCurrent = v.relPath === activeVariant.relPath}
              <li class:is-current={isCurrent}>
                <div class="gv-var-main">
                  <div class="gv-var-name-row">
                    <strong>{v.name}</strong>
                    {#if isCurrent}
                      <span class="chip capable">Active</span>
                    {/if}
                    {#if v.verified}
                      <span class="chip capable" title="Verified good dump">Verified [!]</span>
                    {/if}
                  </div>
                  <div class="gv-var-tags">
                    {#each v.regions as r}<span class="chip">{r}</span>{/each}
                    {#if v.version}<span class="chip">{v.version}</span>{/if}
                    {#each v.patchTags as p}<span class="chip gv-chip-patch">{p}</span>{/each}
                    {#each v.languages as l}<span class="chip">{l}</span>{/each}
                    {#if v.disc}<span class="chip">{v.disc}</span>{/if}
                    {#each v.otherTags as o}<span class="chip">{o}</span>{/each}
                    {#if !v.regions.length && !v.version && !v.patchTags.length && !v.languages.length && !v.disc && !v.otherTags.length}
                      <span class="chip">Standard ROM</span>
                    {/if}
                  </div>
                  <small class="gv-var-path"><code>/{v.relPath}</code></small>
                </div>
                <div class="gv-var-meta">
                  <span>{size(v.bytes)}</span>
                  <small>{day(v.modified)}</small>
                </div>
                <div class="gv-var-actions">
                  {#if !isCurrent && activeGame.variants.length > 1}
                    <button type="button" class="quiet" on:click={() => (selectedVariantRel = v.relPath)}>
                      Inspect
                    </button>
                  {/if}
                  {#if canRemove}
                    <button
                      type="button"
                      class="danger-quiet"
                      aria-label={`Remove ${v.name}`}
                      on:click={() => onRemoveFiles([v.relPath])}
                    >
                      Remove…
                    </button>
                  {/if}
                </div>
              </li>
            {/each}
          </ul>
        </section>

      {:else if activeTab === 'media'}
        <div class="gv-media-stack">
          <div class="gv-filter-row" role="group" aria-label="Filter media">
            <button
              type="button"
              class="chip toggle"
              aria-pressed={mediaFilter === 'all'}
              on:click={() => (mediaFilter = 'all')}
            >
              All ({mediaTotal})
            </button>
            <button
              type="button"
              class="chip toggle"
              aria-pressed={mediaFilter === 'artwork'}
              on:click={() => (mediaFilter = 'artwork')}
            >
              Artwork ({artworkImages.length})
            </button>
            {#if supportsCardScreenshots}
              <button
                type="button"
                class="chip toggle"
                aria-pressed={mediaFilter === 'screenshots'}
                on:click={() => (mediaFilter = 'screenshots')}
              >
                Card screenshots ({gameScreenshots.length})
              </button>
            {/if}
          </div>

          {#if mediaFilter === 'all' || mediaFilter === 'artwork'}
            <section class="gv-card">
              <div class="gv-card-head">
                <div>
                  <h2>Game artwork</h2>
                  <p class="gv-muted">Boxart, title screen, and reference screenshots cached on this computer.</p>
                </div>
                <button
                  type="button"
                  class="quiet"
                  on:click={() => onOpenArtwork(activeVariant.platformId, activeVariant.platformName, activeVariant.name)}
                >
                  Change artwork…
                </button>
              </div>
              {#if detailsLoading}
                <p class="gv-muted">Loading artwork…</p>
              {:else if artworkImages.length}
                {@const artItems = artworkImages.map((img) => ({ src: img.data_url, alt: `${kindLabel(img.kind)} · ${img.name}` }))}
                <div class="gv-media-grid">
                  {#each artworkImages as img, idx}
                    <figure class="gv-media-card">
                      <button type="button" on:click={() => openGallery(artItems, idx)}>
                        <img src={img.data_url} alt={`${kindLabel(img.kind)} for ${activeGame.title}`} />
                      </button>
                      <figcaption>
                        <strong>{kindLabel(img.kind)}</strong>
                        <small>{img.system}</small>
                      </figcaption>
                    </figure>
                  {/each}
                </div>
              {:else}
                <p class="gv-muted">No cached artwork found for this game yet.</p>
              {/if}
            </section>
          {/if}

          {#if supportsCardScreenshots && (mediaFilter === 'all' || mediaFilter === 'screenshots')}
            <section class="gv-card">
              <div class="gv-card-head">
                <div>
                  <h2>Card screenshots</h2>
                  <p class="gv-muted">Screenshots captured on the Analogue Pocket while running this game.</p>
                </div>
              </div>
              {#if shotsLoading}
                <p class="gv-muted">Scanning card screenshots…</p>
              {:else if gameScreenshots.length}
                {@const shotItems = gameScreenshots
                  .filter((s) => !!shotThumbs[s.file])
                  .map((s) => ({ src: shotThumbs[s.file], alt: `${activeGame.title} · ${s.taken || s.file}` }))}
                <div class="gv-media-grid">
                  {#each gameScreenshots as shot (shot.file)}
                    {@const src = shotThumbs[shot.file]}
                    <figure class="gv-media-card">
                      <button
                        type="button"
                        disabled={!src}
                        on:click={() => {
                          const i = shotItems.findIndex((it) => it.src === src);
                          if (i >= 0) openGallery(shotItems, i);
                        }}
                      >
                        {#if src}
                          <img src={src} alt={`Screenshot taken ${shot.taken || shot.file}`} />
                        {:else}
                          <span class="gv-shot-wait">Loading…</span>
                        {/if}
                      </button>
                      <figcaption>
                        <strong>{shot.taken || 'Card screenshot'}</strong>
                        <small>{shot.meta?.loaded_file || shot.file}</small>
                      </figcaption>
                    </figure>
                  {/each}
                </div>
              {:else}
                <p class="gv-muted">No Pocket screenshots linked to this game yet.</p>
              {/if}
            </section>
          {/if}
        </div>

      {:else if activeTab === 'notes'}
        <section class="gv-card">
          <div class="gv-card-head">
            <div>
              <h2>Notes</h2>
              <p class="gv-muted">Saved locally on this computer — never written to your SD card.</p>
            </div>
            {#if notes.length && !noteComposerOpen}
              <button type="button" class="primary" on:click={() => (noteComposerOpen = true)}>
                Add a note
              </button>
            {/if}
          </div>

          {#if noteComposerOpen}
            <form class="gv-note-form" on:submit|preventDefault={submitNote}>
              <label class="sr" for="gv-note-input">Note for {activeGame.title}</label>
              <textarea
                id="gv-note-input"
                rows="4"
                placeholder="Add notes about ROM patches, save state slots, controls, or playthrough progress…"
                bind:value={noteDraft}
              ></textarea>
              <div class="gv-note-form-actions">
                <button type="button" class="quiet" on:click={() => { noteComposerOpen = false; noteDraft = ''; }}>
                  Cancel
                </button>
                <button type="submit" class="primary" disabled={!noteDraft.trim()}>
                  Save note
                </button>
              </div>
            </form>
          {/if}

          {#if !notes.length && !noteComposerOpen}
            <div class="gv-empty">
              <div class="gv-empty-ic" aria-hidden="true">
                <Icon name="folder" size={22} />
              </div>
              <strong>No notes yet</strong>
              <p>Keep local notes for this game across all its variations without modifying your SD card.</p>
              <button type="button" class="primary" on:click={() => (noteComposerOpen = true)}>
                Add a note
              </button>
            </div>
          {:else if notes.length}
            <ul class="gv-notes-list">
              {#each notes as n (n.id)}
                <li>
                  {#if editingNoteId === n.id}
                    <div class="gv-note-edit">
                      <textarea rows="3" bind:value={editDraft}></textarea>
                      <div class="gv-note-form-actions">
                        <button type="button" class="quiet" on:click={() => (editingNoteId = null)}>Cancel</button>
                        <button type="button" class="primary" disabled={!editDraft.trim()} on:click={() => saveEditNote(n.id)}>
                          Save
                        </button>
                      </div>
                    </div>
                  {:else}
                    <p class="gv-note-body">{n.text}</p>
                    <div class="gv-note-foot">
                      <small>{whenDate(n.updatedAt)}</small>
                      <div class="gv-note-actions">
                        <button type="button" class="quiet" on:click={() => startEditNote(n.id, n.text)}>Edit</button>
                        <button type="button" class="danger-quiet" on:click={() => deleteGameNote(notesKey, n.id)}>Delete</button>
                      </div>
                    </div>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        </section>

      {:else if activeTab === 'saves'}
        <section class="gv-card">
          <div class="gv-card-head">
            <div>
              <h2>Save data</h2>
              <p class="gv-muted">
                Filtered to saves and save states matching {activeGame.title} across its variations.
              </p>
            </div>
          </div>

          {#if gameSaves.length}
            <div class="gv-filter-row" role="group" aria-label="Filter save data">
              <button
                type="button"
                class="chip toggle"
                aria-pressed={savesFilter === 'all'}
                on:click={() => (savesFilter = 'all')}
              >
                All ({gameSaves.length})
              </button>
              <button
                type="button"
                class="chip toggle"
                aria-pressed={savesFilter === 'save'}
                on:click={() => (savesFilter = 'save')}
              >
                Saves ({ramSaves.length})
              </button>
              <button
                type="button"
                class="chip toggle"
                aria-pressed={savesFilter === 'state'}
                on:click={() => (savesFilter = 'state')}
              >
                Save states ({stateSaves.length})
              </button>
            </div>

            {#if visibleSaves.length}
              <ul class="gv-saves-list">
                {#each visibleSaves as s (s.name + s.label)}
                  <li>
                    <span class="chip" class:capable={s.kind === 'save'}>
                      {s.kind === 'state' ? 'State' : 'Save'}
                    </span>
                    <div class="gv-save-main">
                      <strong>{s.name}</strong>
                      <small>{s.label}</small>
                    </div>
                    <span class="gv-save-meta">{size(s.bytes)}</span>
                    <span class="gv-save-meta">{day(s.modified)}</span>
                  </li>
                {/each}
              </ul>
            {:else}
              <p class="gv-muted">No items match this filter.</p>
            {/if}
          {:else}
            <div class="gv-empty">
              <div class="gv-empty-ic" aria-hidden="true">
                <Icon name="memory" size={22} />
              </div>
              <strong>No save data for this game yet</strong>
              <p>Battery saves and save states created for {activeGame.title} will show up here automatically.</p>
            </div>
          {/if}
        </section>

      {:else if activeTab === 'patcher' && showPatcher}
        <section class="gv-card gv-patcher-preview">
          <div class="gv-empty">
            <span class="gv-preview-badge">Preview</span>
            <h2>ROM Patcher for {activeGame.platformName}</h2>
            <p>
              Patcher preview for {activeGame.platformName} ROMs. A future update will let you apply
              IPS, BPS, UPS, and xdelta patches non-destructively to create patched variations alongside
              your original ROMs.
            </p>
          </div>
        </section>
      {/if}
    </div>
  </div>
{/if}

{#if lightboxIndex !== null && lightboxItems.length}
  <Lightbox
    items={lightboxItems}
    bind:index={lightboxIndex}
    label={activeGame?.title ?? 'Pictures'}
    on:close={() => (lightboxIndex = null)}
  />
{/if}

<style>
  .gv {
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding-bottom: 36px;
  }

  .gv-hero-shell {
    position: relative;
    overflow: hidden;
    border: 1px solid var(--border-subtle);
    border-radius: 16px;
    background: var(--bg-card);
    padding: 12px 18px 0;
  }

  .gv-backdrop {
    position: absolute;
    inset: 0;
    pointer-events: none;
    overflow: hidden;
    z-index: 0;
  }

  .gv-backdrop img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    filter: blur(42px) saturate(1.25);
    transform: scale(1.25);
    opacity: 0.22;
  }

  .gv-backdrop::after {
    content: "";
    position: absolute;
    inset: 0;
    background: linear-gradient(
      to bottom,
      color-mix(in srgb, var(--bg-card) 58%, transparent) 0%,
      color-mix(in srgb, var(--bg-card) 88%, transparent) 68%,
      var(--bg-card) 100%
    );
  }

  .gv-topbar,
  .gv-cf-wrap,
  .gv-header,
  .gv-tabs {
    position: relative;
    z-index: 1;
  }

  .gv-topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 4px;
  }

  .gv-back {
    padding: 5px 10px;
    font-size: 12.5px;
  }

  .gv-pos {
    font-size: 12px;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  /* Coverflow strip */
  .gv-cf-wrap {
    position: relative;
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 0 10px;
  }

  .gv-cf-nav {
    flex: none;
    width: 34px;
    height: 34px;
    border-radius: 999px;
    border: 1px solid var(--border-strong);
    background: var(--bg-surface);
    color: var(--text-strong);
    font-size: 20px;
    line-height: 1;
    display: grid;
    place-items: center;
    cursor: pointer;
    touch-action: manipulation;
    transition: border-color 0.14s ease, color 0.14s ease, background 0.14s ease;
  }

  .gv-cf-nav:hover:not(:disabled) {
    border-color: var(--accent);
    color: var(--accent);
  }

  .gv-cf-nav:disabled {
    opacity: 0.35;
    cursor: default;
  }

  .gv-cf-nav:focus-visible,
  .gv-cf-track:focus-visible,
  .gv-cf-card:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .gv-cf-track {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: flex-start;
    gap: 0;
    overflow-x: auto;
    scroll-snap-type: x mandatory;
    overscroll-behavior-x: contain;
    touch-action: pan-y;
    padding: 10px calc(50% - 48px) 4px;
    scrollbar-width: none;
    cursor: grab;
    user-select: none;
    -webkit-mask-image: linear-gradient(to right, transparent 0%, #000 7%, #000 93%, transparent 100%);
    mask-image: linear-gradient(to right, transparent 0%, #000 7%, #000 93%, transparent 100%);
  }

  .gv-cf-track.is-dragging {
    scroll-snap-type: none;
    scroll-behavior: auto;
    cursor: grabbing;
  }

  .gv-cf-track::-webkit-scrollbar {
    display: none;
  }

  @media (prefers-reduced-motion: no-preference) {
    .gv-cf-track:not(.is-dragging) {
      scroll-behavior: smooth;
    }
  }

  .gv-cf-slide {
    position: relative;
    flex: 0 0 auto;
    width: 144px;
    margin-inline: -24px;
    scroll-snap-align: center;
    transform-origin: center center;
    transform-style: preserve-3d;
    opacity: calc(1 - min(0.55, var(--cf-abs, 0) * 0.16));
    transform: scale(calc(0.84 - min(0.2, max(0, var(--cf-abs, 1) - 1) * 0.08)));
  }

  @media (prefers-reduced-motion: no-preference) {
    .gv-cf-slide:not(.is-active) {
      transform: perspective(900px)
        rotateY(calc(clamp(-1, var(--cf-offset, 0), 1) * -42deg))
        scale(calc(0.84 - min(0.2, max(0, var(--cf-abs, 1) - 1) * 0.08)));
    }
  }

  .gv-cf-slide.is-active {
    opacity: 1;
    transform: none;
    z-index: 50;
  }

  .gv-cf-card {
    width: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    display: flex;
    flex-direction: column;
    gap: 0;
    cursor: inherit;
    user-select: none;
    -webkit-user-drag: none;
  }

  .gv-cf-art {
    position: relative;
    width: 100%;
    aspect-ratio: 1 / 1;
    border-radius: 9px;
    overflow: hidden;
    background: var(--bg-surface);
    border: 1.5px solid var(--border);
    display: grid;
    place-items: center;
    box-shadow: 0 4px 12px rgba(0, 0, 0, 0.12);
  }

  .gv-cf-card[aria-current="true"] .gv-cf-art {
    border: 2px solid var(--accent);
    box-shadow: 0 10px 22px rgba(0, 0, 0, 0.24);
  }

  .gv-cf-art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    user-select: none;
    -webkit-user-drag: none;
  }

  .gv-cf-reflect {
    position: relative;
    display: block;
    width: 100%;
    height: 22px;
    margin-top: 2px;
    border-radius: 0 0 9px 9px;
    overflow: hidden;
    pointer-events: none;
    opacity: 0.3;
    -webkit-mask-image: linear-gradient(to bottom, rgba(0, 0, 0, 0.72) 0%, transparent 88%);
    mask-image: linear-gradient(to bottom, rgba(0, 0, 0, 0.72) 0%, transparent 88%);
  }

  .gv-cf-slide.is-active .gv-cf-reflect {
    opacity: 0.44;
  }

  .gv-cf-reflect img,
  .gv-cf-reflect-fill {
    display: block;
    width: 100%;
    height: 136px;
    object-fit: cover;
    transform: scaleY(-1);
    transform-origin: center 11px;
    filter: blur(4px);
  }

  .gv-cf-reflect-fill {
    background: linear-gradient(to bottom, var(--border-strong), transparent);
  }

  .gv-cf-fallback {
    display: grid;
    place-items: center;
    padding: 10px;
    color: var(--text-muted);
  }

  .gv-cf-var {
    position: absolute;
    top: 6px;
    right: 6px;
    min-width: 20px;
    height: 20px;
    padding: 0 6px;
    border-radius: 999px;
    background: var(--accent-solid);
    color: #0b1617;
    font-size: 11px;
    font-weight: 700;
    display: inline-grid;
    place-items: center;
  }

  /* Header */
  .gv-header {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 16px;
    flex-wrap: wrap;
    margin-bottom: 10px;
  }

  .gv-title-block {
    min-width: 0;
    flex: 1 1 320px;
  }

  .gv-eyebrow-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 7px;
    margin-bottom: 6px;
  }

  .gv-plat-chip {
    font-size: 11.5px;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--accent-soft-text);
    background: var(--accent-soft-bg);
    border: 1px solid var(--accent-soft-border);
    border-radius: 999px;
    padding: 2px 9px;
  }

  .gv-year {
    font-size: 12.5px;
    color: var(--text-secondary);
    font-weight: 600;
  }

  .gv-title {
    margin: 0;
    font-size: clamp(22px, 2.5vw, 30px);
    line-height: 1.15;
    color: var(--text-strong);
  }

  .gv-active-file {
    margin: 6px 0 0;
    font-size: 12.5px;
    color: var(--text-muted);
  }

  .gv :global(.danger-quiet) {
    background: transparent;
    border: 1px solid var(--danger-border);
    color: var(--danger-text);
  }

  .gv :global(.danger-quiet:hover) {
    background: var(--danger-bg);
  }

  /* Accessible underline tabs */
  .gv-tabs {
    display: flex;
    gap: 4px;
    overflow-x: auto;
    scrollbar-width: none;
    border-top: 1px solid var(--border-subtle);
    margin: 0 -20px;
    padding: 0 20px;
  }

  .gv-tabs::-webkit-scrollbar {
    display: none;
  }

  .gv-tabs [role="tab"] {
    position: relative;
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 12px 14px;
    font-size: 13.5px;
    font-weight: 600;
    background: transparent;
    color: var(--text-secondary);
    border: 0;
    border-radius: 8px 8px 0 0;
    cursor: pointer;
    white-space: nowrap;
  }

  .gv-tabs [role="tab"]:hover {
    color: var(--text-strong);
    background: color-mix(in srgb, var(--bg-surface) 55%, transparent);
  }

  .gv-tabs [role="tab"][aria-selected="true"] {
    color: var(--accent);
  }

  .gv-tabs [role="tab"][aria-selected="true"]::after {
    content: "";
    position: absolute;
    inset: auto 8px 0;
    border-block-end: 2.5px solid var(--accent-solid);
  }

  .gv-tabs [role="tab"]:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }

  .gv-tab-count {
    font-size: 11px;
    font-weight: 700;
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--bg-input);
    color: var(--text-secondary);
  }

  .gv-preview-pill {
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--info-bg);
    color: var(--accent-soft-text);
  }

  /* Panels */
  .gv-panel:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .gv-overview-grid {
    display: grid;
    grid-template-columns: minmax(0, 1.4fr) minmax(280px, 1fr);
    gap: 16px;
    align-items: start;
  }

  .gv-ov-main,
  .gv-media-stack {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .gv-card {
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    border-radius: 14px;
    padding: 18px 20px;
  }

  .gv-card h2 {
    margin: 0 0 10px;
    font-size: 15px;
    color: var(--text-strong);
  }

  .gv-card-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
    flex-wrap: wrap;
    margin-bottom: 12px;
  }

  .gv-card-head h2 {
    margin-bottom: 2px;
  }

  .gv-desc {
    margin: 0 0 14px;
    font-size: 14px;
    line-height: 1.6;
    color: var(--text);
  }

  .gv-muted {
    margin: 0;
    font-size: 13px;
    color: var(--text-muted);
    line-height: 1.5;
  }

  .gv-error {
    margin: 0 0 10px;
    font-size: 12.5px;
    color: var(--warn-text);
  }

  .gv-note-prompt,
  .gv-note-snippet {
    padding: 12px 14px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background: var(--bg-surface);
    font-size: 13px;
  }

  .gv-note-prompt {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    color: var(--text-secondary);
  }

  .gv-note-snippet-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 6px;
  }

  .gv-note-snippet p {
    margin: 0;
    color: var(--text);
    white-space: pre-wrap;
    line-height: 1.45;
  }

  .gv-dl {
    margin: 0;
    display: grid;
    gap: 10px;
  }

  .gv-dl > div {
    display: grid;
    grid-template-columns: 104px minmax(0, 1fr);
    gap: 10px;
    align-items: baseline;
    font-size: 13px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .gv-dl > div:last-child {
    padding-bottom: 0;
    border-bottom: 0;
  }

  .gv-dl dt {
    color: var(--text-muted);
    font-size: 12px;
  }

  .gv-dl dd {
    margin: 0;
    color: var(--text-strong);
    min-width: 0;
    word-break: break-word;
  }

  .gv-dl-sub {
    display: block;
    margin-top: 2px;
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .gv-shots-strip {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(120px, 1fr));
    gap: 10px;
  }

  .gv-shot-thumb {
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 10px;
    overflow: hidden;
    background: var(--bg-surface);
    aspect-ratio: 4 / 3;
    cursor: pointer;
  }

  .gv-shot-thumb:hover {
    border-color: var(--accent);
  }

  .gv-shot-thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  /* Filter pills */
  .gv-filter-row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-bottom: 14px;
  }

  .chip.toggle {
    cursor: pointer;
    border: 1px solid var(--border);
    padding: 6px 12px;
    font-size: 12px;
  }

  .chip.toggle[aria-pressed="true"] {
    border-color: var(--accent);
    color: var(--accent-soft-text);
    background: var(--info-bg);
  }

  /* Variations list */
  .gv-var-list,
  .gv-notes-list,
  .gv-saves-list {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .gv-var-list li,
  .gv-saves-list li {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 13px 10px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .gv-var-list li:last-child,
  .gv-saves-list li:last-child {
    border-bottom: 0;
  }

  .gv-var-list li.is-current {
    background: color-mix(in srgb, var(--accent-soft-bg) 45%, transparent);
    border-radius: 10px;
  }

  .gv-var-main,
  .gv-save-main {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 5px;
  }

  .gv-var-name-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .gv-var-name-row strong,
  .gv-save-main strong {
    font-size: 13.5px;
    color: var(--text-strong);
    word-break: break-word;
  }

  .gv-save-main small {
    font-size: 12px;
    color: var(--text-muted);
  }

  .gv-var-tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .gv-chip-patch {
    background: var(--warn-bg);
    color: var(--warn-text);
    border: 1px solid var(--warn-border);
  }

  .gv-var-path {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .gv-var-meta {
    display: grid;
    justify-items: end;
    gap: 2px;
    font-size: 12.5px;
    color: var(--text-secondary);
    flex: none;
  }

  .gv-var-meta small,
  .gv-save-meta {
    font-size: 12px;
    color: var(--text-muted);
    flex: none;
  }

  .gv-var-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
  }

  /* Media grid */
  .gv-media-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: 14px;
  }

  .gv-media-card {
    margin: 0;
    border: 1px solid var(--border);
    border-radius: 11px;
    overflow: hidden;
    background: var(--bg-surface);
  }

  .gv-media-card button {
    display: block;
    width: 100%;
    padding: 0;
    border: 0;
    background: #0b1112;
    aspect-ratio: 4 / 3;
    cursor: pointer;
  }

  .gv-media-card img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }

  .gv-media-card figcaption {
    padding: 9px 11px;
    display: grid;
    gap: 2px;
  }

  .gv-media-card figcaption strong {
    font-size: 12.5px;
    color: var(--text-strong);
  }

  .gv-media-card figcaption small {
    font-size: 11.5px;
    color: var(--text-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .gv-shot-wait {
    display: grid;
    place-items: center;
    height: 100%;
    font-size: 12px;
    color: var(--text-muted);
  }

  /* Notes */
  .gv-note-form,
  .gv-note-edit {
    display: grid;
    gap: 10px;
    margin-bottom: 14px;
  }

  .gv-note-form textarea,
  .gv-note-edit textarea {
    width: 100%;
    box-sizing: border-box;
    padding: 11px 13px;
    font: inherit;
    font-size: 13.5px;
    line-height: 1.5;
    color: var(--text);
    background: var(--bg-input);
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    resize: vertical;
  }

  .gv-note-form-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  .gv-notes-list li {
    padding: 14px 0;
    border-bottom: 1px solid var(--border-subtle);
  }

  .gv-notes-list li:last-child {
    border-bottom: 0;
  }

  .gv-note-body {
    margin: 0 0 8px;
    font-size: 14px;
    line-height: 1.55;
    color: var(--text);
    white-space: pre-wrap;
  }

  .gv-note-foot {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
  }

  .gv-note-foot small {
    font-size: 12px;
    color: var(--text-muted);
  }

  .gv-note-actions {
    display: flex;
    gap: 6px;
  }

  /* Empty & Patcher preview */
  .gv-empty {
    text-align: center;
    padding: 36px 18px;
    max-width: 440px;
    margin: 0 auto;
    display: grid;
    justify-items: center;
    gap: 10px;
  }

  .gv-empty h2,
  .gv-empty strong {
    margin: 0;
    font-size: 16px;
    color: var(--text-strong);
  }

  .gv-empty p {
    margin: 0;
    font-size: 13.5px;
    line-height: 1.55;
    color: var(--text-muted);
  }

  .gv-empty-ic {
    width: 44px;
    height: 44px;
    border-radius: 12px;
    display: grid;
    place-items: center;
    background: var(--bg-surface);
    border: 1px solid var(--border);
    color: var(--accent);
  }

  .gv-preview-badge {
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    padding: 3px 10px;
    border-radius: 999px;
    background: var(--info-bg);
    color: var(--accent-soft-text);
    border: 1px solid var(--accent-soft-border);
  }

  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
  }

  @media (max-width: 860px) {
    .gv-overview-grid {
      grid-template-columns: 1fr;
    }
    .gv-cf-slide {
      width: 120px;
      margin-inline: -18px;
    }
    .gv-cf-track {
      padding-inline: calc(50% - 42px);
    }
  }
</style>
