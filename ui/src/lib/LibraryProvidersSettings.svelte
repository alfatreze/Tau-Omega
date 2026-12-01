<script lang="ts">
  // Settings -> Library: manage configured local folders, remote RomM server, and future providers.
  import { onMount } from 'svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import { Badge, Button, Icon } from '@ui';
  import { errorMessage } from './backend';
  import {
    librarySourcesDelete,
    librarySourcesList,
    librarySourcesUpsert,
    rommConnectAndSync,
  } from './tau-api';
  import {
    activeVaultScan,
    cancelVaultScan,
    pauseVaultScan,
    resumeVaultScan,
    startVaultScan,
  } from './vaultScanStore';
  import type { LibrarySourceConfig } from './generated';

  let sources: LibrarySourceConfig[] = [];
  let loading = true;
  let notice = '';
  let computeHashes = false;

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
      sources = (await librarySourcesList()) ?? [];
    } catch (err) {
      notice = `Could not load library sources: ${errorMessage(err)}`;
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void loadSources();
  });

  async function addLocalFolder() {
    notice = '';
    try {
      const picked = await open({ directory: true, multiple: false, title: 'Select Local ROM Vault Folder' });
      const folder = typeof picked === 'string' ? picked : null;
      if (!folder) return;
      const name = folder.split(/[/\\]/).filter(Boolean).pop() ?? 'Local ROM Vault';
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
      const items = await startVaultScan(cfg, computeHashes);
      if (items) {
        notice = `Scanned ${cfg.name}: indexed ${items.length} ROMs.`;
      } else if ($activeVaultScan.cancelled) {
        notice = 'Scan cancelled.';
      }
    } catch (err) {
      notice = `Could not add vault folder: ${errorMessage(err)}`;
    }
  }

  async function rescan(src: LibrarySourceConfig) {
    notice = '';
    const items = await startVaultScan(src, computeHashes);
    if (items) {
      notice = `Scanned ${src.name}: indexed ${items.length} ROMs.`;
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
        <span>Compute headerless CRC32 / SHA-256 hashes when scanning</span>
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
      <p class="lps-empty" data-testid="lps-empty-sources">No library sources configured yet. Add a local folder above or connect a remote provider below.</p>
    {:else}
      <ul class="lps-list">
        {#each sources as src (src.id)}
          <li class="lps-row" data-testid="lps-source-row">
            <div class="lps-row-info">
              <div class="lps-row-title">
                <Icon name={src.kind === 'local_vault' ? 'hard-drive' : 'desktop-tower'} size={15} />
                <strong>{src.name}</strong>
                <Badge tone="accent" size="sm">{src.kind === 'local_vault' ? 'Local Vault' : 'RomM'}</Badge>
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
  </section>

  <section class="lps-card" aria-labelledby="lps-remote-title">
    <div class="lps-head">
      <div>
        <h2 id="lps-remote-title">Remote library providers</h2>
        <p class="lps-sub">Connect self-hosted servers to browse alongside your local ROMs. API tokens are stored in OS Keychain.</p>
      </div>
      <Badge tone="neutral" size="sm">Extensible</Badge>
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
          <input type="password" aria-label="RomM API token" bind:value={rommToken} placeholder="Stored in Keychain only" />
        </label>
      </div>
      <div class="lps-provider-actions">
        <Button variant="primary" size="sm" disabled={rommBusy} on:click={connectRomm}>
          {rommBusy ? 'Syncing…' : 'Sync RomM library'}
        </Button>
        {#if rommNotice}<span class="lps-notice" role="status">{rommNotice}</span>{/if}
      </div>
    </div>

    <p class="lps-future">Additional remote library providers (NAS / WebDAV / other self-hosted servers) will appear here without cluttering the Library view.</p>
  </section>
</div>

<style>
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
  .lps-future { margin: 0; font-size: 12px; color: var(--text-muted); }
  .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12px; }
</style>
