<script lang="ts">
  import { onMount } from 'svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import { Badge, Button, EmptyState, Icon, Select } from '@ui';
  import type {
    CardBindingRecord,
    DerivationRecipe,
    LibrarySourceConfig,
    OfflineIntentRecord,
    PatchPreview,
    SaveFormat,
    SaveSyncDirection,
    SaveSyncPlan,
    VaultItemRecord,
  } from './generated';
  import type { VaultIdentifyResult } from './tau-api';
  import {
    cardListBindings,
    librarySourcesDelete,
    librarySourcesList,
    librarySourcesUpsert,
    offlineIntentDismiss,
    offlineIntentList,
    offlineIntentQueue,
    rommConnectAndSync,
    saveSyncExecute,
    saveSyncPlan,
    vaultApplyPatch,
    vaultFilter1g1r,
    vaultIdentifyFile,
    vaultListDerivations,
    vaultListItems,
    vaultPreviewPatch,
    vaultScanSource,
  } from './tau-api';
  import { cardBindingStore, refreshOfflineReconcile } from './systemStore';
  import { errorMessage } from './backend';

  let sources: LibrarySourceConfig[] = [];
  let items: VaultItemRecord[] = [];
  let derivations: DerivationRecipe[] = [];
  let loading = false;
  let scanning = false;
  let computeHashes = false;
  let notice = '';

  let platformFilter = 'all';
  let query = '';
  let selectedRel = '';

  let identifying = false;
  let identifyResult: VaultIdentifyResult | null = null;
  let patchPath = '';
  let patchOutputName = '';
  let patchPreview: PatchPreview | null = null;
  let patching = false;
  let patchNotice = '';

  let showRommForm = false;
  let rommName = 'Home RomM';
  let rommUrl = '';
  let rommUser = '';
  let rommToken = '';
  let rommBusy = false;
  let rommNotice = '';

  let use1g1r = false;
  let regionPriorityText = 'USA, World, Europe, Japan';
  let oneG1rKeptSet: Set<string> | null = null;
  let oneG1rSummary = '';

  let saveCardPath = '/Volumes/Pocket';
  let saveCardFormat: SaveFormat = 'raw_sav';
  let saveVaultFormat: SaveFormat = 'srm';
  let savePlanResult: SaveSyncPlan | null = null;
  let saveBusy = false;
  let saveNotice = '';

  let bindings: CardBindingRecord[] = [];
  let queuedIntents: OfflineIntentRecord[] = [];
  let selectedBindingKey = '';
  let intentDestRel = '';
  let lastIntentDefaultKey = '';
  let intentBusy = false;
  let intentNotice = '';

  function fileNameOnly(p: string): string {
    return p.split(/[/\\]/).filter(Boolean).pop() ?? p;
  }

  function defaultDestForBinding(binding: CardBindingRecord | null | undefined, item: VaultItemRecord | null | undefined): string {
    if (!item) return '';
    const fname = fileNameOnly(item.rel_path);
    const plat = (item.platform_id ?? '').trim() || 'common';
    const hwId = (binding?.hardware_id ?? 'analogue_pocket').trim();
    if (hwId === 'dspico') {
      return plat === 'nds' || plat === 'common' ? `roms/nds/${fname}` : `roms/${plat}/${fname}`;
    }
    if (hwId === 'game_bub') {
      return `roms/${plat}/${fname}`;
    }
    return `Assets/${plat}/common/${fname}`;
  }

  $: activeBinding = bindings.find((b) => b.card_key === selectedBindingKey) ?? bindings[0] ?? null;

  async function queueItemToCard(item: VaultItemRecord) {
    if (!activeBinding) return;
    const dest = intentDestRel.trim();
    if (!dest) {
      intentNotice = 'Enter a destination path on the SD card.';
      return;
    }
    intentBusy = true;
    intentNotice = '';
    try {
      const sourcePath = absPathFor(item);
      const rec = await offlineIntentQueue({
        cardKey: activeBinding.card_key,
        cardLabel: activeBinding.card_label || fileNameOnly(activeBinding.card_key),
        targetId: activeBinding.hardware_id,
        opKind: 'copy_to_card',
        title: item.canonical_title ?? item.title ?? fileNameOnly(item.rel_path),
        sourcePath,
        destRelPath: dest,
      });
      queuedIntents = await offlineIntentList(null, false);
      if ($cardBindingStore?.card_key === rec.card_key) {
        await refreshOfflineReconcile(rec.card_key);
      }
      intentNotice = `Queued "${rec.title}" -> ${rec.dest_rel_path} for ${rec.card_label}.`;
    } catch (err) {
      intentNotice = `Could not queue offline intent: ${errorMessage(err)}`;
    } finally {
      intentBusy = false;
    }
  }

  async function dismissQueuedIntent(intent: OfflineIntentRecord) {
    intentBusy = true;
    intentNotice = '';
    try {
      await offlineIntentDismiss(intent.id);
      queuedIntents = await offlineIntentList(null, false);
      if ($cardBindingStore?.card_key === intent.card_key) {
        await refreshOfflineReconcile(intent.card_key);
      }
    } catch (err) {
      intentNotice = `Could not dismiss intent: ${errorMessage(err)}`;
    } finally {
      intentBusy = false;
    }
  }

  async function loadAll() {
    loading = true;
    notice = '';
    try {
      const [srcs, vaultRows, drvs, cardRows, intentRows] = await Promise.all([
        librarySourcesList(),
        vaultListItems(null, null),
        vaultListDerivations(null),
        cardListBindings().catch(() => [] as CardBindingRecord[]),
        offlineIntentList(null, false).catch(() => [] as OfflineIntentRecord[]),
      ]);
      sources = srcs ?? [];
      items = vaultRows ?? [];
      derivations = drvs ?? [];
      bindings = cardRows ?? [];
      queuedIntents = intentRows ?? [];
      if (bindings.length > 0 && !bindings.some((b) => b.card_key === selectedBindingKey)) {
        selectedBindingKey = bindings[0].card_key;
      }
    } catch (err) {
      notice = `Could not load library vault: ${errorMessage(err)}`;
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void loadAll();
  });

  async function addLocalFolder() {
    try {
      const picked = await open({ directory: true, multiple: false, title: 'Select Local ROM Vault Folder' });
      const folder = typeof picked === 'string' ? picked : null;
      if (!folder) return;
      const folderName = folder.split('/').filter(Boolean).pop() ?? 'Local Vault';
      const id = `local-${folderName.toLowerCase().replace(/[^a-z0-9]+/g, '-')}-${Date.now().toString(36)}`;
      const cfg: LibrarySourceConfig = {
        id,
        kind: 'local_vault',
        name: folderName,
        location: folder,
        enabled: true,
        capabilities: {
          offline_available: true,
          supports_collections: true,
          supports_saves_sync: true,
          requires_auth: false,
        },
      };
      await librarySourcesUpsert(cfg);
      await loadAll();
      await scanSource(cfg.id);
    } catch (err) {
      notice = `Could not add folder: ${errorMessage(err)}`;
    }
  }

  async function removeSource(id: string) {
    try {
      await librarySourcesDelete(id);
      await loadAll();
    } catch (err) {
      notice = `Could not remove source: ${errorMessage(err)}`;
    }
  }

  async function scanSource(sourceId: string) {
    scanning = true;
    notice = '';
    try {
      const scanned = await vaultScanSource(sourceId, computeHashes);
      await loadAll();
      notice = `Scanned ${scanned.length} item${scanned.length === 1 ? '' : 's'} into the local vault.`;
    } catch (err) {
      notice = `Scan failed: ${errorMessage(err)}`;
    } finally {
      scanning = false;
    }
  }

  $: platforms = (() => {
    const set = new Set<string>();
    for (const it of items) {
      if (it.platform_id) set.add(it.platform_id);
    }
    return ['all', ...[...set].sort()];
  })();

  $: filteredItems = items.filter((it) => {
    if (use1g1r && oneG1rKeptSet && !oneG1rKeptSet.has(`${it.source_id}:${it.rel_path}`)) return false;
    if (platformFilter !== 'all' && it.platform_id !== platformFilter) return false;
    const q = query.trim().toLowerCase();
    if (!q) return true;
    return (
      it.title.toLowerCase().includes(q) ||
      it.rel_path.toLowerCase().includes(q) ||
      (it.canonical_title ?? '').toLowerCase().includes(q)
    );
  });

  async function toggle1g1r() {
    use1g1r = !use1g1r;
    if (!use1g1r) {
      oneG1rKeptSet = null;
      oneG1rSummary = '';
      return;
    }
    const regions = regionPriorityText
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);
    try {
      const res = await vaultFilter1g1r(null, {
        region_priority: regions.length ? regions : ['USA', 'World', 'Europe', 'Japan'],
        prefer_latest_revision: true,
        exclude_demos: true,
        exclude_betas: true,
        exclude_protos: true,
        exclude_unlicensed: true,
      });
      oneG1rKeptSet = new Set(res.kept_items.map((x) => `${x.source_id}:${x.rel_path}`));
      oneG1rSummary = `1G1R active: keeping ${res.kept_count} of ${res.total_count} ROMs`;
    } catch (err) {
      use1g1r = false;
      notice = `Could not apply 1G1R filter: ${errorMessage(err)}`;
    }
  }

  async function connectRomm() {
    if (!rommUrl.trim()) {
      rommNotice = 'Enter a RomM server URL (http:// or https://).';
      return;
    }
    rommBusy = true;
    rommNotice = '';
    try {
      const cleanName = rommName.trim() || 'RomM Server';
      const id = `romm-${cleanName.toLowerCase().replace(/[^a-z0-9]+/g, '-')}`;
      const res = await rommConnectAndSync({
        sourceId: id,
        name: cleanName,
        baseUrl: rommUrl.trim(),
        username: rommUser.trim() || null,
        secretToken: rommToken.trim() || null,
      });
      rommNotice = `Connected to ${res.source.name}: ${res.items_synced} items across ${res.platforms_count} platforms.`;
      rommToken = '';
      showRommForm = false;
      await loadAll();
    } catch (err) {
      rommNotice = `RomM sync failed: ${errorMessage(err)}`;
    } finally {
      rommBusy = false;
    }
  }

  function saveStemFor(item: VaultItemRecord): string {
    const file = item.rel_path.split('/').pop() ?? item.title;
    return file.replace(/\.[^.]+$/, '');
  }

  async function runSaveSyncPreview(item: VaultItemRecord) {
    saveBusy = true;
    saveNotice = '';
    try {
      const stem = saveStemFor(item);
      const ext = saveCardFormat === 'srm' ? 'srm' : saveCardFormat === 'm3_fixed512_k' ? '0' : 'sav';
      const vext = saveVaultFormat === 'srm' ? 'srm' : saveVaultFormat === 'm3_fixed512_k' ? '0' : 'sav';
      savePlanResult = await saveSyncPlan({
        gameKey: `${item.platform_id ?? 'rom'}:${stem}`,
        targetId: 'active_card',
        cardPath: saveCardPath,
        cardSavePath: `${saveCardPath.replace(/\/+$/, '')}/saves/${stem}.${ext}`,
        vaultSavePath: `~/ROMs/saves/${stem}.${vext}`,
        cardFormat: saveCardFormat,
        vaultFormat: saveVaultFormat,
      });
    } catch (err) {
      saveNotice = `Could not inspect saves: ${errorMessage(err)}`;
    } finally {
      saveBusy = false;
    }
  }

  async function runSaveSync(item: VaultItemRecord, direction: SaveSyncDirection) {
    saveBusy = true;
    saveNotice = '';
    try {
      const stem = saveStemFor(item);
      const ext = saveCardFormat === 'srm' ? 'srm' : saveCardFormat === 'm3_fixed512_k' ? '0' : 'sav';
      const vext = saveVaultFormat === 'srm' ? 'srm' : saveVaultFormat === 'm3_fixed512_k' ? '0' : 'sav';
      savePlanResult = await saveSyncExecute({
        gameKey: `${item.platform_id ?? 'rom'}:${stem}`,
        targetId: 'active_card',
        cardPath: saveCardPath,
        cardSavePath: `${saveCardPath.replace(/\/+$/, '')}/saves/${stem}.${ext}`,
        vaultSavePath: `~/ROMs/saves/${stem}.${vext}`,
        cardFormat: saveCardFormat,
        vaultFormat: saveVaultFormat,
        direction,
      });
      saveNotice = savePlanResult.note;
    } catch (err) {
      saveNotice = `Save sync failed: ${errorMessage(err)}`;
    } finally {
      saveBusy = false;
    }
  }

  $: if (filteredItems.length && !filteredItems.some((i) => `${i.source_id}:${i.rel_path}` === selectedRel)) {
    selectedRel = `${filteredItems[0].source_id}:${filteredItems[0].rel_path}`;
    identifyResult = null;
    patchPreview = null;
    patchNotice = '';
  }

  $: activeItem =
    filteredItems.find((i) => `${i.source_id}:${i.rel_path}` === selectedRel) ?? filteredItems[0] ?? null;

  $: {
    const itemKey = activeItem ? `${activeItem.source_id}:${activeItem.rel_path}` : '';
    const nextDefaultKey = `${itemKey}|${activeBinding?.card_key ?? ''}`;
    if (nextDefaultKey !== lastIntentDefaultKey) {
      lastIntentDefaultKey = nextDefaultKey;
      intentDestRel = defaultDestForBinding(activeBinding, activeItem);
      intentNotice = '';
    }
  }

  function absPathFor(item: VaultItemRecord): string {
    const src = sources.find((s) => s.id === item.source_id);
    if (!src) return item.rel_path;
    return `${src.location.replace(/\/+$/, '')}/${item.rel_path.replace(/^\/+/, '')}`;
  }

  async function verifyIdentity(item: VaultItemRecord) {
    identifying = true;
    identifyResult = null;
    try {
      identifyResult = await vaultIdentifyFile(absPathFor(item), item.platform_id, null);
    } catch (err) {
      notice = `Hash check failed: ${errorMessage(err)}`;
    } finally {
      identifying = false;
    }
  }

  async function choosePatchFile() {
    try {
      const picked = await open({
        directory: false,
        multiple: false,
        title: 'Choose IPS, BPS, or UPS patch file',
      });
      if (typeof picked === 'string') {
        patchPath = picked;
        patchPreview = null;
        patchNotice = '';
      }
    } catch (err) {
      patchNotice = `Could not pick patch: ${errorMessage(err)}`;
    }
  }

  async function runPatchPreview(item: VaultItemRecord) {
    if (!patchPath.trim()) {
      patchNotice = 'Select or enter an IPS, BPS, or UPS patch path first.';
      return;
    }
    patching = true;
    patchNotice = '';
    try {
      const prev = await vaultPreviewPatch(absPathFor(item), patchPath.trim());
      patchPreview = prev;
      patchOutputName = prev.suggested_output_name;
      if (prev.warning) patchNotice = prev.warning;
    } catch (err) {
      patchPreview = null;
      patchNotice = `Preview failed: ${errorMessage(err)}`;
    } finally {
      patching = false;
    }
  }

  async function runApplyPatch(item: VaultItemRecord) {
    if (!patchPath.trim()) return;
    patching = true;
    patchNotice = '';
    try {
      const full = absPathFor(item);
      const outDir = full.includes('/') ? full.slice(0, full.lastIndexOf('/')) : null;
      const recipe = await vaultApplyPatch({
        baseRomPath: full,
        patchPath: patchPath.trim(),
        outputDir: outDir,
        outputName: patchOutputName.trim() || null,
      });
      patchNotice = `Created patched ROM (${recipe.output_crc32}). Original ROM untouched.`;
      await loadAll();
    } catch (err) {
      patchNotice = `Patch failed: ${errorMessage(err)}`;
    } finally {
      patching = false;
    }
  }

  function fmtBytes(bytes: number): string {
    if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
    if (bytes >= 1e6) return `${(bytes / 1e6).toFixed(1)} MB`;
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }
</script>

