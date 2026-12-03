<script lang="ts">
  import { onDestroy } from 'svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import { Badge, Button, Icon, Modal, Select, Tabs } from '@ui';
  import { onFileDrop } from './dropTarget';
  import type { HeaderMode, PatchPreview, VaultItemRecord } from './generated';
  import {
    vaultModMetaUpsert,
    vaultPreviewPatch,
    vaultRevertPpfMod,
    vaultTrashMove,
    vaultUpdateModPatch,
    type HardwareCompatibility,
    type ModMetadataRecord,
    type RetroAchievementsStatus,
    type SaveCompatibility,
    type VaultModPatchUpdateResult,
  } from './tau-api';
  import { errorMessage } from './backend';

  export let openModal = false;
  export let modItem: VaultItemRecord;
  export let parentItem: VaultItemRecord | null = null;
  export let parentAbsPath = '';
  export let metadata: ModMetadataRecord | null = null;
  export let initialTab: 'metadata' | 'patch' = 'metadata';
  export let onClose: () => void = () => {};
  export let onSaved: (saved: ModMetadataRecord) => Promise<void> | void = async () => {};
  export let onTrashed: (msg: string) => Promise<void> | void = async () => {};
  export let onPatched: (
    result: VaultModPatchUpdateResult,
    alsoAddNote: string | null,
  ) => Promise<void> | void = async () => {};

  let confirmTrash = false;
  let trashing = false;
  let trashError = '';

  async function moveModToTrash() {
    trashing = true;
    trashError = '';
    try {
      await vaultTrashMove(
        modItem.source_id,
        [modItem.rel_path],
        'Removed mod via Mod Inspector',
      );
      confirmTrash = false;
      await onTrashed(`Moved "${fileNameOnly(modItem.rel_path)}" to Trash quarantine.`);
      onClose();
    } catch (err) {
      trashError = errorMessage(err);
    } finally {
      trashing = false;
    }
  }

  const CATEGORY_OPTIONS = [
    'Hack',
    'Translation',
    'Total Conversion',
    'Improvement / QoL',
    'Randomizer',
    'Kaizo / Hardcore',
    'Undub',
    'Color / DX',
    'MSU-1 / Audio',
    'Trainer',
    'Patch',
    'Fix',
  ];

  let activeTab: 'metadata' | 'patch' = initialTab;
  let lastInitKey = '';

  // Metadata form fields
  let displayName = '';
  let category = 'Hack';
  let version = '';
  let author = '';
  let releaseDate = '';
  let language = '';
  let difficulty = '';
  let sourceUrl = '';
  let saveCompat: SaveCompatibility = 'unknown';
  let hwCompat: HardwareCompatibility = 'untested';
  let raStatus: RetroAchievementsStatus = 'unknown';
  let tagsText = '';
  let summary = '';
  let manualPatchName = '';
  let manualPatchFormat = '';
  let saving = false;
  let metaError = '';

  // Patch update form fields
  let newPatchPath = '';
  let newVersion = '';
  let outputName = '';
  let updateNote = '';
  let alsoSaveAsNote = true;
  let replaceExisting = true;
  let headerMode: HeaderMode = 'auto';
  let patchPreview: PatchPreview | null = null;
  let previewing = false;
  let updatingPatch = false;
  let patchNotice = '';
  let patchError = '';

  // PPF3 undo/revert fields
  let ppfUndoOpen = false;
  let revertPpfPath = '';
  let revertOutName = '';
  let revertingPpf = false;
  let revertNotice = '';
  let revertError = '';

  const isPatchExt = (p: string) =>
    /\.(ips32?|bps|ups|xdelta3?|vcdiff|delta|ppf|aps|rup|ebp)$/i.test(p.trim());

  const offModalDrop = onFileDrop((e) => {
    if (!openModal || e.type !== 'drop' || !e.paths.length) return;
    const hit = e.paths.find(isPatchExt);
    if (!hit) return;
    activeTab = 'patch';
    newPatchPath = hit;
    patchPreview = null;
    patchNotice = '';
    patchError = '';
    const gv = guessVersion(fileNameOnly(hit));
    if (gv) newVersion = gv;
    if (parentItem && parentAbsPath) {
      void previewUpdatePatch();
    }
  });
  onDestroy(offModalDrop);

  function fileNameOnly(p: string): string {
    return p.split(/[/\\]/).filter(Boolean).pop() ?? p;
  }

  function stripExt(name: string): string {
    return name.replace(/\.[^./\\]{1,7}$/, '');
  }

  function guessVersion(name: string): string {
    const m = stripExt(name).match(/\b(?:v|ver\.?\s*)(\d+(?:\.\d+)*[a-z]?)\b/i);
    return m ? `v${m[1]}` : '';
  }

  function guessAuthor(name: string): string {
    const stem = stripExt(name);
    const gt = stem.match(/\[T[+-][^_\]]+_([^\]]+)\]/i);
    if (gt?.[1]) return gt[1].trim();
    const by = stem.match(/\bby\s+([^([]+)/i);
    return by?.[1]?.trim() ?? '';
  }

  function fmtBytes(bytes: number): string {
    if (!bytes) return '0 KB';
    if (bytes >= 1e6) return `${(bytes / 1e6).toFixed(1)} MB`;
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }

  function fmtDate(ts: number): string {
    if (!ts) return '';
    return new Date(ts * 1000).toLocaleDateString(undefined, {
      year: 'numeric',
      month: 'short',
      day: 'numeric',
    });
  }

  function saveCompatLabel(val: SaveCompatibility): string {
    if (val === 'compatible') return 'Compatible with base/prior saves';
    if (val === 'minor_only') return 'Compatible with minor updates';
    if (val === 'new_save_required') return 'New save recommended / required';
    return 'Save compatibility unknown';
  }

  $: if (openModal && modItem) {
    const initKey = `${modItem.source_id}:${modItem.rel_path}:${initialTab}:${metadata?.updated_at_unix ?? 0}`;
    if (initKey !== lastInitKey) {
      lastInitKey = initKey;
      activeTab = initialTab;
      const fname = fileNameOnly(modItem.rel_path);
      displayName = metadata?.display_name ?? stripExt(fname);
      category = metadata?.category ?? modItem.mod_label ?? 'Hack';
      version = metadata?.version ?? guessVersion(fname);
      author = metadata?.author ?? guessAuthor(fname);
      releaseDate = metadata?.release_date ?? '';
      language = metadata?.language ?? '';
      difficulty = metadata?.difficulty ?? '';
      sourceUrl = metadata?.source_url ?? '';
      saveCompat = metadata?.save_compatibility ?? 'unknown';
      hwCompat = metadata?.hardware_compatibility ?? 'untested';
      raStatus = metadata?.retroachievements ?? 'unknown';
      tagsText = (metadata?.tags ?? []).join(', ');
      summary = metadata?.summary ?? '';
      manualPatchName = metadata?.patch_name ?? '';
      manualPatchFormat = metadata?.patch_format ?? '';
      metaError = '';

      newPatchPath = '';
      newVersion = '';
      outputName = '';
      updateNote = '';
      alsoSaveAsNote = true;
      replaceExisting = true;
      headerMode = 'auto';
      patchPreview = null;
      patchNotice = '';
      patchError = '';
      ppfUndoOpen = metadata?.patch_format === 'ppf';
      revertPpfPath = metadata?.patch_format === 'ppf' ? (metadata?.patch_path ?? '') : '';
      revertOutName = '';
      revertNotice = '';
      revertError = '';
    }
  } else if (!openModal) {
    lastInitKey = '';
  }

  function buildRecord(): ModMetadataRecord {
    const cleanOpt = (s: string) => {
      const t = s.trim();
      return t ? t : null;
    };
    const tags = tagsText
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);

    return {
      source_id: modItem.source_id,
      rel_path: modItem.rel_path,
      display_name: cleanOpt(displayName),
      category: cleanOpt(category),
      author: cleanOpt(author),
      version: cleanOpt(version),
      release_date: cleanOpt(releaseDate),
      source_url: cleanOpt(sourceUrl),
      language: cleanOpt(language),
      difficulty: cleanOpt(difficulty),
      save_compatibility: saveCompat,
      hardware_compatibility: hwCompat,
      retroachievements: raStatus,
      summary: cleanOpt(summary),
      tags,
      patch_name: cleanOpt(manualPatchName) ?? metadata?.patch_name ?? null,
      patch_format: cleanOpt(manualPatchFormat) ?? metadata?.patch_format ?? null,
      patch_sha256: metadata?.patch_sha256 ?? null,
      patch_path: metadata?.patch_path ?? null,
      base_rom_rel: metadata?.base_rom_rel ?? modItem.parent_rel_path ?? null,
      base_rom_crc32: metadata?.base_rom_crc32 ?? parentItem?.normalized_crc32 ?? null,
      base_rom_sha256: metadata?.base_rom_sha256 ?? parentItem?.normalized_sha256 ?? null,
      derivation_id: metadata?.derivation_id ?? null,
      patch_history: metadata?.patch_history ?? [],
      updated_at_unix: metadata?.updated_at_unix ?? 0,
    };
  }

  async function saveMetadata() {
    saving = true;
    metaError = '';
    try {
      const saved = await vaultModMetaUpsert(buildRecord());
      await onSaved(saved);
      onClose();
    } catch (err) {
      metaError = errorMessage(err);
    } finally {
      saving = false;
    }
  }

  async function chooseNewPatchFile() {
    try {
      const picked = await open({
        directory: false,
        multiple: false,
        title: 'Choose updated IPS, BPS, UPS, xdelta3, PPF, APS, or RUP patch file',
      });
      if (typeof picked === 'string') {
        newPatchPath = picked;
        patchPreview = null;
        patchNotice = '';
        patchError = '';
        const pname = fileNameOnly(picked);
        const gv = guessVersion(pname);
        if (gv) newVersion = gv;
      }
    } catch (err) {
      patchError = errorMessage(err);
    }
  }

  async function previewUpdatePatch() {
    if (!parentItem || !parentAbsPath) {
      patchError = 'Link a clean base ROM first so updates never double-patch an already modified ROM.';
      return;
    }
    if (!newPatchPath.trim()) {
      patchError = 'Choose an IPS, BPS, UPS, xdelta3, PPF, APS, or RUP patch file first.';
      return;
    }
    previewing = true;
    patchError = '';
    patchNotice = '';
    try {
      const prev = await vaultPreviewPatch(parentAbsPath, newPatchPath.trim(), headerMode);
      patchPreview = prev;
      if (!outputName.trim()) {
        outputName = prev.suggested_output_name;
      }
      if (prev.warning) {
        patchError = prev.warning;
      } else {
        patchNotice = `Base ROM verified (CRC32 ${prev.base_crc32}). Ready to build clean updated ROM.`;
      }
    } catch (err) {
      patchPreview = null;
      patchError = errorMessage(err);
    } finally {
      previewing = false;
    }
  }

  async function applyPatchUpdate() {
    if (!parentItem || !newPatchPath.trim()) return;
    updatingPatch = true;
    patchError = '';
    try {
      // Persist any pending metadata edits (e.g. save compatibility) before patching
      await vaultModMetaUpsert(buildRecord());
      const res = await vaultUpdateModPatch({
        sourceId: modItem.source_id,
        modRelPath: modItem.rel_path,
        newPatchPath: newPatchPath.trim(),
        newVersion: newVersion.trim() || null,
        outputName: outputName.trim() || null,
        replaceExisting,
        updateNote: updateNote.trim() || null,
        headerMode,
      });
      const noteText =
        alsoSaveAsNote && updateNote.trim()
          ? `${newVersion.trim() ? `[${newVersion.trim()}] ` : ''}${updateNote.trim()}`
          : null;
      await onPatched(res, noteText);
      onClose();
    } catch (err) {
      patchError = errorMessage(err);
    } finally {
      updatingPatch = false;
    }
  }

  async function choosePpfUndoFile() {
    try {
      const picked = await open({
        directory: false,
        multiple: false,
        title: 'Choose PPF 3.0 patch file containing undo data',
      });
      if (typeof picked === 'string') {
        revertPpfPath = picked;
        revertError = '';
        revertNotice = '';
      }
    } catch (err) {
      revertError = errorMessage(err);
    }
  }

  async function runPpfUndo() {
    if (!revertPpfPath.trim()) {
      revertError = 'Select the PPF 3.0 patch file with embedded undo records first.';
      return;
    }
    revertingPpf = true;
    revertError = '';
    revertNotice = '';
    try {
      const recipe = await vaultRevertPpfMod({
        sourceId: modItem.source_id,
        modRelPath: modItem.rel_path,
        ppfPatchPath: revertPpfPath.trim(),
        outputName: revertOutName.trim() || null,
      });
      revertNotice = `Restored clean file ${fileNameOnly(recipe.output_rel)} (CRC32 ${recipe.output_crc32}).`;
      await onSaved(buildRecord());
    } catch (err) {
      revertError = errorMessage(err);
    } finally {
      revertingPpf = false;
    }
  }

  $: validSourceUrl = /^https?:\/\/\S+$/i.test(sourceUrl.trim()) ? sourceUrl.trim() : '';
  $: historyList = metadata?.patch_history ?? [];
