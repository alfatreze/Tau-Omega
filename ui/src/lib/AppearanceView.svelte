<script lang="ts">
  // Appearance: edit extra themes for the Pocket (`tau-assets.bin`). The engine checks every theme the same way the
  // firmware's own tool does (names, brightness range, contrast on every panel and every accent the device offers) and
  // shows each colour as the Pocket will draw it (RGB565 snapping). Saving writes a file you choose; putting it on a
  // card is a separate, reviewed step that is not built yet.
  import { onDestroy } from 'svelte';
  import { open, save } from '@tauri-apps/plugin-dialog';
  import { appearanceCheck, appearanceExport, appearanceInstall, appearanceOpen, appearancePlanInstall, errorMessage, getPrefs } from './tau-api';
  import { Button, Modal, Tabs } from '@ui';
  import { MAX_THEMES, ROLE_GROUPS, newTheme } from './appearance';
  import type { AssetsInstallPlan, ThemeInput, ThemeReport } from './types';

  /** The open card's media folder (`Assets/<platform>/common`), or '' when no card is open. */
  export let mediaRoot = '';
  export let cardLabel = '';
  export let embedded = false;

  let themes: ThemeInput[] = [newTheme('MY THEME')];
  let current = 0;
  let polarity: 'dark' | 'light' = 'dark';
  let report: ThemeReport | null = null;
  let notice = '';
  let busy = false;
  let timer: ReturnType<typeof setTimeout> | undefined;

  $: theme = themes[current];
  $: pol = theme[polarity];
  $: snapped = report ? (polarity === 'dark' ? report.dark_snapped : report.light_snapped) : {};
  $: accent = (report && (polarity === 'dark' ? report.dark_accent : report.light_accent)) || pol.colors.splash_bar;
  $: checks = report ? report.checks.filter((c) => c.polarity === polarity) : [];
  $: bad = report ? report.problems.length : 0;

  // Re-check shortly after the last edit; the answer is quick but there is no reason to ask on every keystroke.
  function changed() {
    themes = themes; notice = '';
    clearTimeout(timer);
    timer = setTimeout(recheck, 150);
  }
  async function recheck() {
    const asked = current;
    try { const r = await appearanceCheck(themes[asked]); if (asked === current) report = r; }
    catch (error) { notice = errorMessage(error); }
  }
  onDestroy(() => clearTimeout(timer));
  recheck();

  function pick(i: number) { current = i; report = null; recheck(); }
  function add() {
    if (themes.length >= MAX_THEMES) return;
    let n = themes.length + 1; let name = `MY THEME ${n}`;
    while (themes.some((t) => t.name === name)) name = `MY THEME ${++n}`;
    themes = [...themes, newTheme(name)]; pick(themes.length - 1);
  }
  function remove() {
    if (themes.length < 2) return;
    themes = themes.filter((_, i) => i !== current); pick(Math.min(current, themes.length - 1));
  }
  function setName(value: string) { theme.name = value.toUpperCase(); changed(); }
  function setColor(key: string, value: string) { pol.colors[key] = value.toUpperCase(); changed(); }
  function setLuma(value: number) { pol.bg_luma = value; changed(); }

  // The file the themes were opened from: saving keeps its other sections (meter and EQ presets).
  let openedPath: string | null = null;
  async function openFile() {
    notice = '';
    const picked = await open({ multiple: false, filters: [{ name: 'Tau assets', extensions: ['bin'] }] });
    if (typeof picked !== 'string') return;
    busy = true;
    try {
      const loaded = await appearanceOpen(picked);
      if (!loaded.length) { notice = 'That file has no themes in it.'; return; }
      themes = loaded.slice(0, MAX_THEMES); pick(0); openedPath = picked;
      notice = `Opened ${loaded.length} theme${loaded.length === 1 ? '' : 's'}. Saving keeps everything else in the file (meter and EQ presets) unchanged.`;
    } catch (error) { notice = errorMessage(error); } finally { busy = false; }
  }
  async function exportFile() {
    notice = '';
    const dest = await save({ defaultPath: 'tau-assets.bin', filters: [{ name: 'Tau assets', extensions: ['bin'] }] });
    if (!dest) return;
    busy = true;
    try { const bytes = await appearanceExport(themes, dest, openedPath); notice = `Saved ${bytes} bytes to ${dest}, read back and checked${openedPath ? ' (presets from the opened file kept)' : ''}.`; }
    catch (error) { notice = errorMessage(error); } finally { busy = false; }
  }
  // ---- install to the card: plan, review, confirm ----
  let plan: AssetsInstallPlan | null = null;
  let reviewing = false;
  let planning = false;
  let installing = false;
  let installError = '';
  async function startInstall() {
    notice = ''; installError = ''; planning = true;
    try { plan = await appearancePlanInstall(themes, mediaRoot); reviewing = true; }
    catch (error) { notice = errorMessage(error); }
    finally { planning = false; }
  }
  async function confirmInstall() {
    if (!plan) return;
    installing = true; installError = '';
    try {
      // Overwriting a file you may have made by hand is backed up unless backups are switched off in Settings > Library.
      const prefs = await getPrefs();
      const backup = prefs.remove_mode === 'none' ? null : (prefs.backup_dir || prefs.default_backup_dir || null);
      const r = await appearanceInstall(themes, mediaRoot, plan.id, backup);
      reviewing = false; plan = null;
      notice = `Installed on ${cardLabel || 'the card'} (${r.bytes_written} bytes), read back and checked.${r.backup ? ` The file it replaced is saved at ${r.backup}.` : ''} Eject the card safely, start the Tau core, then pick the theme in Appearance on the Pocket.`;
    } catch (error) { installError = errorMessage(error); }
    finally { installing = false; }
  }
  const closeReview = () => { if (!installing) { reviewing = false; plan = null; installError = ''; } };
  const ratio = (n: number) => n.toFixed(2);
  const label = (c: { text: string; against: string }) => `${c.text.replace('_', ' ')} on ${c.against.replace('ramp', 'background').replace(/\//g, ' / ')}`;