<section class="page libv" aria-labelledby="libv-title">
  <header class="libv-head">
    <div>
      <p class="eyebrow">SELF-CONTAINED LOCAL VAULT · PLUGGABLE ADAPTERS</p>
      <h1 id="libv-title">Library</h1>
      <p class="lede">Browse your host ROM vault offline, inspect headerless hashes &amp; No-Intro matches, and create non-destructive patched ROMs.</p>
    </div>
    <div class="libv-actions">
      <Button variant="secondary" on:click={addLocalFolder}>
        <Icon name="folder" size={14} />
        Add vault folder
      </Button>
      <Button variant="ghost" on:click={() => loadAll()} disabled={loading}>
        <Icon name="arrow-clockwise" size={14} />
        Refresh
      </Button>
    </div>
  </header>

  <section class="libv-sources" aria-label="Configured library sources">
    {#each sources as src (src.id)}
      <div class="src-card">
        <div class="src-info">
          <div class="src-title">
            <Icon name="hard-drive" size={15} />
            <strong>{src.name}</strong>
            <Badge tone="accent" size="sm">{src.kind === 'local_vault' ? 'Local Vault' : src.kind}</Badge>
          </div>
          <small class="mono">{src.location}</small>
        </div>
        <div class="src-ctrls">
          <label class="hash-toggle">
            <input type="checkbox" bind:checked={computeHashes} />
            <span>Compute hashes</span>
          </label>
          <Button variant="secondary" size="sm" on:click={() => scanSource(src.id)} disabled={scanning}>
            {scanning ? 'Scanning…' : 'Scan'}
          </Button>
          {#if sources.length > 1}
            <Button variant="ghost" size="sm" ariaLabel={`Remove ${src.name}`} on:click={() => removeSource(src.id)}>
              <Icon name="trash" size={13} />
            </Button>
          {/if}
        </div>
      </div>
    {/each}
    <div class="src-card src-remote-hint">
      <div class="src-info">
        <div class="src-title">
          <Icon name="info" size={15} />
          <strong>RomM Server Adapter</strong>
          <Badge tone="accent" size="sm">D-030</Badge>
        </div>
        <small>Optionally connect a self-hosted RomM server; API tokens stay in OS Keychain.</small>
      </div>
      <div class="src-ctrls">
        <Button variant="secondary" size="sm" on:click={() => (showRommForm = !showRommForm)}>
          {showRommForm ? 'Close RomM form' : 'Connect RomM'}
        </Button>
      </div>
    </div>
  </section>

  {#if showRommForm}
    <section class="libv-card romm-form" aria-label="Connect RomM server">
      <div class="libv-card-head">
        <h3>Connect self-hosted RomM server</h3>
        <Badge tone="info" size="sm">Credentials stored in OS Keychain</Badge>
      </div>
      <div class="romm-grid">
        <label>
          <span>Server label</span>
          <input type="text" aria-label="RomM server label" bind:value={rommName} placeholder="Home RomM" />
        </label>
        <label>
          <span>Server URL</span>
          <input type="text" aria-label="RomM server URL" bind:value={rommUrl} placeholder="https://romm.local" />
        </label>
        <label>
          <span>Username (optional)</span>
          <input type="text" aria-label="RomM username" bind:value={rommUser} placeholder="abel" />
        </label>
        <label>
          <span>API token / password</span>
          <input type="password" aria-label="RomM API token" bind:value={rommToken} placeholder="Stored in Keychain only" />
        </label>
      </div>
      <div class="romm-actions">
        <Button variant="primary" size="sm" disabled={rommBusy} on:click={connectRomm}>
          {rommBusy ? 'Syncing…' : 'Sync RomM library'}
        </Button>
        {#if rommNotice}<span class="libv-notice" role="status">{rommNotice}</span>{/if}
      </div>
    </section>
  {:else if rommNotice}
    <p class="libv-notice" role="status">{rommNotice}</p>
  {/if}

  {#if notice}
    <p class="libv-notice" role="status">{notice}</p>
  {/if}

  {#if items.length}
    <div class="libv-toolbar">
      <div class="libv-chips" role="group" aria-label="Platform filter">
        {#each platforms as plat}
          <button
            class:on={platformFilter === plat}
            aria-pressed={platformFilter === plat}
            on:click={() => (platformFilter = plat)}
          >
            {plat === 'all' ? `All (${items.length})` : plat.toUpperCase()}
          </button>
        {/each}
      </div>
      <div class="libv-toolbar-right">
        <Button variant={use1g1r ? 'primary' : 'secondary'} size="sm" ariaPressed={use1g1r} on:click={toggle1g1r}>
          {use1g1r ? '1G1R On' : '1G1R Filter'}
        </Button>
        <div class="libv-search">
          <Icon name="magnifying-glass" size={14} />
          <input
            type="search"
            aria-label="Search library"
            placeholder="Search games or filenames…"
            bind:value={query}
          />
        </div>
      </div>
    </div>
    {#if oneG1rSummary}
      <p class="libv-notice" data-testid="one-g1r-summary">{oneG1rSummary} · Priorities: <code>{regionPriorityText}</code></p>
    {/if}

    <div class="libv-grid">
      <ul class="libv-list" aria-label="Vault games">
        {#each filteredItems as it (`${it.source_id}:${it.rel_path}`)}
          {@const key = `${it.source_id}:${it.rel_path}`}
          <li>
            <button
              class="libv-row"
              class:cur={activeItem && `${activeItem.source_id}:${activeItem.rel_path}` === key}
              on:click={() => {
                selectedRel = key;
                identifyResult = null;
                patchPreview = null;
                patchNotice = '';
              }}
            >
              <div class="libv-row-top">
                <strong>{it.canonical_title ?? it.title}</strong>
                {#if it.platform_id}
                  <Badge tone="neutral" size="sm">{it.platform_id.toUpperCase()}</Badge>
                {/if}
              </div>
              <small>
                {fmtBytes(it.bytes)}
                {it.region ? ` · ${it.region}` : ''}
                {it.dat_verified ? ' · DAT verified' : ''}
              </small>
            </button>
          </li>
        {:else}
          <li class="libv-empty-filter">No games match your current search or filter.</li>
        {/each}
      </ul>

      {#if activeItem}
        <article class="libv-detail" aria-labelledby="libv-detail-title">
          <div class="libv-detail-head">
            <div>
              <p class="eyebrow">{(activeItem.platform_id ?? 'rom').toUpperCase()} · LOCAL VAULT</p>
              <h2 id="libv-detail-title">{activeItem.canonical_title ?? activeItem.title}</h2>
              <p class="mono sub-path">{activeItem.rel_path}</p>
            </div>
            <Badge tone={activeItem.dat_verified || identifyResult?.dat_match?.verified ? 'accent' : 'neutral'} size="md">
              {activeItem.dat_verified || identifyResult?.dat_match?.verified ? 'Hash verified' : 'Filename grouped'}
            </Badge>
          </div>

          <div class="libv-card">
            <div class="libv-card-head">
              <h3>Layer-2 content identity</h3>
              <Button variant="secondary" size="sm" on:click={() => verifyIdentity(activeItem)} disabled={identifying}>
                {identifying ? 'Hashing…' : 'Verify hash'}
              </Button>
            </div>
            <dl class="libv-facts">
              <div>
                <dt>Hash method</dt>
                <dd>{identifyResult?.identity.hash_method ?? activeItem.hash_method ?? 'Not scanned yet'}</dd>
              </div>
              <div>
                <dt>Normalized CRC32</dt>
                <dd class="mono">{identifyResult?.identity.normalized_crc32 ?? activeItem.normalized_crc32 ?? '—'}</dd>
              </div>
              <div>
                <dt>Normalized SHA-256</dt>
                <dd class="mono">{(identifyResult?.identity.normalized_sha256 ?? activeItem.normalized_sha256 ?? '—').slice(0, 16)}{activeItem.normalized_sha256 || identifyResult ? '…' : ''}</dd>
              </div>
              <div>
                <dt>Canonical DAT title</dt>
                <dd>{identifyResult?.dat_match?.canonical_title ?? activeItem.canonical_title ?? 'Unverified locally'}</dd>
              </div>
            </dl>
          </div>

          <div class="libv-card">
            <div class="libv-card-head">
              <h3>Non-destructive ROM patcher (IPS / BPS / UPS)</h3>
              <Badge tone="info" size="sm">Base ROM never modified</Badge>
            </div>
            <div class="patch-form">
              <div class="patch-row">
                <input
                  type="text"
                  aria-label="Patch file path"
                  placeholder="Path to .ips, .bps, or .ups patch…"
                  bind:value={patchPath}
                />
                <Button variant="secondary" size="sm" on:click={choosePatchFile}>Browse…</Button>
                <Button variant="secondary" size="sm" on:click={() => runPatchPreview(activeItem)} disabled={patching}>
                  Preview
                </Button>
              </div>
              {#if patchPreview}
                <div class="patch-preview">
                  <p>
                    Format: <strong>{patchPreview.format.toUpperCase()}</strong> ·
                    Base CRC32: <code>{patchPreview.base_crc32}</code> ·
                    Expected output: <strong>{patchPreview.expected_output_bytes ? fmtBytes(patchPreview.expected_output_bytes) : 'Unknown'}</strong>
                  </p>
                  <div class="patch-row">
                    <input
                      type="text"
                      aria-label="Patched output filename"
                      bind:value={patchOutputName}
                    />
                    <Button variant="primary" size="sm" disabled={patching || !patchPreview.supported} on:click={() => runApplyPatch(activeItem)}>
                      {patching ? 'Creating…' : 'Create patched ROM'}
                    </Button>
                  </div>
                </div>
              {/if}
              {#if patchNotice}
                <p class="libv-notice" role="status">{patchNotice}</p>
              {/if}
            </div>
          </div>

          {#if derivations.length}
            <div class="libv-card">
              <h3>Recent patched derivations</h3>
              <ul class="drv-list">
                {#each derivations.slice(0, 5) as d (d.id)}
                  <li>
                    <strong>{d.output_rel.split('/').pop()}</strong>
                    <small class="mono">{d.patch_format.toUpperCase()} · {d.patch_name} · CRC32 {d.output_crc32}</small>
                  </li>
                {/each}
              </ul>
            </div>
          {/if}

          <div class="libv-card" data-testid="save-sync-card">
            <div class="libv-card-head">
              <h3>3-Way Cross-Device Save Sync</h3>
              {#if savePlanResult}
                <Badge tone={savePlanResult.state === 'in_sync' ? 'accent' : savePlanResult.state === 'conflict' ? 'warn' : 'info'} size="sm">
                  {savePlanResult.state}
                </Badge>
              {/if}
            </div>
            <div class="save-sync-row">
              <label>
                <span>Card save format</span>
                <Select bind:value={saveCardFormat} aria-label="Card save format">
                  <option value="raw_sav">Raw .sav</option>
                  <option value="srm">EverDrive / RetroArch .srm</option>
                  <option value="m3_fixed512_k">M3 Sakura 512 KiB (.0)</option>
                </Select>
              </label>
              <label>
                <span>Vault save format</span>
                <Select bind:value={saveVaultFormat} aria-label="Vault save format">
                  <option value="srm">.srm</option>
                  <option value="raw_sav">.sav</option>
                </Select>
              </label>
              <Button variant="secondary" size="sm" disabled={saveBusy} on:click={() => runSaveSyncPreview(activeItem)}>
                Preview save sync
              </Button>
            </div>
            {#if savePlanResult}
              <p class="patch-preview">{savePlanResult.note}</p>
              <div class="romm-actions">
                <Button variant="secondary" size="sm" disabled={saveBusy} on:click={() => runSaveSync(activeItem, 'card_to_vault')}>
                  Copy Card → Vault
                </Button>
                <Button variant="primary" size="sm" disabled={saveBusy} on:click={() => runSaveSync(activeItem, 'vault_to_card')}>
                  Deploy Vault → Card
                </Button>
              </div>
            {/if}
            {#if saveNotice}<p class="libv-notice" role="status">{saveNotice}</p>{/if}
          </div>

          <div class="libv-card" data-testid="offline-intent-queue-card">
            <div class="libv-card-head">
              <h3>Queue for bound SD card (Offline Intent)</h3>
              {#if activeBinding}
                <Badge tone="neutral">{activeBinding.hardware_id}</Badge>
              {/if}
            </div>
            {#if bindings.length === 0}
              <p class="libv-notice">
                No bound SD cards yet. Bind a card from the Cards workspace first so you can queue transfers while it is unplugged.
              </p>
            {:else}
              <div class="save-sync-row">
                <label>
                  <span>Target SD card</span>
                  <Select bind:value={selectedBindingKey} aria-label="Target bound SD card">
                    {#each bindings as b (b.card_key)}
                      <option value={b.card_key}>{b.card_label || fileNameOnly(b.card_key)} ({b.hardware_id})</option>
                    {/each}
                  </Select>
                </label>
                <label class="intent-dest-label">
                  <span>Destination path on card</span>
                  <input
                    type="text"
                    bind:value={intentDestRel}
                    aria-label="Destination path on card"
                    placeholder="Assets/gba/common/game.gba"
                  />
                </label>
                <Button variant="primary" size="sm" disabled={intentBusy || !intentDestRel.trim()} on:click={() => queueItemToCard(activeItem)}>
                  {intentBusy ? 'Queueing…' : 'Queue to card'}
                </Button>
              </div>
              {#if intentNotice}<p class="libv-notice" role="status">{intentNotice}</p>{/if}
            {/if}
          </div>
        </article>
      {/if}
    </div>
  {:else if !loading}
    <EmptyState
      icon="hard-drive"
      title="Your local library vault is empty"
      description="Add a local ROM folder above and scan it to browse and hash-verify games offline—no SD card needed."
    >
      <Button variant="primary" on:click={addLocalFolder}>Add vault folder</Button>
    </EmptyState>
  {/if}

  {#if queuedIntents.length > 0}
    <section class="libv-card" data-testid="offline-intent-queue-list" aria-label="Queued offline intents">
      <div class="libv-card-head">
        <h3>Queued Offline Intents</h3>
        <Badge tone="accent">{queuedIntents.length} queued</Badge>
      </div>
      <ul class="intent-queue-list">
        {#each queuedIntents as intent (intent.id)}
          <li class="intent-queue-item" data-testid="queued-intent-row">
            <div class="intent-queue-meta">
              <strong>{intent.title}</strong>
              <small class="mono">{intent.op_kind} · {intent.card_label} → {intent.dest_rel_path}</small>
            </div>
            <Button variant="ghost" size="sm" disabled={intentBusy} on:click={() => dismissQueuedIntent(intent)}>
              Dismiss
            </Button>
          </li>
        {/each}
      </ul>
    </section>
  {/if}
</section>

<style>
  .libv { display: flex; flex-direction: column; gap: 18px; }
  .libv-head { display: flex; justify-content: space-between; align-items: flex-start; gap: 16px; }
  .libv-head h1 { margin: 2px 0 4px; font-size: 24px; }
  .libv-actions { display: flex; gap: 8px; }
  .libv-sources { display: grid; grid-template-columns: repeat(auto-fit, minmax(300px, 1fr)); gap: 12px; }
  .src-card {
    border: 1px solid var(--border); border-radius: 12px; background: var(--bg-card); padding: 12px 14px;
    display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap;
  }
  .src-remote-hint { background: var(--bg-elevated); }
  .src-title { display: flex; align-items: center; gap: 8px; }
  .src-info small { color: var(--text-muted); font-size: 12px; }
  .src-ctrls { display: flex; align-items: center; gap: 8px; }
  .hash-toggle { display: inline-flex; align-items: center; gap: 5px; font-size: 12px; color: var(--text-secondary); }
  .libv-notice { margin: 0; font-size: 13px; color: var(--text-secondary); }
  .libv-toolbar { display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; }
  .libv-chips { display: flex; gap: 6px; flex-wrap: wrap; }
  .libv-chips button {
    padding: 5px 11px; border-radius: 999px; font-size: 12px; font-weight: 600;
    border: 1px solid var(--border); background: var(--bg-card); color: var(--text-secondary); cursor: pointer;
  }
  .libv-chips button.on { background: var(--accent-soft-bg); border-color: var(--accent-soft-border); color: var(--accent-soft-text); }
  .libv-search {
    display: flex; align-items: center; gap: 6px; padding: 6px 10px;
    border-radius: 8px; border: 1px solid var(--border); background: var(--bg-card); min-width: 240px;
  }
  .libv-search input { border: none; background: transparent; color: var(--text); outline: none; width: 100%; font-size: 13px; }
  .libv-grid { display: grid; grid-template-columns: minmax(250px, 340px) 1fr; gap: 18px; align-items: start; }
  @media (max-width: 860px) { .libv-grid { grid-template-columns: 1fr; } }
  .libv-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .libv-row {
    width: 100%; padding: 10px 12px; border-radius: 10px; border: 1px solid var(--border);
    background: var(--bg-card); text-align: left; cursor: pointer; display: flex; flex-direction: column; gap: 4px;
  }
  .libv-row.cur { border-color: var(--accent); background: var(--accent-soft-bg); }
  .libv-row-top { display: flex; justify-content: space-between; align-items: center; gap: 8px; }
  .libv-row-top strong { font-size: 13.5px; color: var(--text); }
  .libv-row small { font-size: 12px; color: var(--text-muted); }
  .libv-empty-filter { padding: 12px; font-size: 13px; color: var(--text-muted); }
  .libv-detail {
    border: 1px solid var(--border); border-radius: 14px; background: var(--bg-card); padding: 20px;
    display: flex; flex-direction: column; gap: 16px;
  }
  .libv-detail-head { display: flex; justify-content: space-between; align-items: flex-start; gap: 12px; }
  .libv-detail-head h2 { margin: 2px 0 4px; font-size: 19px; }
  .sub-path { margin: 0; color: var(--text-muted); }
  .libv-card {
    border: 1px solid var(--border); border-radius: 11px; background: var(--bg-elevated); padding: 14px;
    display: flex; flex-direction: column; gap: 12px;
  }
  .libv-card-head { display: flex; justify-content: space-between; align-items: center; gap: 10px; }
  .libv-card-head h3 { margin: 0; font-size: 14px; }
  .libv-facts { display: grid; grid-template-columns: repeat(auto-fit, minmax(170px, 1fr)); gap: 10px; margin: 0; }
  .libv-facts dt { font-size: 11px; text-transform: uppercase; letter-spacing: .04em; color: var(--text-muted); }
  .libv-facts dd { margin: 2px 0 0; font-size: 13px; color: var(--text); word-break: break-word; }
  .patch-form { display: flex; flex-direction: column; gap: 10px; }
  .patch-row { display: flex; gap: 8px; align-items: center; }
  .patch-row input[type='text'] {
    flex: 1; padding: 7px 10px; border-radius: 8px; border: 1px solid var(--border);
    background: var(--bg-card); color: var(--text); font-size: 13px;
  }
  .patch-preview p { margin: 0 0 8px; font-size: 13px; color: var(--text-secondary); }
  .drv-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .drv-list li { display: flex; justify-content: space-between; gap: 10px; font-size: 12.5px; }
  .libv-toolbar-right { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .romm-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 10px; }
  .romm-grid label, .save-sync-row label { display: grid; gap: 4px; font-size: 12px; color: var(--text-secondary); }
  .romm-grid input { padding: 7px 10px; border-radius: 8px; border: 1px solid var(--border); background: var(--bg-card); color: var(--text); font-size: 13px; }
  .romm-actions, .save-sync-row { display: flex; align-items: flex-end; gap: 10px; flex-wrap: wrap; }
  .intent-dest-label { flex: 1; min-width: 220px; }
  .intent-dest-label input {
    width: 100%; padding: 7px 10px; border-radius: 8px; border: 1px solid var(--border);
    background: var(--bg-card); color: var(--text); font-size: 13px;
  }
  .intent-queue-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 8px; }
  .intent-queue-item {
    display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap;
    padding: 8px 10px; border-radius: 8px; border: 1px solid var(--border); background: var(--bg-card);
  }
  .intent-queue-meta { display: flex; flex-direction: column; gap: 2px; }
  .intent-queue-meta strong { font-size: 13px; color: var(--text); }
  .intent-queue-meta small { color: var(--text-muted); }
  .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12px; }
</style>
