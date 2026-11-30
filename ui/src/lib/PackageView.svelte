<script lang="ts">
  import { Badge, Button } from '@ui';
  import UpdatePlanView from './UpdatePlanView.svelte';
  import { open as pickMany } from '@tauri-apps/plugin-dialog';
  import type { Core, PackageManifest, PackagePlan, PackageReport, RemovePlan, RemoveReport } from './types';
  export let zipPath = ''; export let cardPath = '';
  export let chooseZip: () => void; export let chooseCard: () => void;
  export let inspect: () => void; export let manifest: PackageManifest | null = null; export let inspectNotice = '';
  export let review: () => void; export let plan: PackagePlan | null = null; export let planNotice = '';
  export let confirm: () => void; export let report: PackageReport | null = null; export let confirmNotice = '';

  export let loadCoresToRemove: () => void; export let removeCores: Core[] = []; export let removeCoresNotice = '';
  export let removeKeepMedia = true; export let removeCoreId = ''; export let reviewRemove: () => void; export let removePlan: RemovePlan | null = null; export let removePlanNotice = '';
  export let confirmRemove: () => void; export let removeReport: RemoveReport | null = null; export let removeConfirmNotice = '';

  /** More packages to install in the same reviewed step as the one above. */
  let more: string[] = [];
  async function addMore() {
    const r = await pickMany({ multiple: true, title: 'Choose more core zips', filters: [{ name: 'Core zip', extensions: ['zip'] }] });
    const list = r == null ? [] : Array.isArray(r) ? r : [r];
    more = [...new Set([...more, ...list.filter((p) => p !== zipPath)])];
  }
  $: zipsAll = more.length ? [zipPath, ...more] : [];
  const name = (p: string) => p.split('/').pop() ?? p;
  const size = (bytes: number) => bytes < 1024 ? `${bytes} B` : bytes < 1024 * 1024 * 1024 ? `${(bytes / 1024 / 1024).toFixed(1)} MB` : `${(bytes / 1024 / 1024 / 1024).toFixed(2)} GB`;
  const STATE_LABEL: Record<string, string> = { only_left: 'New', different: 'Update', identical: 'Unchanged', only_right: 'Card only' };
