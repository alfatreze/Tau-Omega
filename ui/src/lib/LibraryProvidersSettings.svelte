<script lang="ts">
  import LibraryMovedFiles from './LibraryMovedFiles.svelte';
  // Settings -> Library: manage configured local folders, remote RomM server, and future providers.
  import { onMount } from 'svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import { Badge, Button, Icon, Select, ToggleSwitch } from '@ui';
  import { readImportDefaults, saveImportDefaults, type ImportDefaults } from './importDefaults';
  import { errorMessage } from './backend';
  import {
    librarySourcesDelete,
    librarySourcesList,
    librarySourcesUpsert,
    rommConnectAndSync,
    vaultEnricherConfigGet,
    vaultEnricherConfigSet,
  } from './tau-api';
  import {
    activeVaultScan,
    cancelVaultScan,
    pauseVaultScan,
    resumeVaultScan,
    startVaultScan,
  } from './vaultScanStore';
  import {
    activeVaultEnrich,
    cancelVaultEnrich,
    startVaultEnrich,
  } from './vaultEnrichStore';
  import type { EnricherConfig, LibrarySourceConfig } from './generated';

  let sources: LibrarySourceConfig[] = [];
  let loading = true;
  let notice = '';
  let computeHashes = false;
  let readAgain = false;
  let enrichConfig: EnricherConfig = {
    run_after_scan: true,
    run_after_import: true,
    extract_headers: true,
    compute_hashes: false,
    lookup_hasheous: false,
    use_game_databases: false,
    auto_link_high_confidence_mods: true,
    prefetch_artwork: false,
  };
  let enrichNotice = '';
  let importDefaults: ImportDefaults = { handling: 'ask', library: '' };
  let importNotice = '';

  async function setImportDefault(change: Partial<ImportDefaults>) {
    importDefaults = { ...importDefaults, ...change };
    try {
      await saveImportDefaults(importDefaults);
      importNotice = 'Import choice saved.';
    } catch (err) {
      importNotice = `Could not save: ${errorMessage(err)}`;
    }
  }

  let rommName = 'Home RomM';
  let rommUrl = '';
  let rommUser = '';
  let rommToken = '';
  let rommBusy = false;
  let rommNotice = '';

  function formatDuration(ms: number): string {
    const secs = Math.max(0, Math.round(ms / 1000));
    if (secs < 60) return `${secs}s`;
    const m = Math.floor(secs / 60);
    const s = secs % 60;
    return s ? `${m}m ${s}s` : `${m}m`;
  }

  function scanPercent(): number | null {
    const p = $activeVaultScan.progress;
    if (!p) return null;
    if (p.phase === 'done' || p.phase === 'saving') return 100;
    if (p.phase === 'hashing') {
      if (p.bytes_total > 0) return Math.min(99, Math.round((p.bytes_done / p.bytes_total) * 100));
      if (p.items_total > 0) return Math.min(99, Math.round((p.items_done / p.items_total) * 100));
    }
    if (p.top_dirs_total > 0) {
      return Math.min(95, Math.round((p.top_dirs_done / p.top_dirs_total) * 100));
    }
    return null;
  }

  async function loadSources() {
    loading = true;
    try {
      const [srcs, cfg] = await Promise.all([
        librarySourcesList(),
        vaultEnricherConfigGet().catch(() => enrichConfig),
      ]);
      sources = srcs ?? [];
      enrichConfig = cfg;
    } catch (err) {
      notice = `Could not load library sources: ${errorMessage(err)}`;
    } finally {
      loading = false;
    }
  }

  async function toggleEnrichOption(key: keyof EnricherConfig) {
    const next = { ...enrichConfig, [key]: !enrichConfig[key] };
    enrichConfig = next;
    try {
      enrichConfig = await vaultEnricherConfigSet(next);
      enrichNotice = 'Saved.';
    } catch (err) {
      enrichNotice = `Could not save that: ${errorMessage(err)}`;
    }
  }

  async function runEnrichNow() {
    enrichNotice = '';
    const rep = await startVaultEnrich({ configOverride: enrichConfig });
    if (rep) {
      enrichNotice = rep.cancelled
        ? 'Cancelled.'
        : `Done: ${rep.headers_enriched} files read, ${rep.hashes_computed} fingerprints, ${rep.mods_linked} mods, ${rep.artwork_fetched} covers.`;
    } else if ($activeVaultEnrich.error) {
      enrichNotice = `Could not fill in the details: ${$activeVaultEnrich.error}`;
    }
  }

  onMount(() => {
    void readImportDefaults().then((saved) => (importDefaults = saved));
    void loadSources();
  });

  async function addLocalFolder() {
    notice = '';
    try {
      const picked = await open({ directory: true, multiple: false, title: 'Choose your games folder' });
      const folder = typeof picked === 'string' ? picked : null;
      if (!folder) return;
      const name = folder.split(/[/\\]/).filter(Boolean).pop() ?? 'My games';
      const id = `local-${Date.now().toString(36)}`;
      const cfg: LibrarySourceConfig = {
        id,
        kind: 'local_vault',
        name,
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
      await loadSources();
      const items = await startVaultScan(cfg, { fingerprints: computeHashes });
      if (items) {
        notice = `Scanned ${cfg.name}: ${items.length} files.`;
      } else if ($activeVaultScan.cancelled) {
        notice = 'Scan cancelled.';
      }
    } catch (err) {
      notice = `Could not add that folder: ${errorMessage(err)}`;
    }
  }

  async function rescan(src: LibrarySourceConfig) {
    notice = '';
    const items = await startVaultScan(src, { fingerprints: computeHashes, fresh: readAgain });
    if (items) {
      notice = `Scanned ${src.name}: ${items.length} files.`;
    } else if ($activeVaultScan.cancelled) {
      notice = 'Scan cancelled.';
    } else if ($activeVaultScan.error) {
      notice = `Scan failed: ${$activeVaultScan.error}`;
    }
  }

  async function removeSource(id: string) {
    notice = '';
    try {
      await librarySourcesDelete(id);
      await loadSources();
      notice = 'Library source removed.';
    } catch (err) {
      notice = `Could not remove source: ${errorMessage(err)}`;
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
      const cleanName = rommName.trim() || 'Home RomM';
      const id = `romm-${cleanName.toLowerCase().replace(/[^a-z0-9]+/g, '-') || 'server'}`;
      const res = await rommConnectAndSync({
        sourceId: id,
        name: cleanName,
        baseUrl: rommUrl.trim(),
        username: rommUser.trim() || null,
        secretToken: rommToken.trim() || null,
      });
      rommToken = '';
      await loadSources();
      rommNotice = `Connected to ${res.source.name}: ${res.items_synced} items across ${res.platforms_count} platforms.`;
    } catch (err) {
      rommNotice = `Could not connect RomM: ${errorMessage(err)}`;
    } finally {
      rommBusy = false;
    }
  }

  $: activePct = scanPercent();
</script>

<div class="lps" data-testid="library-providers-settings">
  <section class="lps-card" aria-labelledby="lps-sources-title">
    <div class="lps-head">
      <div>
        <h2 id="lps-sources-title">Configured library sources</h2>
        <p class="lps-sub">Add local ROM folders or remove existing sources. Initial scans stream live progress and can be paused or cancelled.</p>
      </div>
      <Button variant="primary" size="sm" on:click={addLocalFolder} disabled={$activeVaultScan.running}>
        <Icon name="folder" size={14} />
        Add local folder
      </Button>
    </div>

    <div class="lps-opts">
      <label class="lps-check">
        <input type="checkbox" bind:checked={computeHashes} />
        <span>Take a fingerprint of every new file while scanning (slower; helps find duplicates and official titles)</span>
      </label>
      <label class="lps-check">
        <input type="checkbox" bind:checked={readAgain} />
        <span>Read every file again when rescanning, also those that look unchanged (slower; only needed if something looks wrong)</span>
      </label>
    </div>

    {#if $activeVaultScan.running && $activeVaultScan.progress}
      {@const p = $activeVaultScan.progress}
      <div class="lps-scan-bar" role="status" data-testid="settings-scan-status">
        <div class="lps-scan-top">
          <strong>Scanning {p.source_name} ({p.phase}{p.paused ? ' · Paused' : ''})</strong>
          <small>
            {p.roms_found} ROMs · Elapsed {formatDuration(p.elapsed_ms)} ·
            {p.paused ? 'Paused' : p.eta_seconds === null ? 'Estimating remaining…' : `~${formatDuration(p.eta_seconds * 1000)} left`}
          </small>
        </div>
        <div class="lps-progress-track">
          <div class="lps-progress-fill" class:indeterminate={activePct === null} style={`width: ${activePct ?? 35}%`}></div>
        </div>
        <div class="lps-scan-actions">
          {#if p.paused}
            <Button variant="primary" size="xs" on:click={resumeVaultScan}>Resume</Button>
          {:else}
            <Button variant="secondary" size="xs" on:click={pauseVaultScan}>Pause</Button>
          {/if}
          <Button variant="ghost" size="xs" on:click={cancelVaultScan}>Cancel scan</Button>
        </div>
      </div>
    {/if}

    {#if loading}
      <p class="lps-sub">Loading library sources…</p>
    {:else if sources.length === 0}
      <p class="lps-empty" data-testid="lps-empty-sources">No folders yet. Add one above, or connect a server below.</p>
    {:else}
      <ul class="lps-list">
        {#each sources as src (src.id)}
          <li class="lps-row" data-testid="lps-source-row">
            <div class="lps-row-info">
              <div class="lps-row-title">
                <Icon name={src.kind === 'local_vault' ? 'hard-drive' : 'desktop-tower'} size={15} />
                <strong>{src.name}</strong>
                <Badge tone="accent" size="sm">{src.kind === 'local_vault' ? 'This computer' : 'RomM'}</Badge>
              </div>
              <small class="mono">{src.location}</small>
            </div>
            <div class="lps-row-actions">
              {#if src.kind === 'local_vault'}
                <Button variant="secondary" size="xs" disabled={$activeVaultScan.running} on:click={() => rescan(src)}>
                  Scan
                </Button>
              {/if}
              <Button variant="ghost" size="xs" ariaLabel={`Remove ${src.name}`} on:click={() => removeSource(src.id)}>
                <Icon name="trash" size={13} />
              </Button>
            </div>
          </li>
        {/each}
      </ul>
    {/if}

    {#if notice}
      <p class="lps-notice" role="status">{notice}</p>
    {/if}
    <LibraryMovedFiles />
  </section>

  <section class="lps-card" aria-labelledby="lps-import-title" data-testid="lps-import">
    <div class="lps-head">
      <div>
        <h2 id="lps-import-title">When importing</h2>
        <p class="lps-sub">What an import suggests for your original files. You can still change it each time, and nothing happens before you confirm.</p>
      </div>
    </div>
    <div class="lps-import">
      <label>
        <span>Original files</span>
        <Select ariaLabel="Original files when importing" value={importDefaults.handling} on:change={(e) => setImportDefault({ handling: e.currentTarget.value as ImportDefaults['handling'] })}>
          <option value="ask">Ask every time</option>
          <option value="copy">Copy into the library</option>
          <option value="move">Move into the library</option>
          <option value="link">Leave in place</option>
        </Select>
      </label>
      <label>
        <span>Library folder</span>
        <Select ariaLabel="Default library folder for imports" value={importDefaults.library} on:change={(e) => setImportDefault({ library: e.currentTarget.value })}>
          <option value="">The first one</option>
          {#each sources.filter((s) => s.kind === 'local_vault') as s (s.id)}<option value={s.id}>{s.name}</option>{/each}
        </Select>
      </label>
    </div>
    {#if importNotice}<p class="lps-notice" role="status">{importNotice}</p>{/if}
  </section>

  <section class="lps-card" aria-labelledby="lps-remote-title">
    <div class="lps-head">
      <div>
        <h2 id="lps-remote-title">Your own server</h2>
        <p class="lps-sub">Browse the games on a server you run beside the ones on this computer. Your password is kept in this computer’s password store.</p>
      </div>
    </div>

    <div class="lps-provider" aria-label="Connect RomM server">
      <div class="lps-provider-head">
        <strong>RomM Server</strong>
        <Badge tone="info" size="sm">Self-hosted</Badge>
      </div>
      <div class="lps-grid">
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
          <input type="password" aria-label="RomM API token" bind:value={rommToken} placeholder="Kept in this computer’s password store" />
        </label>
      </div>
      <div class="lps-provider-actions">
        <Button variant="primary" size="sm" disabled={rommBusy} on:click={connectRomm}>
          {rommBusy ? 'Syncing…' : 'Sync RomM library'}
        </Button>
        {#if rommNotice}<span class="lps-notice" role="status">{rommNotice}</span>{/if}
      </div>
    </div>
  </section>

  <section class="lps-card" aria-labelledby="lps-enrich-title">
    <div class="lps-head">
      <div>
        <h2 id="lps-enrich-title">Covers and details</h2>
        <p class="lps-sub">What Tau Omega fills in about your games, and when.</p>
      </div>
      {#if $activeVaultEnrich.running}
        <Button variant="ghost" size="sm" on:click={cancelVaultEnrich}>Cancel</Button>
      {:else}
        <Button variant="secondary" size="sm" on:click={runEnrichNow} disabled={sources.length === 0}>
          <Icon name="sparkle" size={14} />
          Fill in now
        </Button>
      {/if}
    </div>

    {#if $activeVaultEnrich.running && $activeVaultEnrich.progress}
      {@const ep = $activeVaultEnrich.progress}
      <div class="lps-scan-bar" role="status">
        <div class="lps-scan-top">
          <strong>Filling in covers and details</strong>
          <small>
            {ep.items_done}/{ep.items_total} · {ep.headers_enriched} files read · {ep.mods_linked} mods · {ep.artwork_fetched} covers
          </small>
        </div>
        <div class="lps-progress-track">
          <div
            class="lps-progress-fill"
            style={`width: ${ep.items_total ? Math.min(100, Math.round((ep.items_done / ep.items_total) * 100)) : 25}%`}
          ></div>
        </div>
      </div>
    {/if}

    <div class="lps-toggle-list">
      <div class="lps-toggle-row">
        <div>
          <strong>Run automatically after library scan</strong>
          <small>Fills in what is chosen below after each scan.</small>
        </div>
        <ToggleSwitch label="Run automatically after library scan" checked={enrichConfig.run_after_scan} on:click={() => toggleEnrichOption('run_after_scan')} />
      </div>
      <div class="lps-toggle-row">
        <div>
          <strong>Run automatically after file import</strong>
          <small>Fills in what is chosen below for new files.</small>
        </div>
        <ToggleSwitch label="Run automatically after file import" checked={enrichConfig.run_after_import} on:click={() => toggleEnrichOption('run_after_import')} />
      </div>
      <div class="lps-toggle-row">
        <div>
          <strong>Read the title and code inside each game</strong>
          <small>Done on this computer. Nothing is sent.</small>
        </div>
        <ToggleSwitch label="Read the title and code inside each game" checked={enrichConfig.extract_headers} on:click={() => toggleEnrichOption('extract_headers')} />
      </div>
      <div class="lps-toggle-row">
        <div>
          <strong>Take a fingerprint of every file</strong>
          <small>Helps find duplicates and official titles. Slow on large libraries.</small>
        </div>
        <ToggleSwitch label="Take a fingerprint of every file" checked={enrichConfig.compute_hashes} on:click={() => toggleEnrichOption('compute_hashes')} />
      </div>
      <div class="lps-toggle-row">
        <div>
          <strong>Look up titles online with Hasheous</strong>
          <small>Sends file fingerprints to hasheous.org to find proper names and covers. Off: nothing about your files is sent.</small>
        </div>
        <ToggleSwitch label="Look up titles online with Hasheous" checked={enrichConfig.lookup_hasheous} on:click={() => toggleEnrichOption('lookup_hasheous')} />
      </div>
      <div class="lps-toggle-row">
        <div>
          <strong>Use game databases</strong>
          <small>Lets Library, Files and Imports download No-Intro and TOSEC lists from libretro-database and check your files on this computer. Nothing about your files is sent.</small>
        </div>
        <ToggleSwitch label="Use game databases" checked={enrichConfig.use_game_databases} on:click={() => toggleEnrichOption('use_game_databases')} />
      </div>
      <div class="lps-toggle-row">
        <div>
          <strong>Put mods with their game</strong>
          <small>Shows hacks and translations under the original game when the match is clear.</small>
        </div>
        <ToggleSwitch label="Put mods with their game" checked={enrichConfig.auto_link_high_confidence_mods} on:click={() => toggleEnrichOption('auto_link_high_confidence_mods')} />
      </div>
      <div class="lps-toggle-row">
        <div>
          <strong>Get missing covers</strong>
          <small>Downloads covers in the background and keeps them on this computer.</small>
        </div>
        <ToggleSwitch label="Get missing covers" checked={enrichConfig.prefetch_artwork} on:click={() => toggleEnrichOption('prefetch_artwork')} />
      </div>
    </div>

    {#if enrichNotice}
      <p class="lps-notice" role="status">{enrichNotice}</p>
    {/if}
  </section>
</div>

<style>
  .lps-import { display: flex; gap: 16px; flex-wrap: wrap; }
  .lps-import label { display: grid; gap: 4px; font-size: 12px; }
  .lps { display: grid; gap: 14px; max-width: 820px; }
  .lps-card {
    padding: 20px 22px; border: 1px solid var(--border); border-radius: 12px; background: var(--bg-card);
    display: grid; gap: 14px;
  }
  .lps-head { display: flex; justify-content: space-between; align-items: flex-start; gap: 12px; flex-wrap: wrap; }
  .lps-head h2 { margin: 0 0 4px; font-size: 16px; }
  .lps-sub { margin: 0; font-size: 12.5px; color: var(--text-muted); line-height: 1.45; }
  .lps-opts { display: flex; align-items: center; }
  .lps-check { display: inline-flex; align-items: center; gap: 8px; font-size: 12.5px; color: var(--text-secondary); cursor: pointer; }
  .lps-list { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
  .lps-row {
    display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap;
    padding: 10px 12px; border: 1px solid var(--border); border-radius: 10px; background: var(--bg-elevated);
  }
  .lps-row-title { display: flex; align-items: center; gap: 8px; }
  .lps-row-info small { color: var(--text-muted); display: block; margin-top: 2px; }
  .lps-row-actions { display: flex; align-items: center; gap: 8px; }
  .lps-empty { margin: 0; padding: 12px; border-radius: 9px; border: 1px dashed var(--border); color: var(--text-muted); font-size: 13px; }
  .lps-provider {
    padding: 14px; border: 1px solid var(--border); border-radius: 10px; background: var(--bg-elevated);
    display: grid; gap: 12px;
  }
  .lps-provider-head { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .lps-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(210px, 1fr)); gap: 10px; }
  .lps-grid label { display: grid; gap: 4px; font-size: 12px; color: var(--text-secondary); }
  .lps-grid input { padding: 7px 10px; border-radius: 8px; border: 1px solid var(--border); background: var(--bg-card); color: var(--text); font-size: 13px; }
  .lps-provider-actions, .lps-scan-actions { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .lps-scan-bar { padding: 12px; border: 1px solid var(--accent-soft-border); border-radius: 10px; background: var(--bg-elevated); display: grid; gap: 8px; }
  .lps-scan-top { display: flex; justify-content: space-between; gap: 10px; flex-wrap: wrap; font-size: 12.5px; }
  .lps-scan-top small { color: var(--text-muted); }
  .lps-progress-track { height: 7px; border-radius: 999px; background: var(--bg-input); overflow: hidden; }
  .lps-progress-fill { height: 100%; border-radius: 999px; background: var(--accent-solid); transition: width 0.2s ease; }
  .lps-progress-fill.indeterminate { opacity: 0.7; }
  .lps-notice { margin: 0; font-size: 12.5px; color: var(--text-secondary); }
  .lps-toggle-list { display: grid; gap: 6px; }
  .lps-toggle-row {
    display: flex; justify-content: space-between; align-items: center; gap: 14px;
    padding: 9px 12px; border: 1px solid var(--border); border-radius: 10px; background: var(--bg-elevated);
  }
  .lps-toggle-row strong { display: block; font-size: 13px; color: var(--text); }
  .lps-toggle-row small { display: block; font-size: 12px; color: var(--text-muted); margin-top: 2px; }
  .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12px; }
</style>
