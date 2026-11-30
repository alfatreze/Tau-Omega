<script lang="ts">
  /**
   * Full-width Core tab: combines all installed core facts (author, platform, hardware/requirements,
   * music library, artwork, safe core removal) with live Marketplace details (updates & version
   * history switcher, repository stars/downloads/license/topics, sponsor links, and screenshots).
   */
  import { modal } from './a11y';
  import { errorMessage } from './backend';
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

  $: versions = (() => {
    if (!catalogMatch) return [];
    const seen = new Set<string>();
    const list: { version: string; date: string; isNewest: boolean }[] = [];
    if (catalogMatch.version) {
      seen.add(catalogMatch.version);
      list.push({ version: catalogMatch.version, date: catalogMatch.release_date, isNewest: true });
    }
    for (const h of catalogMatch.history) {
      if (h.version && !seen.has(h.version)) {
        seen.add(h.version);
        list.push({ version: h.version, date: h.release_date, isNewest: false });
      }
    }
    return list;
  })();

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
              <span class="chip capable">{newestVer} available</span>
            {:else if newestVer && installedVer === newestVer}
              <span class="chip">Up to date</span>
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
                <button type="button" class="quiet cd-copy" on:click={() => copy(detail.url)}>
                  {copied ? 'Copied' : 'Copy'}
                </button>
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
            <span class="chip">{topic}</span>
          {/each}
        </div>
      {/if}
    </section>

    {#if versions.length > 0}
      <section class="cd-card" aria-labelledby="cd-ver-h">
        <div class="cd-card-head">
          <div>
            <h2 id="cd-ver-h">Version &amp; updates</h2>
            <p class="cd-muted">Update, switch versions, or reinstall from the Marketplace catalog.</p>
          </div>
          {#if hasUpdate}
            <span class="chip capable">{newestVer} available</span>
          {:else if newestVer && installedVer === newestVer}
            <span class="chip">Up to date</span>
          {/if}
        </div>
        <div class="cd-ver-row">
          <select aria-label="Choose core version" bind:value={chosenVersion}>
            {#each versions as v (v.version)}
              <option value={v.version}>
                {v.version}{v.date ? ` · ${v.date}` : ''}{v.isNewest ? ' (newest)' : ''}{v.version === installedVer ? ' · installed' : ''}
              </option>
            {/each}
          </select>
          <button
            type="button"
            class={selectedDiff > 0 ? 'primary' : 'quiet'}
            on:click={() => (showVersionSheet = true)}
          >
            {versionActionLabel}
          </button>
        </div>
        {#if versions.length > 1}
          <ul class="cd-history" aria-label="Release history">
            {#each versions.slice(0, 6) as rel (rel.version)}
              <li>
                <strong>{rel.version}</strong>
                <span>{rel.date || 'No date'}</span>
                {#if rel.version === installedVer}<span class="chip capable">Installed</span>{:else if rel.isNewest}<span class="chip">Latest</span>{/if}
              </li>
            {/each}
          </ul>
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
          <button type="button" class="primary" on:click={() => openLibrary(lib)}>Open library</button>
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
          <button type="button" class="quiet" on:click={() => openLibrary(lib)}>Use as the Library target</button>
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
          <button type="button" class="quiet" on:click={onOpenArtwork}>Change image…</button>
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
          <span class="chip" class:capable={detail.dock_supported === true}>
            Dock: {detail.dock_supported === true ? 'Yes' : detail.dock_supported === false ? 'No' : '—'}
          </span>
          <span class="chip" class:capable={detail.link_port === true}>
            Link port: {detail.link_port === true ? 'Yes' : detail.link_port === false ? 'No' : '—'}
          </span>
          <span class="chip" class:capable={detail.sleep_supported === true}>
            Sleep: {detail.sleep_supported === true ? 'Yes' : detail.sleep_supported === false ? 'No' : '—'}
          </span>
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
              <span class="chip" class:capable={target.present} class:warn={!target.present}>
                {target.present ? 'Ready' : 'Missing'}
              </span>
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
              <button type="button" class="primary danger" disabled={removeBusy} on:click={confirmRemove}>
                {removeBusy ? 'Removing…' : 'Remove core'}
              </button>
              <button type="button" class="quiet" disabled={removeBusy} on:click={() => (gbRemovePlan = null)}>
                Cancel
              </button>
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
              <button type="button" class="primary danger" disabled={removeBusy} on:click={confirmRemove}>
                {removeBusy ? 'Removing…' : 'Remove core'}
              </button>
              <button
                type="button"
                class="quiet"
                disabled={removeBusy}
                on:click={() => {
                  removePlan = null;
                  removeMedia = false;
                }}
              >
                Cancel
              </button>
            </div>
          </div>
        {:else}
          <div>
            <button type="button" class="danger-quiet" disabled={removeBusy} on:click={() => startRemove(false)}>
              {removeBusy ? 'Planning…' : 'Remove core…'}
            </button>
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
  <div class="cd-upd-backdrop" role="presentation" on:click={() => (showVersionSheet = false)}></div>
  <div
    class="cd-upd-sheet"
    role="dialog"
    aria-modal="true"
    aria-label={`Change version for ${detail.shortname || detail.id}`}
    use:modal
  >
    <div class="cd-upd-head">
      <div>
        <p class="eyebrow">CORE VERSION</p>
        <h3>{versionActionLabel}</h3>
      </div>
      <button type="button" class="quiet" aria-label="Close" on:click={() => (showVersionSheet = false)}>
        ✕
      </button>
    </div>
    <div class="cd-upd-body">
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
    </div>
  </div>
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
  .cd-icon img {
    width: 34px;
    height: 34px;
    image-rendering: pixelated;
    filter: var(--pocket-art-filter);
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
  .cd-copy {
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
  .cd-ver-row select {
    flex: 1 1 200px;
    min-width: 0;
    font: inherit;
    font-size: 13px;
    color: var(--text);
    background: var(--bg-input);
    border: 1px solid var(--border-strong);
    border-radius: 8px;
    padding: 8px 10px;
  }
  .cd-history {
    list-style: none;
    margin: 2px 0 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }
  .cd-history li {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 12.5px;
    padding: 6px 10px;
    border-radius: 8px;
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
  }
  .cd-history li span:first-of-type {
    color: var(--text-muted);
    margin-right: auto;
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
  .art-wrap.is-pocket-art .cd-banner {
    filter: var(--pocket-art-filter);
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
  .chip.warn {
    background: var(--warn-bg);
    color: var(--warn-text);
  }
  .danger-quiet {
    background: none;
    border: 1px solid var(--danger-border);
    color: var(--danger-text);
    border-radius: 8px;
    padding: 7px 12px;
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  .danger-quiet:hover {
    background: var(--danger-bg);
  }
  .cd-err {
    margin: 0;
    font-size: 12px;
    color: var(--danger-text);
  }
  .cd-upd-backdrop {
    position: fixed;
    inset: 0;
    background: var(--bg-backdrop);
    backdrop-filter: blur(4px);
    z-index: 65;
  }
  .cd-upd-sheet {
    position: fixed;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    width: min(640px, calc(100vw - 32px));
    max-height: min(86vh, 720px);
    display: flex;
    flex-direction: column;
    background: var(--bg-subtle);
    border: 1px solid var(--border-strong);
    border-radius: 14px;
    box-shadow: 0 24px 60px var(--shadow);
    z-index: 66;
    overflow: hidden;
  }
  .cd-upd-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
    padding: 16px 20px;
    border-bottom: 1px solid var(--border-subtle);
  }
  .cd-upd-head h3 {
    margin: 2px 0 0;
    font-size: 17px;
  }
  .cd-upd-body {
    padding: 16px 20px;
    overflow: auto;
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