</script>

<section class="page ap" class:embedded aria-labelledby={embedded ? undefined : 'ap-title'} aria-label={embedded ? 'Appearance' : undefined}>
  {#if embedded}
    <p class="lede embedded-lede">Design extra themes for the Pocket. Each has a Dark and a Light version. Colours are shown as the Pocket will draw them.</p>
  {:else}
    <header><div><p class="eyebrow">THEMES</p><h1 id="ap-title">Appearance</h1><p class="lede">Design extra themes for the Pocket. Each has a Dark and a Light version. Colours are shown as the Pocket will draw them.</p></div></header>
  {/if}

  <div class="ap-bar">
    <div class="ap-tabs-row">
      <Tabs
        variant="pill"
        idPrefix="ap"
        ariaLabel="Themes"
        items={themes.map((t, i) => ({ id: String(i), label: t.name || '(unnamed)' }))}
        value={String(current)}
        onChange={(next) => pick(Number(next))}
      />
      <Button variant="ghost" size="sm" disabled={themes.length >= MAX_THEMES} on:click={add} title={themes.length >= MAX_THEMES ? `A file holds up to ${MAX_THEMES} themes.` : ''}>+ New theme</Button>
    </div>
    <div class="ap-actions">
      <Button variant="ghost" size="sm" disabled={busy} on:click={openFile}>Open file…</Button>
      <Button variant="ghost" size="sm" disabled={busy || planning || bad > 0 || !mediaRoot} title={!mediaRoot ? 'Open a card in Cards first.' : bad ? 'Fix the problems below first.' : ''} on:click={startInstall}>{planning ? 'Preparing…' : `Install on ${cardLabel || 'card'}…`}</Button>
      <Button variant="primary" size="sm" disabled={busy || bad > 0} title={bad ? 'Fix the problems below first.' : ''} on:click={exportFile}>Save tau-assets.bin…</Button>
    </div>
  </div>
  {#if notice}<p class="ap-notice" role="status">{notice}</p>{/if}

  <div class="ap-grid">
    <div class="ap-edit">
      <label class="ap-field">Name
        <input type="text" value={theme.name} maxlength="15" spellcheck="false" on:input={(e) => setName(e.currentTarget.value)} />
        <span class="muted">Capital letters, digits, space, _ and - (the Pocket’s font has capitals only).</span>
      </label>
      <Tabs
        variant="pill"
        idPrefix="ap-pol"
        ariaLabel="Version"
        items={[
          { id: 'dark', label: 'Dark' },
          { id: 'light', label: 'Light' },
        ]}
        value={polarity}
        onChange={(next) => (polarity = next === 'light' ? 'light' : 'dark')}
      />
      <label class="ap-field">Background brightness: {pol.bg_luma}
        <input type="range" min="20" max="235" value={pol.bg_luma} on:input={(e) => setLuma(+e.currentTarget.value)} />
        <span class="muted">How bright the gradient behind the screen is up to TAU 0.8 (20 to 235). TAU 0.9 does not use it.</span>
      </label>
      {#each ROLE_GROUPS as group}
        <fieldset>
          <legend>{group.title}</legend>
          {#each group.roles as r}
            <div class="ap-role">
              <input type="color" aria-label={`${r.label} colour`} value={pol.colors[r.key]} on:input={(e) => setColor(r.key, e.currentTarget.value)} />
              <span class="ap-name"><b>{r.label}</b><span class="muted">{r.hint}</span></span>
              <code title="As the Pocket will draw it">{snapped[r.key] ?? pol.colors[r.key]}</code>
            </div>
          {/each}
        </fieldset>
      {/each}
    </div>

    <aside class="ap-side" aria-label="Preview and checks">
      <div class="ap-preview" style="background:{snapped.bg_bottom ?? pol.colors.bg_bottom}">
        <div class="ap-card" style="background:{snapped.surface ?? pol.colors.surface}; color:{snapped.text_primary ?? pol.colors.text_primary}">
          <b>Now playing</b>
          <span style="color:{snapped.text_secondary ?? pol.colors.text_secondary}">Artist · Album</span>
          <i style="background:{snapped.surface_track ?? pol.colors.surface_track}"><u style="background:{accent}"></u></i>
          <em style="background:{accent}; color:{snapped.on_accent ?? pol.colors.on_accent}">Selected row</em>
          <small style="color:{snapped.faint ?? pol.colors.faint}">track-01.flac</small>
        </div>
        <div class="ap-chrome" style="background:{snapped.surface ?? pol.colors.surface}; color:{snapped.text_primary ?? pol.colors.text_primary}"><b style="color:{accent}">LIBRARY</b> <span style="color:{snapped.text_secondary ?? pol.colors.text_secondary}">QUEUE</span> B BACK</div>
      </div>
      <p class="muted">A rough sketch of TAU 0.9 with the real colours, not the real layout. The accent is made from “Accent and splash bar” so that it stays readable. Up to TAU 0.8 the background is a gradient, and the accent is the one chosen on the Pocket.</p>

      <h3>Readability</h3>
      {#if report && !report.problems.length}<p class="ap-ok" role="status">This theme is readable in TAU 0.9 and in earlier versions, so it can be saved.</p>{/if}
      {#if report && report.problems.length}
        <ul class="ap-problems" role="alert">{#each report.problems as p}<li>{p}</li>{/each}</ul>
      {/if}
      <table>
        <caption class="sr-only">Contrast for the {polarity} version</caption>
        <thead><tr><th>Check</th><th>TAU</th><th>Ratio</th><th>Needs</th><th></th></tr></thead>
        <tbody>{#each checks as c}<tr class:low={!c.ok}><td>{label(c)}</td><td>{c.player === '0.9' ? '0.9' : 'to 0.8'}</td><td>{ratio(c.worst)}</td><td>{c.needed}</td><td>{c.ok ? 'OK' : 'Too faint'}</td></tr>{/each}</tbody>
      </table>
    </aside>
  </div>
  {#if themes.length > 1}<p><Button variant="ghost" size="sm" on:click={remove}>Delete “{theme.name}”</Button></p>{/if}
</section>

{#if reviewing && plan}
  <Modal title={`Install on ${cardLabel || 'the card'}?`} titleId="ap-rev" size="sm" busy={installing} on:close={closeReview}>
    <dl class="ap-rev-dl">
      <div><dt>Themes</dt><dd>{plan.themes.join(', ')}</dd></div>
      <div><dt>Writes</dt><dd>{plan.destination} ({plan.bytes} bytes)</dd></div>
      <div><dt>Replaces</dt><dd>{#if plan.existing}a {plan.existing.readable ? 'theme file' : 'file that is not a readable theme file'} ({plan.existing.bytes} bytes{plan.existing.themes.length ? `, holding ${plan.existing.themes.join(', ')}` : ''}), saved to your backup folder first{:else}nothing, there is no theme file on the card yet{/if}</dd></div>
      <div><dt>Read by</dt><dd>{#if plan.readers.length}{plan.readers.map((r) => `${r.core_id} ${r.version}${r.declares_slot ? '' : ' (does not ask for it)'}`).join(', ')}{:else}no core on this card{/if}</dd></div>
    </dl>
    {#if plan.interrupted_install}<p class="ap-warn">An earlier install was interrupted. The old file is put back first.</p>{/if}
    {#each plan.warnings as w}<p class="ap-warn" role="note">{w}</p>{/each}
    {#if installError}<p class="ap-bad" role="alert">{installError}</p>{/if}
    <svelte:fragment slot="footer">
      <Button variant="ghost" size="sm" disabled={installing} on:click={closeReview}>Cancel</Button>
      <Button variant="primary" size="sm" autofocus={true} disabled={installing} on:click={confirmInstall}>{installing ? 'Installing…' : 'Install'}</Button>
    </svelte:fragment>
  </Modal>
{/if}

<style>
  .ap-rev-dl{margin:0;display:grid;gap:8px}.ap-rev-dl div{display:grid;grid-template-columns:90px 1fr;gap:10px}
  .ap-rev-dl dt{color:var(--text-secondary);font-size:12px}.ap-rev-dl dd{margin:0;font-size:13px;overflow-wrap:anywhere}
  .ap-warn{margin:0;color:var(--warn-text);font-size:13px}.ap-bad{margin:0;color:var(--danger-text);font-size:13px}
  .ap input[type=text]{width:100%}
  .ap input[type=range]{width:100%;accent-color:var(--accent)}
  .ap-field{font-size:12px;font-weight:650;color:var(--text-secondary)}
  .ap{display:grid;gap:14px;align-content:start}
  .page.embedded{max-width:none;padding:4px 0 16px;margin:0}
  .embedded-lede{margin:0 0 4px;font-size:13.5px}
  .ap-bar{display:flex;gap:12px;flex-wrap:wrap;justify-content:space-between;align-items:center}
  .ap-tabs-row,.ap-actions{display:flex;gap:6px;flex-wrap:wrap;align-items:center}
  .ap-notice{margin:0;padding:8px 12px;border:1px solid var(--border);background:var(--bg-surface);border-radius:8px}
  .ap-grid{display:grid;grid-template-columns:minmax(0,3fr) minmax(280px,2fr);gap:18px;align-items:start}
  @media (max-width:820px){.ap-grid{grid-template-columns:1fr}}
  .ap-edit{display:grid;gap:12px}
  .ap-field{display:grid;gap:4px}
  fieldset{border:1px solid var(--border);border-radius:10px;padding:8px 12px;display:grid;gap:8px;background:var(--bg-surface)}
  legend{padding:0 6px;color:var(--accent)}
  .ap-role{display:grid;grid-template-columns:44px 1fr auto;gap:10px;align-items:center}
  .ap-role input[type=color]{width:44px;height:32px;padding:0;border:1px solid var(--border);background:none;border-radius:6px}
  .ap-name{display:grid;gap:1px}.ap-name .muted{font-size:12px}
  code{font-size:12px}
  .ap-side{position:sticky;top:8px;display:grid;gap:10px;align-content:start}
  .ap-preview{border:1px solid var(--border);border-radius:10px;padding:14px;display:grid;gap:10px}
  .ap-card{border-radius:8px;padding:10px;display:grid;gap:4px}
  .ap-card i{display:block;height:6px;border-radius:3px;overflow:hidden}.ap-card u{display:block;height:100%;width:40%}
    .ap-card em{font-style:normal;border-radius:4px;padding:2px 6px;justify-self:start;font-size:12px}
  .ap-chrome{border-radius:6px;padding:6px 10px;font-size:12px}
  .ap-ok{color:var(--accent);margin:0}
  .ap-problems{margin:0;padding-left:18px;color:var(--danger-text)}
  table{width:100%;border-collapse:collapse;font-size:13px}
  th,td{text-align:left;padding:3px 6px;border-bottom:1px solid var(--border)}
  tr.low td{color:var(--danger-text)}
  .sr-only{position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0 0 0 0)}
</style>
