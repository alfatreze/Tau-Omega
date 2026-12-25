<script lang="ts">
  // Updates for Tau Omega itself (not the Tau core: that is UpdateBanner). `manual` shows a card with a "Check now" button and
  // update history viewer for the Settings page; otherwise it is a bar that appears at start-up when a newer build exists.
  // Nothing is downloaded or installed until the user presses Update; the installer is verified against the built-in key first.
  import { onMount } from 'svelte';
  import { Badge, Button, Icon, Modal } from '@ui';
  import { getPrefs, omegaBuildInfo, omegaChangelog, omegaUpdateCheck, omegaUpdateInstall, setPrefs } from './tau-api';
  import { errorMessage } from './backend';
  import type { OmegaBuildInfo, OmegaChangelog, OmegaUpdate } from './types';
  export let manual = false;

  const GITHUB_RELEASES = 'https://github.com/alfatreze/Tau-Omega/releases';

  let found: OmegaUpdate | null = null;
  type Channel = 'auto' | 'stable' | 'experimental' | 'dev';
  let channel: Channel = 'auto';
  let buildInfo: OmegaBuildInfo | null = null;

  function normalizeChannel(raw: string | undefined): Channel {
    if (raw === 'preview') return 'experimental';
    if (raw === 'stable' || raw === 'experimental' || raw === 'dev') return raw;
    return 'auto';
  }

  async function chooseChannel(value: Channel) {
    try { const p = await getPrefs(); await setPrefs({ ...p, omega_channel: value }); channel = value; found = null; await check(true); }
    catch (error) { notice = errorMessage(error); }
  }
  let checked = false; let busy = false; let installing = false; let notice = ''; let dismissed = false;

  let historyOpen = false;
  let changelog: OmegaChangelog | null = null;
  let changelogLoading = false;
  let changelogError = '';

  async function openHistory() {
    historyOpen = true;
    if (changelog && !changelogError) return;
    await loadHistory();
  }

  async function loadHistory() {
    changelogLoading = true;
    changelogError = '';
    try {
      changelog = await omegaChangelog();
    } catch (error) {
      changelogError = errorMessage(error);
    } finally {
      changelogLoading = false;
    }
  }

  function channelHint(c: Channel): string {
    if (c === 'experimental') {
      return 'Experimental builds publish automatically from main and wear a red app icon. Your library, settings, and overrides are shared with Stable so you can switch back anytime.';
    }
    if (c === 'stable') {
      return 'Only tagged Stable releases are offered. Switching to Stable from an Experimental or Dev build preserves your library and settings.';
    }
    if (c === 'dev') {
      return 'Dev builds are local test builds you install yourself, like the ones in releases/dev-builds. No updates are offered.';
    }
    return 'A Stable release follows Stable, an Experimental build follows Experimental, and a Dev build gets no offers.';
  }

  const hasSectionItems = (c: OmegaChangelog['experimental']) => {
    if (!c) return false;
    const s = c.sections;
    return s.added.length + s.changed.length + s.fixed.length + s.other.length > 0;
  };

  async function check(report: boolean) {
    busy = true; notice = '';
    try { found = await omegaUpdateCheck(!manual); checked = true; if (report && !found) notice = 'Tau Omega is up to date.'; }
    catch (error) { if (report) notice = errorMessage(error); }
    finally { busy = false; }
  }
  async function install() {
    installing = true; notice = '';
    try { await omegaUpdateInstall(!manual); } catch (error) { notice = errorMessage(error); installing = false; }
  }
  onMount(async () => {
    void omegaBuildInfo().then((info) => { buildInfo = info; }, () => {});
    if (manual) { try { channel = normalizeChannel((await getPrefs()).omega_channel); } catch { /* the default stays */ } return; }
    try { const prefs = await getPrefs(); if (prefs.update_notice_shown && prefs.check_updates) await check(false); } catch { /* stays quiet */ }
  });
</script>

