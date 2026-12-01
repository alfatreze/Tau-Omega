<script lang="ts">
  import { onMount } from 'svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import { Badge, Button, EmptyState, Icon } from '@ui';
  import type { DerivationRecipe, LibrarySourceConfig, PatchPreview, VaultItemRecord } from './generated';
  import type { VaultIdentifyResult } from './tau-api';
  import {
    librarySourcesDelete,
    librarySourcesList,
    librarySourcesUpsert,
    vaultApplyPatch,
    vaultIdentifyFile,
    vaultListDerivations,
    vaultListItems,
    vaultPreviewPatch,
    vaultScanSource,
  } from './tau-api';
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

  async function loadAll() {
    loading = true;
    notice = '';
    try {
      const [srcs, vaultRows, drvs] = await Promise.all([
        librarySourcesList(),
        vaultListItems(null, null),
        vaultListDerivations(null),
      ]);
      sources = srcs ?? [];
      items = vaultRows ?? [];
      derivations = drvs ?? [];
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
    if (platformFilter !== 'all' && it.platform_id !== platformFilter) return false;
    const q = query.trim().toLowerCase();
    if (!q) return true;
    return (
      it.title.toLowerCase().includes(q) ||
      it.rel_path.toLowerCase().includes(q) ||
      (it.canonical_title ?? '').toLowerCase().includes(q)
    );
  });

  $: if (filteredItems.length && !filteredItems.some((i) => `${i.source_id}:${i.rel_path}` === selectedRel)) {
    selectedRel = `${filteredItems[0].source_id}:${filteredItems[0].rel_path}`;
    identifyResult = null;
    patchPreview = null;
    patchNotice = '';
  }

  $: activeItem =
    filteredItems.find((i) => `${i.source_id}:${i.rel_path}` === selectedRel) ?? filteredItems[0] ?? null;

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
          <strong>Remote adapters (RomM &amp; self-hosted vaults)</strong>
          <Badge tone="neutral" size="sm">M3 Planned</Badge>
        </div>
        <small>Pluggable <code>LibrarySourceAdapter</code> contract ready; remote RomM sync arrives in v0.9.</small>
      </div>
    </div>
  </section>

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
  .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12px; }
</style>
