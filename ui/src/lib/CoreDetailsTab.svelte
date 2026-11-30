<script lang="ts">
  /**
   * Full-width Core tab: combines all installed core facts (author, platform, hardware/requirements,
   * music library, artwork, safe core removal) with live Marketplace details (updates & version
   * history switcher, repository stars/downloads/license/topics, sponsor links, and screenshots).
   */
  import { Badge, Button, EmptyState, Icon, Modal, Select } from '@ui';
  import { errorMessage } from './backend';
  import {
    addCoreNote,
    coreNotesKey,
    coreNotesMap,
    deleteCoreNote,
    toggleCoreNoteResolved,
    updateCoreNote,
    type CoreNoteKind,
  } from './coreNotesStore';
  import CoreInstall from './CoreInstall.svelte';
  import { plural, size } from './coresFormat';
  import { refreshCores } from './coresStore';
  import Lightbox from './Lightbox.svelte';
  import { platformFallbackArt } from './platformArt';
  import RefreshLibrary from './RefreshLibrary.svelte';
  import {
    executeRemoveCore,
    gamebubExecuteRemove,
    gamebubPlanRemove,
    marketplaceGallery,
    marketplaceOpenRepo,
    marketplaceRepoDetails,
    planRemoveCore,
  } from './tau-api';
  import { defaultCapabilitiesFor } from './coreAdapter';
  import { showToast } from './toastStore';
  import type {
    CatalogCore,
    Core,
    CoreCapabilities,
    CoreDetail,
    CoreFact,
    CoreTarget,
    DeviceKind,
    GalleryItem,
    GameBubRemovePlan,
    RemovePlan,
    RepoDetails,
    RepoReleaseDetail,
  } from './types';

  export let card: string;
  export let device: DeviceKind = 'analogue_pocket';
  export let capabilities: CoreCapabilities = defaultCapabilitiesFor(device);
  export let detail: CoreDetail;
  export let lib: Core | null = null;
  export let icon: string | null = null;
  export let banner: string | null = null;
  export let isPocketBanner = true;
  export let catalogMatch: CatalogCore | null = null;
  export let hardwareTargets: CoreTarget[] = [];
  export let extraFacts: CoreFact[] = [];
  export let license = '';
  export let openLibrary: (c: Core) => void = () => {};
  export let libraryChanged: () => void = () => {};
  export let onOpenArtwork: () => void = () => {};
  export let onCoreRemoved: () => void = () => {};
  export let onCoreUpdated: () => void = () => {};

  let chosenVersion = '';
  let showVersionSheet = false;
  let lastCatalogId = '';
  let expandedVersions: Record<string, boolean> = {};
  let showAllVersions = false;

  let noteComposerOpen = false;
  let noteKind: CoreNoteKind = 'issue';
  let noteDraft = '';
  let editingNoteId: string | null = null;
  let editKind: CoreNoteKind = 'issue';
  let editDraft = '';

  let repoDetails: RepoDetails | null = null;
  let repoLoading = false;
  let gallery: GalleryItem[] = [];
  let lightboxIndex: number | null = null;
  let marketLoadedFor = '';

  let removePlan: RemovePlan | null = null;
  let gbRemovePlan: GameBubRemovePlan | null = null;
  let removeMedia = false;
  let removeBusy = false;
  let removeError = '';
  let lastDetailId = '';

  $: primaryPlatform = detail.platforms[0];

  $: if (detail.id !== lastDetailId) {
    lastDetailId = detail.id;
    removePlan = null;
    gbRemovePlan = null;
    removeMedia = false;
    removeError = '';
    showVersionSheet = false;
    lightboxIndex = null;
    expandedVersions = {};
    showAllVersions = false;
    noteComposerOpen = false;
    noteKind = 'issue';
    noteDraft = '';
    editingNoteId = null;
    editDraft = '';
  }

  $: if (catalogMatch && catalogMatch.id !== lastCatalogId) {
    lastCatalogId = catalogMatch.id;
    chosenVersion = catalogMatch.version || '';
  } else if (!catalogMatch && lastCatalogId) {
    lastCatalogId = '';
    chosenVersion = '';
  }

  async function loadMarketplaceExtras(coreId: string) {
    marketLoadedFor = coreId;
    repoLoading = true;
    repoDetails = null;
    gallery = [];
    try {
      const [repo, pics] = await Promise.all([
        marketplaceRepoDetails(coreId, false).catch(() => null),
        marketplaceGallery(coreId, false).catch(() => [] as GalleryItem[]),
      ]);
      if (marketLoadedFor === coreId) {
        repoDetails = repo;
        gallery = pics;
      }
    } finally {
      if (marketLoadedFor === coreId) repoLoading = false;
    }
  }

  $: if (catalogMatch?.id && catalogMatch.id !== marketLoadedFor) {
    void loadMarketplaceExtras(catalogMatch.id);
  } else if (!catalogMatch && marketLoadedFor) {
    marketLoadedFor = '';
    repoDetails = null;
    gallery = [];
  }

  const normVer = (v: string) => v.trim().toLowerCase().replace(/^v/, '');

  $: versions = (() => {
    if (!catalogMatch) return [];
    const seen = new Set<string>();
    const list: { version: string; date: string; isNewest: boolean; gh: RepoReleaseDetail | null }[] = [];
    const ghList = repoDetails?.downloads?.history ?? [];
    const findGh = (ver: string, isNewest: boolean): RepoReleaseDetail | null => {
      const target = normVer(ver);
      const hit = ghList.find((r) => normVer(r.tag) === target) ?? null;
      if (hit) return hit;
      if (isNewest && repoDetails?.downloads?.notes) {
        return {
          tag: repoDetails.downloads.newest_tag || ver,
          name: '',
          published: catalogMatch?.release_date || '',
          notes: repoDetails.downloads.notes,
          downloads: repoDetails.downloads.newest || 0,
          prerelease: false,
          url: '',
        };
      }
      return null;
    };
    if (catalogMatch.version) {
      seen.add(catalogMatch.version);
      list.push({
        version: catalogMatch.version,
        date: catalogMatch.release_date,
        isNewest: true,
        gh: findGh(catalogMatch.version, true),
      });
    }
    for (const h of catalogMatch.history) {
      if (h.version && !seen.has(h.version)) {
        seen.add(h.version);
        list.push({
          version: h.version,
          date: h.release_date,
          isNewest: false,
          gh: findGh(h.version, false),
        });
      }
    }
    return list;
  })();

  $: visibleVersions = showAllVersions ? versions : versions.slice(0, 6);

  function toggleVersionExpand(ver: string, idx: number) {
    const currentlyOpen = expandedVersions[ver] ?? idx === 0;
    expandedVersions = { ...expandedVersions, [ver]: !currentlyOpen };
  }

  function openVersionInstall(ver: string) {
    chosenVersion = ver;
    showVersionSheet = true;
  }

  $: notesKey = coreNotesKey(device, detail.id);
  $: coreNotes = $coreNotesMap[notesKey] ?? [];
  $: openIssueCount = coreNotes.filter((n) => n.kind === 'issue' && !n.resolved).length;

  function submitCoreNote() {
    const saved = addCoreNote(notesKey, noteDraft, noteKind, detail.version || '');
    if (saved) {
      noteDraft = '';
      noteComposerOpen = false;
      noteKind = 'issue';
    }
  }

  function startEditCoreNote(id: string, text: string, kind: CoreNoteKind) {
    editingNoteId = id;
    editDraft = text;
    editKind = kind;
  }

  function saveEditCoreNote(id: string) {
    updateCoreNote(notesKey, id, editDraft, editKind);
    editingNoteId = null;
    editDraft = '';
  }

  const whenNoteDate = (unix: number) =>
    unix ? new Date(unix * 1000).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' }) : '';

  function cmpSemver(a: string, b: string): number {
    const pa = a.replace(/^v/i, '').split('.').map((x) => parseInt(x, 10) || 0);
    const pb = b.replace(/^v/i, '').split('.').map((x) => parseInt(x, 10) || 0);
    for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
      const diff = (pa[i] ?? 0) - (pb[i] ?? 0);
      if (diff !== 0) return diff;
    }
    return 0;
  }

  $: installedVer = detail.version || '';
  $: newestVer = catalogMatch?.version || '';
  $: hasUpdate = !!newestVer && !!installedVer && cmpSemver(newestVer, installedVer) > 0;
  $: selectedDiff = chosenVersion && installedVer ? cmpSemver(chosenVersion, installedVer) : 0;
  $: versionActionLabel =
    selectedDiff > 0
      ? `Update to ${chosenVersion}`
      : selectedDiff < 0
        ? `Downgrade to ${chosenVersion}`
        : `Reinstall ${chosenVersion || newestVer}`;

  function githubOwnerRepo(raw: string): { owner: string; name: string } | null {
    const m = /^https?:\/\/github\.com\/([^/]+)\/([^/#?]+)/i.exec(raw.trim());
    if (!m) return null;
    return { owner: m[1], name: m[2].replace(/\.git$/i, '') };
  }
  $: repoSlug = detail.url ? githubOwnerRepo(detail.url) : null;
  let linkError = '';
  let copied = false;

  async function openSourceRepo(e: MouseEvent) {
    if (!catalogMatch) return;
    e.preventDefault();
    linkError = '';
    try {
      await marketplaceOpenRepo(catalogMatch.id);
    } catch (err) {
      linkError = errorMessage(err);
    }
  }

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      setTimeout(() => (copied = false), 1400);
    } catch {
      /* stays selectable */
    }
  }

  async function startRemove(alsoRemoveMedia = false) {
    removeBusy = true;
    removeError = '';
    try {
      if (device === 'game_bub') {
        gbRemovePlan = await gamebubPlanRemove(card, detail.id);
        removePlan = null;
      } else {
        removePlan = await planRemoveCore(card, detail.id, !alsoRemoveMedia);
        gbRemovePlan = null;
      }
    } catch (e) {
      removeError = errorMessage(e);
      removePlan = null;
      gbRemovePlan = null;
    } finally {
      removeBusy = false;
    }
  }

  async function toggleRemoveMedia() {
    removeMedia = !removeMedia;
    await startRemove(removeMedia);
  }

  async function confirmRemove() {
    if (device === 'game_bub') {
      if (!gbRemovePlan) return;
      removeBusy = true;
      removeError = '';
      const removedName = detail.shortname || detail.id;
      try {
        const rep = await gamebubExecuteRemove(card, detail.id, gbRemovePlan.id);
        gbRemovePlan = null;
        await refreshCores(card);
        showToast(`Removed ${removedName} (${plural(rep.files_removed, 'file')}, backed up outside card).`);
        onCoreRemoved();
      } catch (e) {
        removeError = errorMessage(e);
        showToast(removeError, 'error');
      } finally {
        removeBusy = false;
      }
      return;
    }
    if (!removePlan) return;
    removeBusy = true;
    removeError = '';
    const keepMedia = !removeMedia;
    const removedName = detail.shortname || detail.id;
    try {
      const rep = await executeRemoveCore(card, detail.id, removePlan.id, keepMedia);
      removePlan = null;
      await refreshCores(card);
      showToast(
        `Removed ${removedName} (${plural(rep.removed_files, 'file')}, backed up outside card).`,
      );
      onCoreRemoved();
    } catch (e) {
      removeError = errorMessage(e);
      showToast(removeError, 'error');
    } finally {
      removeBusy = false;
    }
  }