{#if manual}
  <section class="ou-card" aria-labelledby="ou-title">
    <div class="ou-title-row">
      <h2 id="ou-title">Tau Omega updates</h2>
      {#if buildInfo?.is_experimental}
        <Badge tone="danger" size="sm">Experimental {buildInfo.version}</Badge>
      {/if}
    </div>
    <p class="muted">Checks GitHub for a newer Tau Omega. Only the public update file is requested; nothing about you or your card is sent.</p>
    <label class="ou-channel">Update channel
      <select aria-label="Update channel" value={channel} on:change={(e) => chooseChannel(e.currentTarget.value as Channel)}>
        <option value="auto">Automatic (follows this build)</option>
        <option value="stable">Stable: published releases</option>
        <option value="experimental">Experimental: latest main builds</option>
        <option value="dev">Dev: test builds, installed by hand</option>
      </select>
    </label>
    <p class="muted ou-hint">{channelHint(channel)}</p>
    <div class="ou-row">
      <Button variant="secondary" size="sm" disabled={busy || installing} on:click={() => check(true)}>{busy ? 'Checking…' : 'Check now'}</Button>
      <Button variant="ghost" size="sm" on:click={openHistory}><Icon name="clock-counter-clockwise" size={14} /> View history</Button>
      {#if found}<Button variant="primary" size="sm" disabled={installing} on:click={install}>{installing ? 'Installing…' : found.switch ? `Switch to ${found.version}` : `Update to ${found.version}`}</Button>{/if}
    </div>
    {#if found}<p>{found.switch ? `Switch to ${found.channel}: version ${found.version}` : `Version ${found.version} is available${found.channel === 'experimental' ? ' on the experimental channel' : ''}`} (you have {found.current}). Tau Omega restarts to finish.{found.switch ? ' Your settings are kept.' : ''}</p>{#if found.notes}<pre class="ou-notes">{found.notes}</pre>{/if}{/if}
    {#if notice}<p role="status">{notice}</p>{/if}
  </section>
{:else if found && !dismissed}
  <div class="ou-bar" role="status">
    <span>Tau Omega {found.version} is available{found.channel === 'experimental' ? ' on the experimental channel' : ''} (you have {found.current}). It downloads a signed installer and restarts the app.</span>
    <span class="ou-actions">
      <Button variant="primary" size="sm" disabled={installing} on:click={install}>{installing ? 'Installing…' : 'Update Tau Omega'}</Button>
      <Button variant="ghost" size="sm" disabled={installing} on:click={() => (dismissed = true)}>Not now</Button>
    </span>
    {#if notice}<span class="ou-error" role="alert">{notice}</span>{/if}
  </div>
{/if}

{#if historyOpen}
  <Modal title="Update history" titleId="ou-history-title" size="lg" closeAriaLabel="Close update history" on:close={() => (historyOpen = false)}>
    <div class="ou-hist" data-testid="ou-history">
      {#if changelogLoading}
        <p class="muted" role="status">Loading update history…</p>
      {:else if changelogError}
        <div class="ou-hist-err" role="alert">
          <p>{changelogError}</p>
          <div class="ou-row">
            <Button variant="secondary" size="sm" on:click={loadHistory}><Icon name="arrow-clockwise" size={14} /> Try again</Button>
            <a class="ou-ext" href={GITHUB_RELEASES} target="_blank" rel="noreferrer">Open GitHub releases <Icon name="arrow-right" size={13} /></a>
          </div>
        </div>
      {:else if changelog}
        {#if changelog.experimental}
          {@const exp = changelog.experimental}
          <section class="ou-hist-block" aria-label="Experimental channel changes">
            <div class="ou-hist-head">
              <div class="ou-hist-title">
                <Badge tone="danger" size="sm">Experimental</Badge>
                <strong>{exp.version}</strong>
              </div>
              <span class="ou-hist-meta">{exp.date}{exp.since_stable ? ` · since ${exp.since_stable}` : ''}</span>
            </div>
            {#if hasSectionItems(exp)}
              <div class="ou-sections">
                {#each [
                  { label: 'New', items: exp.sections.added },
                  { label: 'Changed', items: exp.sections.changed },
                  { label: 'Fixed', items: exp.sections.fixed },
                  { label: 'Known problems', items: exp.sections.other },
                ] as group}
                  {#if group.items.length > 0}
                    <div class="ou-sec">
                      <h4>{group.label}</h4>
                      <ul>
                        {#each group.items as item}
                          <li>{item}</li>
                        {/each}
                      </ul>
                    </div>
                  {/if}
                {/each}
              </div>
            {:else}
              <p class="muted">No user-facing changes recorded yet since {exp.since_stable || 'the last Stable release'}.</p>
            {/if}
            {#if exp.compare_url}
              <p class="ou-compare-row"><a class="ou-ext" href={exp.compare_url} target="_blank" rel="noreferrer">Compare diff on GitHub <Icon name="arrow-right" size={13} /></a></p>
            {/if}
          </section>
        {/if}

        <section class="ou-hist-block" aria-label="Stable release history">
          <h3>Stable releases</h3>
          {#if changelog.stable.length === 0}
            <p class="muted">No Stable release notes listed here yet.</p>
          {:else}
            <div class="ou-stable-list">
              {#each changelog.stable as rel (rel.version)}
                <article class="ou-stable-item">
                  <div class="ou-hist-head">
                    <strong>{rel.version}</strong>
                    <span class="ou-hist-meta">{rel.date}</span>
                  </div>
                  {#if rel.summary}
                    <p class="ou-stable-sum">{rel.summary}</p>
                  {/if}
                  {#if rel.url}
                    <a class="ou-ext" href={rel.url} target="_blank" rel="noreferrer">Release notes <Icon name="arrow-right" size={12} /></a>
                  {/if}
                </article>
              {/each}
            </div>
          {/if}
        </section>
      {/if}
    </div>
    <svelte:fragment slot="footer">
      <a class="ou-ext" href={changelog?.releases_url || GITHUB_RELEASES} target="_blank" rel="noreferrer">All releases on GitHub <Icon name="arrow-right" size={13} /></a>
      <Button variant="secondary" size="sm" on:click={() => (historyOpen = false)}>Close</Button>
    </svelte:fragment>
  </Modal>
{/if}

<style>
  .ou-bar{display:flex;flex-wrap:wrap;gap:10px 16px;align-items:center;justify-content:space-between;margin:12px 16px 14px;padding:12px 56px 12px 16px;border:1px solid var(--border-strong);border-radius:10px;background:var(--info-bg);color:var(--text);font-size:13px;line-height:1.5}
  .ou-actions,.ou-row{display:flex;gap:8px;flex-wrap:wrap;align-items:center}
  .ou-error{flex-basis:100%;color:var(--danger-text)}
  .ou-card{display:grid;gap:8px;max-width:820px;margin:0 0 14px;padding:22px 24px;border:1px solid var(--border);border-radius:12px;background:var(--bg-card)}
  .ou-title-row{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
  .ou-card h2,.ou-card p{margin:0}
  .ou-card .muted{color:var(--text-muted);font-size:13px;line-height:1.5}
  .ou-channel{display:grid;gap:4px;font-size:12.5px;color:var(--text-secondary)}.ou-channel select{background-color:var(--bg-app);border-color:var(--border);max-width:360px}.ou-hint{font-size:12px}
  .ou-notes{white-space:pre-wrap;margin:0;font-size:12px;max-height:160px;overflow:auto;padding:10px 12px;border-radius:8px;border:1px solid var(--border);background:var(--bg-app)}
  .ou-hist{display:grid;gap:16px}
  .ou-hist-err{display:grid;gap:10px}
  .ou-hist-err p{margin:0;color:var(--danger-text)}
  .ou-hist-block{display:grid;gap:10px;padding:14px 16px;border-radius:10px;border:1px solid var(--border);background:var(--bg-surface)}
  .ou-hist-block h3{margin:0;font-size:14px}
  .ou-hist-head{display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap}
  .ou-hist-title{display:flex;align-items:center;gap:8px}
  .ou-hist-meta{font-size:12px;color:var(--text-muted)}
  .ou-sections{display:grid;gap:10px}
  .ou-sec h4{margin:0 0 4px;font-size:12px;text-transform:uppercase;letter-spacing:.04em;color:var(--text-muted)}
  .ou-sec ul{margin:0;padding-left:18px;display:grid;gap:4px;font-size:13px;line-height:1.45}
  .ou-compare-row{margin:0}
  .ou-stable-list{display:grid;gap:10px}
  .ou-stable-item{display:grid;gap:4px;padding-top:10px;border-top:1px solid var(--border-subtle)}
  .ou-stable-item:first-child{padding-top:0;border-top:0}
  .ou-stable-sum{margin:0;font-size:12.5px;color:var(--text-secondary);line-height:1.45}
  .ou-ext{display:inline-flex;align-items:center;gap:4px;font-size:12.5px;color:var(--accent-soft-text,var(--accent));text-decoration:none}
  .ou-ext:hover{text-decoration:underline}
</style>