</script>
<section class="page" aria-labelledby="package-title">
  <header><div><p class="eyebrow">CORE PACKAGES</p><h1 id="package-title">Packages</h1><p class="lede">Inspect a release zip, plan what installing or updating it would change, then confirm. Every write is verified against the zip immediately before and after.</p></div></header>

  <section class="settings-card">
    <div style="width:100%">
      <h2>Choose a package and a card</h2>
      <label for="package-zip">Release package (.zip)</label>
      <div class="picker-row"><input id="package-zip" bind:value={zipPath} placeholder="/Users/me/Downloads/alfatreze.TAU_0.4.0.zip"/><Button on:click={chooseZip}>Choose</Button></div>
      <label for="package-card">Staging card folder</label>
      <div class="picker-row"><input id="package-card" bind:value={cardPath} placeholder="/Volumes/My Pocket"/><Button on:click={chooseCard}>Choose</Button></div>
      <Button variant="primary" disabled={!zipPath.trim()} on:click={inspect}>Inspect package</Button>
      <Button variant="ghost" on:click={addMore}>Add more packages…</Button>
      {#if more.length}<ul class="more-zips" aria-label="More packages to install together">{#each more as z}<li>{name(z)} <Button variant="ghost" size="xs" ariaLabel={`Remove ${name(z)}`} on:click={() => (more = more.filter((x) => x !== z))}>Remove</Button></li>{/each}</ul>{/if}
      <p class="notice" role="status">{inspectNotice}</p>
    </div>
  </section>

  {#if manifest}
    <section class="settings-card">
      <div style="width:100%">
        <h2>{manifest.core_ids.join(', ') || 'No core found'}</h2>
        <p>{manifest.entries.length} files in this package.</p>
        <Button variant="ghost" disabled={!cardPath.trim()} on:click={review}>Plain file plan (no backup or cleanup)</Button>
        <p class="notice" role="status">{planNotice}</p>
      </div>
    </section>
  {/if}

  {#if manifest}<UpdatePlanView {zipPath} zips={zipsAll} {cardPath} />{/if}

  {#if plan}
    <section class="comparison-counts package-counts">
      <span><b>{plan.new_files}</b> new</span>
      <span><b>{plan.updated_files}</b> updated</span>
      <span><b>{plan.unchanged_files}</b> unchanged</span>
    </section>
    <section class="settings-card">
      <div style="width:100%">
        <h2>{size(plan.bytes_to_write)} to write</h2>
        <p class="safety">Only files this package declares are touched. Every entry is re-hashed against the zip immediately before writing and the written file is read back and verified after.</p>
        <Button variant="danger" on:click={confirm}>Confirm and install</Button>
        <p class="notice" role="status">{confirmNotice}</p>
      </div>
    </section>
    <section class="difference-section">
      <ul class="difference-list">
        {#each plan.items as item}
          <li><span class={`difference ${item.state}`}>{STATE_LABEL[item.state] ?? item.state}</span><span>{item.path}</span><span>{size(item.bytes)}</span></li>
        {/each}
      </ul>
    </section>
  {/if}

  {#if report}
    <section class="settings-card"><div><h2>Installed</h2><p>{report.written} files written · {report.unchanged} already up to date · {size(report.bytes_written)} written</p></div><Badge tone="accent">Verified</Badge></section>
  {/if}

  <header><div><p class="eyebrow">REMOVE</p><h2>Remove an installed core</h2><p class="lede">Checks every other installed core on this card first. Files shared with another core (the platform's <code>Assets/&lt;platform&gt;/common</code> media root and its <code>Platforms</code> entry) are only removed when no sibling core still needs them.</p></div></header>

  <section class="settings-card">
    <div style="width:100%">
      <h2>Choose a card</h2>
      <p>Uses the staging card folder above.</p>
      <Button variant="primary" disabled={!cardPath.trim()} on:click={loadCoresToRemove}>List installed cores</Button>
      <p class="notice" role="status">{removeCoresNotice}</p>
    </div>
  </section>

  {#if removeCores.length}
    <section class="settings-card">
      <div style="width:100%">
        <h2>Pick a core to remove</h2>
        <label for="remove-core-select">Installed core</label>
        <select id="remove-core-select" bind:value={removeCoreId}>
          <option value="" disabled>Choose a core…</option>
          {#each removeCores as core}<option value={core.id}>{core.id} ({core.platform}, v{core.version})</option>{/each}
        </select>
        <label class="keep-media"><input type="checkbox" bind:checked={removeKeepMedia} /> Keep my library, music and theme file (only the core's own files are removed)</label>
        <Button variant="primary" disabled={!removeCoreId} on:click={reviewRemove}>Plan removal</Button>
        <p class="notice" role="status">{removePlanNotice}</p>
      </div>
    </section>
  {/if}

  {#if removePlan}
    <section class="settings-card">
      <div style="width:100%">
        <h2>{removePlan.files_to_remove} files · {size(removePlan.bytes_to_remove)} to delete</h2>
        {#if removePlan.media_kept}
          <p class="safety">Your library, music, covers and theme file under <code>Assets/{removePlan.platform}/common</code> stay on the card.</p>
        {/if}
        {#if removePlan.platform_shared}
          <p class="safety">Another installed core still uses platform <code>{removePlan.platform}</code>, so its shared <code>Assets/{removePlan.platform}/common</code> and <code>Platforms</code> files are kept.</p>
        {:else if removePlan.platform}
          <p class="safety">No other installed core uses platform <code>{removePlan.platform}</code>, so its shared platform files are removed too.</p>
        {/if}
        <ul class="difference-list remove-list">
          {#each removePlan.paths as removePath}<li><span>{removePath}</span></li>{/each}
        </ul>
        <Button variant="danger" on:click={confirmRemove}>Confirm and remove</Button>
        <p class="notice" role="status">{removeConfirmNotice}</p>
      </div>
    </section>
  {/if}

  {#if removeReport}
    <section class="settings-card"><div><h2>Removed</h2><p>{removeReport.removed_files} files deleted · {size(removeReport.bytes_removed)} freed</p></div><Badge tone="accent">Verified</Badge></section>
  {/if}
</section>
<style>
  .more-zips{list-style:none;margin:8px 0 0;padding:0;font-size:12.5px;color:var(--text-secondary)}.more-zips li{display:flex;gap:10px;align-items:center;padding:3px 0}
  .package-counts { max-width: 540px; }
  .difference-section { max-width: 720px; }
  .difference-list { padding: 0; margin: 0; border: 1px solid var(--border-strong); border-radius: 9px; overflow: auto; max-height: 380px; }
  .difference-list li { display: grid; grid-template-columns: 90px 1fr 90px; gap: 12px; align-items: center; padding: 10px 12px; border-bottom: 1px solid var(--border); font-size: 12px; color: var(--text-secondary); }
  .difference-list li:last-child { border-bottom: 0; }
  .difference-list li > span:last-child { color: var(--text-muted); text-align: right; }
  .difference { font-size: 11px; font-weight: 700; }
  .difference.only_left { color: var(--accent); }
  .difference.different { color: var(--warn-text); }
  .difference.identical { color: var(--text-muted); }
  .difference.only_right { color: var(--danger-text); }
  .remove-list li { display: block; }
  .remove-list li > span { color: var(--text-secondary); }
</style>