</script>

<div class="cd">
  <div class="cd-main">
    <section class="cd-card" aria-labelledby="cd-about-h">
      <div class="cd-title-row">
        <span class="cd-icon" aria-hidden="true">
          {#if icon}
            <img src={icon} alt="" width="40" height="40" />
          {:else}
            {detail.shortname.slice(0, 2).toUpperCase()}
          {/if}
        </span>
        <div>
          <h2 id="cd-about-h">{detail.shortname || detail.id}</h2>
          <p class="cd-sub">
            {detail.author || detail.id}{#if primaryPlatform}{' · '}{primaryPlatform.name}{#if primaryPlatform.year}{' ('}{primaryPlatform.year}{')'}{/if}{/if}
          </p>
        </div>
      </div>

      {#if detail.description || catalogMatch?.description || repoDetails?.info?.description}
        <p class="cd-desc">
          {detail.description || catalogMatch?.description || repoDetails?.info?.description}
        </p>
      {/if}

      <dl class="cd-facts">
        <div>
          <dt>Core ID</dt>
          <dd><code>{detail.id}</code></dd>
        </div>
        <div>
          <dt>Installed</dt>
          <dd>
            <span>{detail.version || 'Not stated'}{detail.date_release ? ` · ${detail.date_release}` : ''}</span>
            {#if hasUpdate}
              <Badge tone="accent">{newestVer} available</Badge>
            {:else if newestVer && installedVer === newestVer}
              <Badge>Up to date</Badge>
            {/if}
          </dd>
        </div>
        {#if primaryPlatform || catalogMatch}
          <div>
            <dt>Classification</dt>
            <dd>
              {[
                catalogMatch?.category || primaryPlatform?.category,
                catalogMatch?.manufacturer || primaryPlatform?.manufacturer,
                catalogMatch?.year || primaryPlatform?.year || '',
              ]
                .filter(Boolean)
                .join(' · ') || '—'}
            </dd>
          </div>
        {/if}
        {#if catalogMatch}
          <div>
            <dt>Marketplace</dt>
            <dd>
              <span>{catalogMatch.source}{catalogMatch.channel ? ` · ${catalogMatch.channel}` : ''}</span>
              {#if catalogMatch.listings && catalogMatch.listings.length > 1}
                <span class="cd-muted">({catalogMatch.listings.length} sources)</span>
              {/if}
            </dd>
          </div>
        {/if}
        {#if repoDetails?.info?.license || catalogMatch?.license || license}
          <div>
            <dt>Licence</dt>
            <dd>{repoDetails?.info?.license || catalogMatch?.license || license}</dd>
          </div>
        {/if}
        {#if detail.url}
          <div>
            <dt>Repository</dt>
            <dd>
              {#if repoSlug && catalogMatch}
                <a class="cd-link" href={detail.url} on:click={openSourceRepo}>
                  {repoSlug.owner}/{repoSlug.name} on GitHub
                </a>
                {#if linkError}<span class="cd-err">{linkError}</span>{/if}
              {:else}
                <code>{detail.url}</code>
                <Button variant="ghost" size="xs" className="cd-copy" on:click={() => copy(detail.url)}>
                  {copied ? 'Copied' : 'Copy'}
                </Button>
              {/if}
            </dd>
          </div>
        {/if}
        {#if repoDetails?.info || repoDetails?.downloads}
          <div>
            <dt>Community</dt>
            <dd>
              {#if repoDetails.info}
                <span>{repoDetails.info.stars.toLocaleString()} stars</span>
              {/if}
              {#if repoDetails.downloads?.total}
                <span>· {repoDetails.downloads.total.toLocaleString()} downloads</span>
              {/if}
              {#if repoDetails.info?.pushed}
                <span class="cd-muted">· updated {repoDetails.info.pushed.slice(0, 10)}</span>
              {/if}
            </dd>
          </div>
        {:else if repoLoading}
          <div>
            <dt>Marketplace</dt>
            <dd class="cd-muted">Checking repository info…</dd>
          </div>
        {/if}
        {#if catalogMatch?.sponsor.links.length}
          <div>
            <dt>Support author</dt>
            <dd>
              {#each catalogMatch.sponsor.links as link, idx}
                {#if idx > 0}<span>·</span>{/if}
                <a class="cd-link" href={link} target="_blank" rel="noreferrer">{link.replace(/^https?:\/\//, '')}</a>
              {/each}
            </dd>
          </div>
        {/if}
      </dl>

      {#if repoDetails?.info?.topics.length}
        <div class="cd-topics" aria-label="Topics">
          {#each repoDetails.info.topics as topic}
            <Badge>{topic}</Badge>
          {/each}
        </div>
      {/if}
    </section>

    {#if versions.length > 0}
      <section class="cd-card" aria-labelledby="cd-ver-h">
        <div class="cd-card-head">
          <div>
            <h2 id="cd-ver-h">Version &amp; updates</h2>
            <p class="cd-muted">GitHub release notes and version switching from the Marketplace catalog.</p>
          </div>
          {#if hasUpdate}
            <Badge tone="accent">{newestVer} available</Badge>
          {:else if newestVer && installedVer === newestVer}
            <Badge>Up to date</Badge>
          {/if}
        </div>
        <div class="cd-ver-row">
          <Select
            ariaLabel="Choose core version"
            className="cd-ver-select"
            value={chosenVersion}
            on:change={(e) => (chosenVersion = e.currentTarget.value)}
          >
            {#each versions as v (v.version)}
              <option value={v.version}>
                {v.version}{v.date ? ` · ${v.date}` : ''}{v.isNewest ? ' (newest)' : ''}{v.version === installedVer ? ' · installed' : ''}
              </option>
            {/each}
          </Select>
          <Button
            variant={selectedDiff > 0 ? 'primary' : 'secondary'}
            size="sm"
            on:click={() => (showVersionSheet = true)}
          >
            {versionActionLabel}
          </Button>
        </div>
        <ul class="cd-history" aria-label="Release history">
          {#each visibleVersions as rel, idx (rel.version)}
            {@const isExpanded = expandedVersions[rel.version] ?? idx === 0}
            {@const verCmp = installedVer ? cmpSemver(rel.version, installedVer) : 0}
            {@const releaseDate = rel.gh?.published || rel.date}
            <li class="cd-rel-item" class:expanded={isExpanded}>
              <div class="cd-rel-head">
                <button
                  type="button"
                  class="cd-rel-toggle"
                  aria-expanded={isExpanded}
                  on:click={() => toggleVersionExpand(rel.version, idx)}
                >
                  <Icon name={isExpanded ? 'caret-down' : 'caret-right'} size={13} />
                  <strong>{rel.version}</strong>
                  <span class="cd-rel-date">{releaseDate || 'No date'}</span>
                  {#if rel.version === installedVer}
                    <Badge tone="accent">Installed</Badge>
                  {:else if rel.isNewest}
                    <Badge>Latest</Badge>
                  {/if}
                  {#if rel.gh?.prerelease}
                    <Badge tone="warn">Pre-release</Badge>
                  {/if}
                  {#if rel.gh?.downloads}
                    <span class="cd-rel-dl">{rel.gh.downloads.toLocaleString()} downloads</span>
                  {/if}
                </button>
                <div class="cd-rel-act">
                  {#if rel.version === installedVer}
                    <Button variant="ghost" size="xs" on:click={() => openVersionInstall(rel.version)}>
                      Reinstall
                    </Button>
                  {:else if verCmp > 0}
                    <Button variant="primary" size="xs" on:click={() => openVersionInstall(rel.version)}>
                      Update
                    </Button>
                  {:else}
                    <Button variant="secondary" size="xs" on:click={() => openVersionInstall(rel.version)}>
                      Install {rel.version}
                    </Button>
                  {/if}
                </div>
              </div>
              {#if isExpanded}
                <div class="cd-rel-body">
                  {#if rel.gh?.name && normVer(rel.gh.name) !== normVer(rel.version) && rel.gh.name !== rel.gh.tag}
                    <p class="cd-rel-title">{rel.gh.name}</p>
                  {/if}
                  {#if rel.gh?.notes}
                    <div class="cd-rel-notes">{rel.gh.notes}</div>
                  {:else if repoLoading}
                    <p class="cd-muted">Loading GitHub release details…</p>
                  {:else}
                    <p class="cd-muted">No release notes published on GitHub for this version.</p>
                  {/if}
                  {#if rel.gh?.url}
                    <a class="cd-link cd-rel-gh" href={rel.gh.url} target="_blank" rel="noreferrer">
                      View release on GitHub
                    </a>
                  {/if}
                </div>
              {/if}
            </li>
          {/each}
        </ul>
        {#if versions.length > 6}
          <div class="cd-ver-more">
            <Button variant="ghost" size="xs" on:click={() => (showAllVersions = !showAllVersions)}>
              {showAllVersions ? 'Show fewer versions' : `Show all ${versions.length} versions`}
            </Button>
          </div>
        {/if}
      </section>
    {/if}

    {#if gallery.length}
      <section class="cd-card" aria-labelledby="cd-gal-h">
        <div class="cd-card-head">
          <div>
            <h2 id="cd-gal-h">Marketplace gallery</h2>
            <p class="cd-muted">Screenshots published with this core.</p>
          </div>
        </div>
        <div class="cd-gal-grid">
          {#each gallery as pic, idx}
            <button type="button" class="cd-gal-item" on:click={() => (lightboxIndex = idx)}>
              <img src={pic.src} alt={pic.alt} />
            </button>
          {/each}
        </div>
      </section>
    {/if}

    {#if lib?.library_capable}
      <section class="cd-card" aria-labelledby="cd-lib-h">
        <h2 id="cd-lib-h">Music library</h2>
        <dl class="cd-facts">
          <div><dt>Library</dt><dd>Library ready</dd></div>
          <div><dt>Index</dt><dd>{lib.index_status}</dd></div>
          <div><dt>Tracks</dt><dd>{lib.tracks ?? '—'}</dd></div>
        </dl>
        <div class="cd-lib-actions">
          <Button variant="primary" size="sm" on:click={() => openLibrary(lib)}>Open library</Button>
        </div>
        {#if lib.media_platform}
          {#key lib.id}
            <RefreshLibrary
              mediaRoot={`${card.replace(/\/$/, '')}/Assets/${lib.media_platform}/common`}
              coreName={lib.shortname || lib.id}
              onChanged={libraryChanged}
            />
          {/key}
        {/if}
      </section>
    {:else if lib && lib.audio_formats.length}
      <section class="cd-card" aria-labelledby="cd-lib-h">
        <h2 id="cd-lib-h">Music</h2>
        <dl class="cd-facts">
          <div><dt>Plays</dt><dd>{lib.audio_formats.join(' + ').toUpperCase()}</dd></div>
        </dl>
        <div class="cd-lib-actions">
          <Button variant="ghost" size="sm" on:click={() => openLibrary(lib)}>Use as the Library target</Button>
        </div>
      </section>
    {/if}
  </div>

  <div class="cd-side">
    <section class="cd-card cd-art-card" aria-label="Platform artwork">
      <div class="art-wrap" class:is-pocket-art={isPocketBanner}>
        <img
          class="cd-banner"
          src={banner ||
            platformFallbackArt({
              id: primaryPlatform?.id ?? detail.id,
              name: primaryPlatform?.name ?? detail.shortname,
              category: primaryPlatform?.category,
              manufacturer: primaryPlatform?.manufacturer,
            })}
          alt={`${primaryPlatform?.name ?? detail.shortname} artwork`}
        />
      </div>
      {#if primaryPlatform?.id}
        <div class="cd-art-foot">
          <span>Platform artwork</span>
          <Button variant="ghost" size="xs" on:click={onOpenArtwork}>Change image…</Button>
        </div>
      {/if}
    </section>

    <section class="cd-card" aria-labelledby="cd-req-h">
      <h2 id="cd-req-h">Requirements &amp; hardware</h2>
      <dl class="cd-facts">
        <div>
          <dt>{device === 'analogue_pocket' ? 'Pocket firmware' : 'Min firmware'}</dt>
          <dd>{detail.firmware_required ? `${detail.firmware_required} or newer` : 'Not stated'}</dd>
        </div>
        {#each extraFacts as fact (fact.label)}
          <div>
            <dt>{fact.label}</dt>
            <dd>{fact.value}</dd>
          </div>
        {/each}
        {#if detail.platforms.length > 1}
          <div>
            <dt>Platforms</dt>
            <dd>{detail.platforms.map((p) => p.name).join(', ')}</dd>
          </div>
        {/if}
        {#if catalogMatch?.requires_license}
          <div>
            <dt>Licence key</dt>
            <dd>Required{catalogMatch.license_filename ? ` (${catalogMatch.license_filename})` : ''}</dd>
          </div>
        {/if}
        {#if catalogMatch?.declares_ai.length}
          <div>
            <dt>Disclosures</dt>
            <dd>Built with {catalogMatch.declares_ai.join(', ')}</dd>
          </div>
        {/if}
      </dl>
      {#if detail.dock_supported !== null || detail.link_port !== null || detail.sleep_supported !== null}
        <div class="cd-caps" aria-label="Supported features">
          <Badge tone={detail.dock_supported === true ? 'accent' : 'neutral'}>
            Dock: {detail.dock_supported === true ? 'Yes' : detail.dock_supported === false ? 'No' : '—'}
          </Badge>
          <Badge tone={detail.link_port === true ? 'accent' : 'neutral'}>
            Link port: {detail.link_port === true ? 'Yes' : detail.link_port === false ? 'No' : '—'}
          </Badge>
          <Badge tone={detail.sleep_supported === true ? 'accent' : 'neutral'}>
            Sleep: {detail.sleep_supported === true ? 'Yes' : detail.sleep_supported === false ? 'No' : '—'}
          </Badge>
        </div>
      {/if}
      {#if hardwareTargets.length}
        <h3 class="cd-subh">Hardware targets</h3>
        <ul class="cd-targets" aria-label="Hardware targets">
          {#each hardwareTargets as target (`${target.label}:${target.filename}`)}
            <li>
              <span>
                <strong>{target.label}</strong>
                <small><code>{target.filename}</code></small>
              </span>
              <Badge tone={target.present ? 'accent' : 'warn'}>
                {target.present ? 'Ready' : 'Missing'}
              </Badge>
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    <section class="cd-card" aria-labelledby="cd-notes-h">
      <div class="cd-card-head">
        <div class="cd-notes-title">
          <h2 id="cd-notes-h">Notes &amp; issues</h2>
          {#if openIssueCount > 0}
            <Badge tone="warn">{openIssueCount} open</Badge>
          {/if}
        </div>
        {#if !noteComposerOpen}
          <Button variant="secondary" size="xs" on:click={() => (noteComposerOpen = true)}>
            Add note
          </Button>
        {/if}
      </div>
      <p class="cd-muted">Saved locally on this computer to track bugs, regressions, or tested settings — never written to your card.</p>

      {#if noteComposerOpen}
        <form class="cd-note-form" on:submit|preventDefault={submitCoreNote}>
          <div class="cd-note-meta-bar">
            <div class="cd-note-kinds" role="group" aria-label="Entry type">
              <Button
                variant={noteKind === 'issue' ? 'primary' : 'ghost'}
                size="xs"
                on:click={() => (noteKind = 'issue')}
              >
                Issue
              </Button>
              <Button
                variant={noteKind === 'note' ? 'primary' : 'ghost'}
                size="xs"
                on:click={() => (noteKind = 'note')}
              >
                Note
              </Button>
            </div>
            {#if detail.version}
              <Badge tone="neutral">v{detail.version}</Badge>
            {/if}
          </div>
          <label class="sr" for="cd-note-input">Core note or issue for {detail.shortname || detail.id}</label>
          <textarea
            id="cd-note-input"
            rows="3"
            placeholder="Track an issue, regression, firmware quirk, or reminder for this core…"
            bind:value={noteDraft}
          ></textarea>
          <div class="cd-note-actions">
            <Button
              variant="ghost"
              size="xs"
              on:click={() => {
                noteComposerOpen = false;
                noteDraft = '';
              }}
            >
              Cancel
            </Button>
            <Button type="submit" variant="primary" size="xs" disabled={!noteDraft.trim()}>
              Save note
            </Button>
          </div>
        </form>
      {/if}

      {#if !coreNotes.length && !noteComposerOpen}
        <EmptyState
          compact={true}
          dashed={false}
          icon="folder"
          title="No notes or issues yet"
          description="Keep host-local notes about bugs, version regressions, or settings for this core."
          className="cd-notes-empty"
        />
      {:else if coreNotes.length}
        <ul class="cd-notes-list" aria-label="Core notes and issues">
          {#each coreNotes as n (n.id)}
            <li class:resolved={n.resolved}>
              {#if editingNoteId === n.id}
                <div class="cd-note-form">
                  <div class="cd-note-kinds" role="group" aria-label="Entry type">
                    <Button
                      variant={editKind === 'issue' ? 'primary' : 'ghost'}
                      size="xs"
                      on:click={() => (editKind = 'issue')}
                    >
                      Issue
                    </Button>
                    <Button
                      variant={editKind === 'note' ? 'primary' : 'ghost'}
                      size="xs"
                      on:click={() => (editKind = 'note')}
                    >
                      Note
                    </Button>
                  </div>
                  <textarea rows="3" bind:value={editDraft}></textarea>
                  <div class="cd-note-actions">
                    <Button variant="ghost" size="xs" on:click={() => (editingNoteId = null)}>Cancel</Button>
                    <Button
                      variant="primary"
                      size="xs"
                      disabled={!editDraft.trim()}
                      on:click={() => saveEditCoreNote(n.id)}
                    >
                      Save
                    </Button>
                  </div>
                </div>
              {:else}
                <div class="cd-note-top">
                  <div class="cd-note-badges">
                    <Badge tone={n.resolved ? 'neutral' : n.kind === 'issue' ? 'warn' : 'accent'}>
                      {n.resolved ? 'Resolved' : n.kind === 'issue' ? 'Issue' : 'Note'}
                    </Badge>
                    {#if n.version}
                      <Badge>v{n.version.replace(/^v/i, '')}</Badge>
                    {/if}
                  </div>
                  <small>{whenNoteDate(n.updatedAt)}</small>
                </div>
                <p class="cd-note-body">{n.text}</p>
                <div class="cd-note-foot">
                  {#if n.kind === 'issue'}
                    <Button variant="ghost" size="xs" on:click={() => toggleCoreNoteResolved(notesKey, n.id)}>
                      {n.resolved ? 'Reopen' : 'Mark resolved'}
                    </Button>
                  {/if}
                  <Button variant="ghost" size="xs" on:click={() => startEditCoreNote(n.id, n.text, n.kind)}>
                    Edit
                  </Button>
                  <Button variant="danger" size="xs" on:click={() => deleteCoreNote(notesKey, n.id)}>
                    Delete
                  </Button>
                </div>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    {#if capabilities.can_remove}
      <section class="cd-card cd-danger-card" aria-labelledby="cd-rm-h">
        <h2 id="cd-rm-h">Remove from card</h2>
        <p class="cd-muted">Everything removed is backed up outside the card first.</p>
        {#if removeError}<p class="cd-err" role="alert">{removeError}</p>{/if}
        {#if gbRemovePlan}
          <div class="cd-rm-plan" role="region" aria-label="Remove core review">
            <strong>Remove {detail.shortname || detail.id}?</strong>
            <p>
              Removes {plural(gbRemovePlan.files_to_remove.length, 'core file')} from <code>/cores/{detail.id}</code>. Saves and ROMs elsewhere are left untouched.
            </p>
            <div class="cd-rm-btns">
              <Button variant="danger-solid" size="sm" disabled={removeBusy} on:click={confirmRemove}>
                {removeBusy ? 'Removing…' : 'Remove core'}
              </Button>
              <Button variant="ghost" size="sm" disabled={removeBusy} on:click={() => (gbRemovePlan = null)}>
                Cancel
              </Button>
            </div>
          </div>
        {:else if removePlan}
          <div class="cd-rm-plan" role="region" aria-label="Remove core review">
            <strong>Remove {detail.shortname || detail.id}?</strong>
            <p>
              Removes {plural(removePlan.files_to_remove, 'file')} ({size(removePlan.bytes_to_remove)}).
            </p>
            {#if !removePlan.platform_shared && removePlan.platform}
              <label class="cd-rm-opt">
                <input
                  type="checkbox"
                  checked={removeMedia}
                  disabled={removeBusy}
                  on:change={toggleRemoveMedia}
                />
                <span>
                  This is the last {primaryPlatform?.name || removePlan.platform} core on this card. Also remove ROMs and files in <code>Assets/{removePlan.platform}/common</code>.
                </span>
              </label>
            {/if}
            <div class="cd-rm-btns">
              <Button variant="danger-solid" size="sm" disabled={removeBusy} on:click={confirmRemove}>
                {removeBusy ? 'Removing…' : 'Remove core'}
              </Button>
              <Button
                variant="ghost"
                size="sm"
                disabled={removeBusy}
                on:click={() => {
                  removePlan = null;
                  removeMedia = false;
                }}
              >
                Cancel
              </Button>
            </div>
          </div>
        {:else}
          <div>
            <Button variant="danger" size="sm" disabled={removeBusy} on:click={() => startRemove(false)}>
              {removeBusy ? 'Planning…' : 'Remove core…'}
            </Button>
          </div>
        {/if}
      </section>
    {/if}
  </div>
</div>

{#if lightboxIndex !== null && gallery.length}
  <Lightbox
    items={gallery}
    bind:index={lightboxIndex}
    label={detail.shortname || detail.id}
    on:close={() => (lightboxIndex = null)}
  />
{/if}

{#if showVersionSheet && catalogMatch}
  <Modal
    eyebrow="CORE VERSION"
    title={versionActionLabel}
    ariaLabel={`Change version for ${detail.shortname || detail.id}`}
    size="md"
    on:close={() => (showVersionSheet = false)}
  >
    {#key `${catalogMatch.id}|${chosenVersion}`}
      <CoreInstall
        coreId={catalogMatch.id}
        {card}
        version={chosenVersion === newestVer ? '' : chosenVersion}
        label={`Review ${versionActionLabel}`}
        on:installed={() => {
          showVersionSheet = false;
          showToast(`Updated ${detail.shortname || detail.id} to ${chosenVersion || newestVer}.`);
          onCoreUpdated();
        }}
      />
    {/key}
  </Modal>
{/if}

<style>
  .cd {
    display: grid;
    grid-template-columns: minmax(0, 1.35fr) minmax(280px, 0.95fr);
    gap: 16px;
    align-items: start;
  }
  .cd-main,
  .cd-side {
    display: grid;
    gap: 16px;
    min-width: 0;
  }
  .cd-card {
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    border-radius: 14px;
    padding: 18px 20px;
    display: grid;
    gap: 12px;
  }
  .cd-card h2 {
    margin: 0;
    font-size: 15px;
    color: var(--text-strong);
  }
  .cd-card-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
    flex-wrap: wrap;
  }
  .cd-title-row {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .cd-icon {
    flex: none;
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    background: var(--bg-elevated);
    border: 1px solid var(--border-subtle);
    border-radius: 10px;
    color: var(--accent);
    font-weight: 700;
  }
  .cd-icon:has(img) {
    background: var(--pocket-art-bg);
    overflow: hidden;
  }
  .cd-icon img {
    width: 34px;
    height: 34px;
    image-rendering: pixelated;
  }
  .cd-sub {
    margin: 2px 0 0;
    font-size: 12.5px;
    color: var(--text-muted);
  }
  .cd-desc {
    margin: 0;
    font-size: 13.5px;
    color: var(--text-secondary);
    line-height: 1.55;
  }
  .cd-muted {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-muted);
    line-height: 1.45;
  }
  .cd-facts {
    display: grid;
    gap: 9px;
    margin: 0;
  }
  .cd-facts > div {
    display: grid;
    grid-template-columns: 112px minmax(0, 1fr);
    gap: 10px;
    align-items: baseline;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--border-subtle);
  }
  .cd-facts > div:last-child {
    padding-bottom: 0;
    border-bottom: 0;
  }
  .cd-facts dt {
    font-size: 12px;
    color: var(--text-muted);
  }
  .cd-facts dd {
    margin: 0;
    font-size: 13px;
    color: var(--text);
    overflow-wrap: anywhere;
    line-height: 1.45;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .cd-link {
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  :global(.cd-copy) {
    padding: 2px 8px;
    font-size: 11px;
  }
  .cd-topics,
  .cd-caps,
  .cd-lib-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .cd-ver-row {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    align-items: center;
  }
  :global(.cd-ver-select) {
    flex: 1 1 200px;
    min-width: 0;
  }
  .cd-history {
    list-style: none;
    margin: 2px 0 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .cd-rel-item {
    border-radius: 10px;
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    overflow: hidden;
  }
  .cd-rel-item.expanded {
    border-color: var(--border);
  }
  .cd-rel-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
  }
  .cd-rel-toggle {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 7px;
    padding: 3px 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    text-align: left;
    cursor: pointer;
  }
  .cd-rel-toggle:hover strong {
    color: var(--accent);
  }
  .cd-rel-date,
  .cd-rel-dl {
    font-size: 11.5px;
    color: var(--text-muted);
  }
  .cd-rel-act {
    flex: none;
  }
  .cd-rel-body {
    padding: 10px 12px 12px 30px;
    border-top: 1px solid var(--border-subtle);
    background: var(--bg-card);
    display: grid;
    gap: 8px;
  }
  .cd-rel-title {
    margin: 0;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--text-strong);
  }
  .cd-rel-notes {
    font-size: 12.5px;
    color: var(--text-secondary);
    line-height: 1.5;
    white-space: pre-wrap;
    word-break: break-word;
  }
  .cd-rel-gh {
    justify-self: start;
    font-size: 12px;
  }
  .cd-ver-more {
    display: flex;
    justify-content: flex-start;
  }
  .cd-gal-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: 10px;
  }
  .cd-gal-item {
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 9px;
    overflow: hidden;
    background: #000;
    aspect-ratio: 4 / 3;
    cursor: pointer;
  }
  .cd-gal-item:hover {
    border-color: var(--accent);
  }
  .cd-gal-item img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .cd-art-card {
    padding: 0;
    overflow: hidden;
    gap: 0;
  }
  .art-wrap {
    background: #000;
    border-bottom: 1px solid var(--border-subtle);
  }
  .art-wrap.is-pocket-art {
    background: var(--pocket-art-bg);
  }
  .cd-banner {
    display: block;
    width: 100%;
    height: auto;
  }
  .cd-art-foot {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 14px;
    font-size: 12.5px;
    color: var(--text-muted);
  }
  .cd-rm-plan {
    padding: 12px 14px;
    border-radius: 10px;
    border: 1px solid var(--danger-border);
    background: var(--danger-bg);
    display: grid;
    gap: 8px;
  }
  .cd-rm-plan p {
    margin: 0;
    font-size: 12.5px;
    color: var(--danger-text);
    line-height: 1.5;
  }
  .cd-rm-opt {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    font-size: 12px;
    color: var(--warn-text);
    line-height: 1.45;
    cursor: pointer;
  }
  .cd-rm-opt input {
    margin-top: 2px;
    accent-color: var(--accent);
  }
  .cd-rm-btns {
    display: flex;
    gap: 8px;
  }
  .cd-subh {
    margin: 4px 0 0;
    font-size: 11px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-secondary);
  }
  .cd-targets {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }
  .cd-targets li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    padding: 7px 10px;
    border-radius: 8px;
    background: var(--bg-app);
    border: 1px solid var(--bg-hover);
    font-size: 12.5px;
  }
  .cd-targets small {
    display: block;
    font-size: 11px;
    color: var(--text-muted);
  }
  .cd-notes-title {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .cd-note-form {
    display: grid;
    gap: 8px;
  }
  .cd-note-form textarea {
    width: 100%;
    box-sizing: border-box;
    padding: 8px 10px;
    font: inherit;
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--text);
    background: var(--bg-input);
    border: 1px solid var(--border-strong);
    border-radius: 8px;
    resize: vertical;
  }
  .cd-note-meta-bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }
  .cd-note-kinds {
    display: flex;
    gap: 4px;
  }
  .cd-note-actions {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
  }
  :global(.cd-notes-empty) {
    padding: 12px 6px !important;
  }
  .cd-notes-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .cd-notes-list li {
    display: grid;
    gap: 6px;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
  }
  .cd-notes-list li.resolved {
    opacity: 0.72;
  }
  .cd-note-top {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }
  .cd-note-badges {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }
  .cd-note-top small {
    font-size: 11px;
    color: var(--text-muted);
  }
  .cd-note-body {
    margin: 0;
    font-size: 12.5px;
    color: var(--text);
    line-height: 1.5;
    white-space: pre-wrap;
    word-break: break-word;
  }
  .cd-notes-list li.resolved .cd-note-body {
    text-decoration: line-through;
    color: var(--text-muted);
  }
  .cd-note-foot {
    display: flex;
    justify-content: flex-end;
    gap: 4px;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
  }
  .cd-err {
    margin: 0;
    font-size: 12px;
    color: var(--danger-text);
  }
  code {
    font-size: 11.5px;
    background: var(--bg-input);
    border-radius: 5px;
    padding: 1px 5px;
    overflow-wrap: anywhere;
  }
  @media (max-width: 900px) {
    .cd {
      grid-template-columns: 1fr;
    }
  }
</style>