</script>

{#if openModal}
  <Modal
    eyebrow="MOD INSPECTOR & PATCH LINEAGE"
    title={displayName || fileNameOnly(modItem.rel_path)}
    ariaLabel="Inspect mod metadata and patch updates"
    size="lg"
    on:close={onClose}
  >
    <div class="mim-root">
      <div class="mim-top-badges">
        <Badge tone="accent" size="sm">{category || 'Mod'}</Badge>
        {#if version}<Badge tone="info" size="sm">{version}</Badge>{/if}
        {#if author}<Badge tone="neutral" size="sm">by {author}</Badge>{/if}
        {#if metadata?.patch_format}<Badge tone="neutral" size="sm">{metadata.patch_format.toUpperCase()} patch</Badge>{/if}
      </div>

      <Tabs
        idPrefix="mim-tab"
        ariaLabel="Mod inspector sections"
        items={[
          { id: 'metadata', label: 'Metadata' },
          { id: 'patch', label: 'Patch & Updates', count: historyList.length || undefined },
        ]}
        value={activeTab}
        onChange={(next) => (activeTab = next === 'patch' ? 'patch' : 'metadata')}
      />

      {#if activeTab === 'metadata'}
        <div class="mim-panel">
          {#if metaError}
            <div class="mim-alert warn" role="alert">
              <Icon name="warning" size={14} />
              <span>{metaError}</span>
            </div>
          {/if}

          <fieldset class="mim-section">
            <legend>Identity &amp; Release</legend>
            <div class="mim-grid">
              <label class="span-2">
                <span>Display name</span>
                <input type="text" bind:value={displayName} placeholder="Mod or translation title" />
              </label>
              <label>
                <span>Category</span>
                <Select ariaLabel="Mod category" bind:value={category}>
                  {#each CATEGORY_OPTIONS as opt (opt)}
                    <option value={opt}>{opt}</option>
                  {/each}
                </Select>
              </label>
              <label>
                <span>Version</span>
                <input type="text" bind:value={version} placeholder="e.g. v1.3, 2.00a" />
              </label>
              <label>
                <span>Author / Team</span>
                <input type="text" bind:value={author} placeholder="Creator or translation group" />
              </label>
              <label>
                <span>Release date</span>
                <input type="text" bind:value={releaseDate} placeholder="YYYY-MM-DD" />
              </label>
              <label>
                <span>Language</span>
                <input type="text" bind:value={language} placeholder="e.g. English, Spanish" />
              </label>
              <label>
                <span>Difficulty / Tone</span>
                <input type="text" bind:value={difficulty} placeholder="e.g. Normal, Kaizo, Hardtype" />
              </label>
              <label class="span-2">
                <span>Source URL {#if validSourceUrl}· <a href={validSourceUrl} target="_blank" rel="noreferrer">Open</a>{/if}</span>
                <input type="url" bind:value={sourceUrl} placeholder="https://www.romhacking.net/hacks/..." />
              </label>
            </div>
          </fieldset>

          <fieldset class="mim-section">
            <legend>Compatibility &amp; Play</legend>
            <div class="mim-grid">
              <label>
                <span>Save compatibility</span>
                <Select ariaLabel="Save compatibility" bind:value={saveCompat}>
                  <option value="unknown">Unknown</option>
                  <option value="compatible">Compatible with base / prior saves</option>
                  <option value="minor_only">Compatible with minor updates only</option>
                  <option value="new_save_required">New save required</option>
                </Select>
              </label>
              <label>
                <span>Hardware / FPGA support</span>
                <Select ariaLabel="Hardware compatibility" bind:value={hwCompat}>
                  <option value="untested">Untested</option>
                  <option value="original_hardware">Original hardware / FPGA verified</option>
                  <option value="flashcart_only">Flashcart tested</option>
                  <option value="emulator_only">Emulator only (no real hardware)</option>
                </Select>
              </label>
              <label>
                <span>RetroAchievements</span>
                <Select ariaLabel="RetroAchievements support" bind:value={raStatus}>
                  <option value="unknown">Unknown</option>
                  <option value="supported">Supported</option>
                  <option value="not_supported">Not supported</option>
                </Select>
              </label>
              <label>
                <span>Tags (comma-separated)</span>
                <input type="text" bind:value={tagsText} placeholder="msu-1, qol, widescreen, color" />
              </label>
            </div>
          </fieldset>

          <fieldset class="mim-section">
            <legend>Summary / Changelog</legend>
            <label>
              <span class="sr">Summary or feature notes</span>
              <textarea rows="3" bind:value={summary} placeholder="Key features, required core settings, known issues…"></textarea>
            </label>
          </fieldset>

          <div class="mim-foot">
            {#if !confirmTrash}
              <Button variant="ghost" size="sm" on:click={() => (confirmTrash = true)}>
                <Icon name="trash" size={14} />
                Move mod to Trash
              </Button>
            {:else}
              <span class="mim-trash-confirm">
                <Button variant="danger" size="sm" disabled={trashing} on:click={moveModToTrash}>
                  {trashing ? 'Moving…' : 'Confirm move to Trash'}
                </Button>
                <Button variant="ghost" size="xs" on:click={() => (confirmTrash = false)}>Cancel</Button>
              </span>
            {/if}
            <Button variant="ghost" size="sm" on:click={onClose}>Cancel</Button>
            <Button variant="primary" size="sm" disabled={saving} on:click={saveMetadata}>
              <Icon name="check" size={14} />
              {saving ? 'Saving…' : 'Save metadata'}
            </Button>
          </div>
          {#if trashError}<p class="mim-alert warn" role="alert">{trashError}</p>{/if}
        </div>
      {:else}
        <div class="mim-panel">
          <div class="mim-lineage-card">
            <div class="mim-lineage-head">
              <strong>Current patch lineage</strong>
              <Badge tone={saveCompat === 'new_save_required' ? 'warn' : 'info'} size="sm">
                {saveCompatLabel(saveCompat)}
              </Badge>
            </div>
            <dl class="mim-facts">
              <div>
                <dt>Clean base ROM</dt>
                <dd>{parentItem ? fileNameOnly(parentItem.rel_path) : (metadata?.base_rom_rel ? fileNameOnly(metadata.base_rom_rel) : 'Not linked')}</dd>
              </div>
              <div>
                <dt>Base ROM CRC32</dt>
                <dd class="mono">{metadata?.base_rom_crc32 ?? parentItem?.normalized_crc32 ?? parentItem?.raw_crc32 ?? '—'}</dd>
              </div>
              <div>
                <dt>Applied patch</dt>
                <dd>{metadata?.patch_name ?? (manualPatchName || 'Pre-patched / unrecorded')}</dd>
              </div>
              <div>
                <dt>Patch version &amp; SHA-256</dt>
                <dd class="mono">
                  {version || '—'}
                  {metadata?.patch_sha256 ? ` · ${metadata.patch_sha256.slice(0, 12)}…` : ''}
                </dd>
              </div>
            </dl>
            {#if !metadata?.patch_name}
              <div class="mim-manual-lineage">
                <label>
                  <span>Record original patch filename (for pre-patched ROMs)</span>
                  <input type="text" bind:value={manualPatchName} placeholder="e.g. mother3_en_v1.2.ups" />
                </label>
                <label>
                  <span>Format</span>
                  <Select ariaLabel="Recorded patch format" bind:value={manualPatchFormat}>
                    <option value="">Unknown</option>
                    <option value="bps">BPS</option>
                    <option value="ips">IPS</option>
                    <option value="ips32">IPS32</option>
                    <option value="ups">UPS</option>
                    <option value="xdelta">xdelta3 / VCDIFF</option>
                    <option value="ppf">PPF</option>
                    <option value="aps_n64">APS (N64)</option>
                    <option value="aps_gba">APS (GBA)</option>
                    <option value="rup">RUP (NINJA2)</option>
                  </Select>
                </label>
                <Button variant="secondary" size="xs" disabled={saving} on:click={saveMetadata}>Record</Button>
              </div>
            {/if}
          </div>

          <div class="mim-update-card">
            <div class="mim-lineage-head">
              <strong>Update to a newer patch</strong>
              <Badge tone="accent" size="sm">Always patches clean base ROM</Badge>
            </div>

            {#if !parentItem}
              <p class="mim-muted">
                This file is not linked to a clean base ROM yet. Link its clean base ROM first so patch updates can safely build from the untouched original.
              </p>
            {:else}
              <p class="mim-muted">
                Tau applies the new <code>.ips</code>, <code>.bps</code>, <code>.ups</code>, <code>.xdelta</code>, <code>.ppf</code>, <code>.aps</code>, or <code>.rup</code> file strictly to <strong>{fileNameOnly(parentItem.rel_path)}</strong> — never double-patching the old mod.
              </p>

              <div class="mim-patch-row">
                <input
                  type="text"
                  aria-label="New patch file path"
                  placeholder="Select updated .ips, .bps, .ups, .xdelta, .ppf, .aps, or .rup patch…"
                  bind:value={newPatchPath}
                />
                <Button variant="secondary" size="sm" on:click={chooseNewPatchFile}>Browse…</Button>
                <Button variant="secondary" size="sm" disabled={previewing || !newPatchPath.trim()} on:click={previewUpdatePatch}>
                  {previewing ? 'Checking…' : 'Preview'}
                </Button>
              </div>

              {#if patchError}
                <div class="mim-alert warn" role="alert">
                  <Icon name="warning" size={14} />
                  <span>{patchError}</span>
                </div>
              {/if}
              {#if patchNotice}
                <div class="mim-alert info" role="status">
                  <Icon name="info" size={14} />
                  <span>{patchNotice}</span>
                </div>
              {/if}

              {#if patchPreview}
                <div class="mim-preview-box">
                  <span>Format: <strong>{patchPreview.format.toUpperCase()}</strong></span>
                  <span>Output size: <strong>{patchPreview.expected_output_bytes ? fmtBytes(patchPreview.expected_output_bytes) : 'Unknown'}</strong></span>
                  <span>Base CRC32: <code class="mono">{patchPreview.base_crc32}</code></span>
                </div>
                {#if patchPreview.header_note}
                  <div class="mim-alert info" role="status">
                    <Icon name="info" size={14} />
                    <span>{patchPreview.header_note}</span>
                  </div>
                {/if}
              {/if}

              {#if modItem.platform_id === 'snes' || patchPreview?.base_has_smc_header || (patchPreview && patchPreview.applied_header_mode !== 'none')}
                <div class="mim-grid">
                  <label>
                    <span>SNES 512B SMC header handling</span>
                    <Select ariaLabel="SNES SMC header handling" bind:value={headerMode} on:change={() => { if (newPatchPath.trim()) void previewUpdatePatch(); }}>
                      <option value="auto">Auto-detect (recommended)</option>
                      <option value="none">Use ROM bytes as-is</option>
                      <option value="strip_smc512">Strip 512B SMC header</option>
                      <option value="add_smc512">Add temp 512B SMC header</option>
                    </Select>
                  </label>
                </div>
              {/if}

              <div class="mim-grid">
                <label>
                  <span>New patch version</span>
                  <input type="text" bind:value={newVersion} placeholder="e.g. v1.4" />
                </label>
                <label>
                  <span>Output filename</span>
                  <input type="text" bind:value={outputName} placeholder="Patched ROM filename" />
                </label>
                <label class="span-2">
                  <span>Update / changelog note (optional)</span>
                  <input type="text" bind:value={updateNote} placeholder="e.g. Fixed softlock in Chapter 4; save compatible" />
                </label>
              </div>

              <div class="mim-toggles">
                <label class="mim-chk">
                  <input type="checkbox" bind:checked={replaceExisting} />
                  <span>Replace active mod ROM (archives previous file to <code>.tau-previous/</code>)</span>
                </label>
                <label class="mim-chk">
                  <input type="checkbox" bind:checked={alsoSaveAsNote} />
                  <span>Also save update note under Notes for this mod</span>
                </label>
              </div>

              <div class="mim-foot">
                <Button variant="ghost" size="sm" on:click={onClose}>Cancel</Button>
                <Button
                  variant="primary"
                  size="sm"
                  disabled={updatingPatch || !newPatchPath.trim() || (patchPreview !== null && !patchPreview.supported)}
                  on:click={applyPatchUpdate}
                >
                  <Icon name="arrow-clockwise" size={14} />
                  {updatingPatch ? 'Updating…' : 'Apply patch update'}
                </Button>
              </div>
            {/if}
          </div>

          <div class="mim-update-card">
            <div class="mim-lineage-head">
              <strong>Revert PPF 3.0 patch (Undo)</strong>
              <Button variant="ghost" size="xs" on:click={() => (ppfUndoOpen = !ppfUndoOpen)}>
                {ppfUndoOpen ? 'Hide' : 'Restore via PPF3 undo…'}
              </Button>
            </div>
            {#if ppfUndoOpen}
              <p class="mim-muted">
                PPF 3.0 patches created with undo data can restore a clean copy of <strong>{fileNameOnly(modItem.rel_path)}</strong> without modifying this mod file.
              </p>
              <div class="mim-patch-row">
                <input
                  type="text"
                  aria-label="PPF3 undo patch path"
                  placeholder="Path to .ppf file with undo records…"
                  bind:value={revertPpfPath}
                />
                <Button variant="secondary" size="sm" on:click={choosePpfUndoFile}>Browse…</Button>
              </div>
              <div class="mim-grid">
                <label class="span-2">
                  <span>Restored output filename (optional)</span>
                  <input type="text" bind:value={revertOutName} placeholder={`${stripExt(fileNameOnly(modItem.rel_path))} (Reverted).bin`} />
                </label>
              </div>
              {#if revertError}
                <div class="mim-alert warn" role="alert">
                  <Icon name="warning" size={14} />
                  <span>{revertError}</span>
                </div>
              {/if}
              {#if revertNotice}
                <div class="mim-alert info" role="status">
                  <Icon name="check" size={14} />
                  <span>{revertNotice}</span>
                </div>
              {/if}
              <div class="mim-foot">
                <Button variant="secondary" size="sm" disabled={revertingPpf || !revertPpfPath.trim()} on:click={runPpfUndo}>
                  <Icon name="clock-counter-clockwise" size={14} />
                  {revertingPpf ? 'Reverting…' : 'Revert to clean copy'}
                </Button>
              </div>
            {/if}
          </div>

          {#if historyList.length > 0}
            <div class="mim-history">
              <div class="mim-lineage-head">
                <strong>Patch history ({historyList.length})</strong>
              </div>
              <ul class="mim-history-list">
                {#each historyList as h, idx (h.applied_at_unix + h.patch_name + idx)}
                  <li>
                    <div class="mim-hist-top">
                      <strong>{h.patch_name}</strong>
                      <div class="mim-top-badges">
                        {#if h.version}<Badge tone="accent" size="sm">{h.version}</Badge>{/if}
                        <Badge tone="neutral" size="sm">{h.patch_format.toUpperCase()}</Badge>
                        {#if h.output_crc32}<Badge tone="info" size="sm">CRC32 {h.output_crc32}</Badge>{/if}
                      </div>
                    </div>
                    <small class="mono">{fileNameOnly(h.output_rel)} · {fmtDate(h.applied_at_unix)}</small>
                    {#if h.note}<p>{h.note}</p>{/if}
                  </li>
                {/each}
              </ul>
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </Modal>
{/if}

<style>
  .mim-root { display: flex; flex-direction: column; gap: 12px; }
  .mim-top-badges { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
  .mim-panel { display: flex; flex-direction: column; gap: 12px; }
  .mim-section {
    border: 1px solid var(--border); border-radius: 10px; padding: 12px;
    background: var(--bg-elevated); margin: 0; display: flex; flex-direction: column; gap: 8px;
  }
  .mim-section legend { padding: 0 6px; font-size: 11.5px; font-weight: 600; color: var(--text-muted); text-transform: uppercase; letter-spacing: 0.04em; }
  .mim-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(210px, 1fr)); gap: 10px; }
  .mim-grid label { display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--text-secondary); }
  .mim-grid label.span-2 { grid-column: 1 / -1; }
  .mim-grid input, .mim-section textarea, .mim-patch-row input, .mim-manual-lineage input {
    padding: 7px 9px; border-radius: 8px; border: 1px solid var(--border-strong);
    background: var(--bg-input); color: var(--text); font: inherit; font-size: 13px; width: 100%; box-sizing: border-box;
  }
  .mim-section a { color: var(--accent); text-decoration: none; }
  .mim-section a:hover { text-decoration: underline; }
  .mim-lineage-card, .mim-update-card, .mim-history {
    border: 1px solid var(--border); border-radius: 10px; padding: 12px;
    background: var(--bg-elevated); display: flex; flex-direction: column; gap: 10px;
  }
  .mim-lineage-head { display: flex; justify-content: space-between; align-items: center; gap: 8px; flex-wrap: wrap; }
  .mim-facts { display: grid; grid-template-columns: repeat(auto-fit, minmax(170px, 1fr)); gap: 10px; margin: 0; }
  .mim-facts dt { font-size: 11px; text-transform: uppercase; letter-spacing: 0.04em; color: var(--text-muted); }
  .mim-facts dd { margin: 2px 0 0; font-size: 12.5px; color: var(--text); word-break: break-word; }
  .mim-manual-lineage { display: flex; align-items: flex-end; gap: 8px; flex-wrap: wrap; padding-top: 6px; border-top: 1px solid var(--border); }
  .mim-manual-lineage label { display: flex; flex-direction: column; gap: 4px; font-size: 11.5px; color: var(--text-muted); flex: 1 1 180px; }
  .mim-patch-row { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .mim-patch-row input { flex: 1 1 240px; }
  .mim-preview-box {
    display: flex; flex-wrap: wrap; gap: 12px; font-size: 12.5px; color: var(--text-secondary);
    padding: 8px 10px; border-radius: 8px; background: var(--bg-card); border: 1px solid var(--border);
  }
  .mim-alert {
    display: flex; align-items: center; gap: 8px; padding: 8px 10px; border-radius: 8px; font-size: 12.5px;
    border: 1px solid var(--border-strong); background: var(--bg-card); color: var(--text);
  }
  .mim-toggles { display: flex; flex-direction: column; gap: 6px; }
  .mim-chk { display: inline-flex; align-items: center; gap: 7px; font-size: 12.5px; color: var(--text-secondary); cursor: pointer; }
  .mim-muted { margin: 0; font-size: 12.5px; color: var(--text-secondary); }
  .mim-history-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 8px; }
  .mim-history-list li {
    padding: 8px 10px; border-radius: 8px; border: 1px solid var(--border); background: var(--bg-card);
    display: flex; flex-direction: column; gap: 4px;
  }
  .mim-hist-top { display: flex; justify-content: space-between; align-items: center; gap: 8px; flex-wrap: wrap; }
  .mim-history-list small { color: var(--text-muted); font-size: 11.5px; }
  .mim-history-list p { margin: 0; font-size: 12.5px; color: var(--text-secondary); }
  .mim-foot { display: flex; justify-content: flex-end; gap: 8px; padding-top: 4px; flex-wrap: wrap; align-items: center; }
  .mim-trash-confirm { display: inline-flex; gap: 6px; align-items: center; margin-right: auto; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
  .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }
</style>
