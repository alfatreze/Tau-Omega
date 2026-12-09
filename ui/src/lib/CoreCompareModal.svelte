<script lang="ts">
  import { Badge, Button, Icon, Modal } from '@ui';
  import { errorMessage } from './backend';
  import { marketplaceCompareCores, marketplaceCompareSummarize } from './tau-api';
  import type { CompareResponse, CompareSummary, FactState, FactValue } from './types';

  /** The cores to compare (2 to 4 catalog ids). */
  export let coreIds: string[] = [];
  /** The platform the cores share, for the subtitle ('' when they come from several). */
  export let platformLabel = '';
  /** Whether a core is already on the open card (its column shows Installed instead of Install). */
  export let isInstalled: (id: string) => boolean = () => false;
  /** Starts the install of one core (the Marketplace opens its page and its review). */
  export let onInstall: (id: string) => void = () => {};
  export let onClose: () => void = () => {};

  let data: CompareResponse | null = null;
  let loading = false;
  let error = '';
  let showAll = false;
  let summary: CompareSummary | null = null;
  let summaryBusy = false;
  let summaryError = '';
  let token = 0;
  let loadedKey = '';

  $: key = coreIds.join('|');
  $: if (key && key !== loadedKey) { loadedKey = key; void load(false); }

  async function load(force: boolean) {
    const mine = ++token;
    loading = true; error = '';
    if (force) { summary = null; summaryError = ''; }
    try {
      const res = await marketplaceCompareCores(coreIds, force);
      if (mine === token) data = res;
    } catch (e) {
      if (mine === token) error = errorMessage(e);
    } finally {
      if (mine === token) loading = false;
    }
  }

  async function summarize() {
    summaryBusy = true; summaryError = '';
    try { summary = await marketplaceCompareSummarize(coreIds); }
    catch (e) { summaryError = errorMessage(e); }
    finally { summaryBusy = false; }
  }

  $: rows = data?.rows ?? [];
  $: differing = rows.filter((r) => r.differs);
  $: same = rows.filter((r) => !r.differs);
  $: visibleRows = showAll ? rows : differing;
  $: bullets = (summary?.text ?? '').split('\n').map((l) => l.replace(/^\s*[•*-]\s*/, '').trim()).filter(Boolean);
  $: withQuotes = (data?.cores ?? []).filter((c) => c.readme_quotes.length);

  /** Rows that state a value (a date, a count, a firmware) rather than a yes/no: a found value shows as plain text. */
  const INFO_ROWS = new Set(['last_release', 'activity', 'min_firmware', 'license', 'menu_features']);
  const STATE_LABEL: Record<FactState, string> = { yes: 'Yes', no: 'No', partial: 'Partial', not_stated: 'Not stated' };
  const stateTone = (s: FactState): 'accent' | 'warn' | 'neutral' => (s === 'yes' ? 'accent' : s === 'partial' ? 'warn' : 'neutral');
  const stateIcon = (s: FactState) => (s === 'yes' ? 'check' : s === 'no' ? 'x' : s === 'partial' ? 'warning' : 'info');
  const provenance = (c: { extracted_from_zip: boolean; release_tag: string }) =>
    c.extracted_from_zip ? `Read from release${c.release_tag ? ` ${c.release_tag}` : ''}` : 'Catalog data only';
  const sourceTitle = (v: FactValue) => (v.source ? `Source: ${v.source}` : 'Source not recorded');
  const provider = (p: string) => (p === 'offline' ? 'Built-in summary' : p === 'offline (fallback)' ? 'Built-in summary (Bit unavailable)' : p);
</script>

<Modal title="Compare cores" titleId="cmp-title" size="2xl" className="cmp-modal" {onClose}>
  <div slot="header" class="cmp-head">
    <div class="cmp-titles">
      <h2 id="cmp-title">Compare cores</h2>
      <p class="cmp-sub">{coreIds.length} {platformLabel ? `${platformLabel} ` : ''}cores · facts read from each release package</p>
    </div>
    <div class="cmp-actions">
      <Button variant="ghost" size="sm" disabled={loading} on:click={() => load(true)}><Icon name="arrow-clockwise" size={14} /> Refresh</Button>
      <Button variant="secondary" size="sm" disabled={loading || !!error || !data || summaryBusy} on:click={summarize}><Icon name="sparkle" size={14} /> {summaryBusy ? 'Asking Bit…' : 'Summarize with Bit'}</Button>
      <Button variant="ghost" size="sm" iconOnly ariaLabel="Close comparison" title="Close" on:click={onClose}><Icon name="x" size={14} /></Button>
    </div>
  </div>

  {#if loading}
    <div class="cmp-state" role="status" aria-busy="true" data-testid="cmp-loading"><span class="cmp-spin" aria-hidden="true"></span><span>Inspecting release packages…</span></div>
  {:else if error}
    <div class="cmp-state err" role="alert" data-testid="cmp-error">
      <p>The comparison could not be loaded. {error}</p>
      <Button variant="primary" size="sm" on:click={() => load(true)}>Try again</Button>
    </div>
  {:else if data}
    {#if summaryError}<p class="err cmp-note" role="alert">{summaryError}</p>{/if}
    {#if summary}
      <section class="cmp-bit" aria-label="Summary from Bit" data-testid="cmp-summary">
        <div class="cmp-bit-head">
          <strong><Icon name="sparkle" size={14} /> Bit's takeaways</strong>
          <span class="cmp-bit-meta"><Badge size="sm">{provider(summary.provider)}</Badge>{#if summary.cached}<Badge size="sm">Saved from earlier</Badge>{/if}</span>
        </div>
        <ul>{#each bullets as b}<li>{b}</li>{/each}</ul>
        <p class="cmp-small">Written from the facts below. Check the quoted README lines if a detail matters to you.</p>
      </section>
    {/if}

    <div class="cmp-bar">
      {#if !showAll && same.length}
        <p class="cmp-same" data-testid="cmp-same"><span class="cmp-same-label">Same in all:</span> {same.map((r) => r.label).join(', ')}</p>
      {:else}<span></span>{/if}
      <Button variant="ghost" size="sm" ariaPressed={showAll} on:click={() => (showAll = !showAll)}>{showAll ? 'Differences only' : 'Show all rows'}</Button>
    </div>

    <div class="cmp-scroll">
      <table class="cmp-table" data-testid="cmp-table">
        <caption class="sr">Facts for the selected cores. {showAll ? 'All rows are shown.' : 'Only the rows that differ are shown.'}</caption>
        <thead>
          <tr>
            <th scope="col" class="cmp-corner"><span class="sr">Fact</span></th>
            {#each data.cores as c (c.core_id)}
              <th scope="col" class="cmp-col" data-testid={`cmp-col-${c.core_id}`}>
                <strong class="cmp-name">{c.display_name}</strong>
                <span class="cmp-author">{c.author}</span>
                <span class="cmp-badges">
                  {#if c.version}<Badge size="sm">{c.version}</Badge>{/if}
                  <Badge size="sm" tone={c.extracted_from_zip ? 'info' : 'neutral'} title={c.extracted_from_zip ? 'Facts were read from the files inside the release zip' : 'No release package was inspected for this core'}>{provenance(c)}</Badge>
                </span>
                {#if isInstalled(c.core_id)}
                  <Button variant="secondary" size="sm" disabled ariaLabel={`${c.display_name} is installed`}><Icon name="check" size={14} /> Installed</Button>
                {:else}
                  <Button variant="primary" size="sm" disabled={!c.download_url} title={c.download_url ? '' : 'The author has not published a download yet'} ariaLabel={`Install ${c.display_name}`} on:click={() => onInstall(c.core_id)}>Install</Button>
                {/if}
              </th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each visibleRows as r (r.id)}
            <tr class:differs={r.differs} data-testid={`cmp-row-${r.id}`}>
              <th scope="row" class="cmp-label">{r.label}</th>
              {#each r.values as v}
                <td title={sourceTitle(v)}>
                  {#if !(INFO_ROWS.has(r.id) && v.state === 'yes' && v.detail)}<Badge size="sm" tone={stateTone(v.state)}><Icon name={stateIcon(v.state)} size={12} /> {STATE_LABEL[v.state]}</Badge>{/if}
                  {#if v.detail}<span class="cmp-detail" class:first={INFO_ROWS.has(r.id) && v.state === 'yes'}>{v.detail}</span>{/if}
                  {#if v.source}<small class="cmp-src">{v.source}</small>{/if}
                </td>
              {/each}
            </tr>
          {:else}
            <tr><td colspan={data.cores.length + 1} class="cmp-empty">These cores match on every inspected fact. Choose Show all rows to see them.</td></tr>
          {/each}
        </tbody>
      </table>
    </div>

    <details class="cmp-quotes" open data-testid="cmp-quotes">
      <summary>Release Notes &amp; README Quotes</summary>
      <p class="cmp-small">Quoted as written by each author. These lines are not checked; the table above only holds facts read from the package.</p>
      {#each withQuotes as c (c.core_id)}
        <div class="cmp-quote-group">
          <h3>{c.display_name}</h3>
          {#each c.readme_quotes as q}
            <figure>
              <blockquote><span class="cmp-topic">{q.topic}</span> “{q.text}”</blockquote>
              <figcaption>{q.source}</figcaption>
            </figure>
          {/each}
        </div>
      {:else}
        <p class="cmp-small">None of these cores has README excerpts on record.</p>
      {/each}
    </details>
  {/if}
</Modal>

<style>
  :global(.cmp-modal){gap:10px}
  .cmp-head{display:flex;justify-content:space-between;align-items:flex-start;gap:12px;flex:none}
  .cmp-titles{min-width:0;flex:1 1 auto}.cmp-titles h2{margin:0}
  .cmp-sub{margin:3px 0 0;font-size:12px;color:var(--text-muted)}
  .cmp-actions{display:flex;align-items:center;gap:6px;flex-wrap:wrap;justify-content:flex-end}
  .sr{position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0 0 0 0);white-space:nowrap}
  .cmp-state{display:flex;flex-direction:column;align-items:center;justify-content:center;gap:10px;padding:48px 16px;font-size:13px;color:var(--text-muted);flex-direction:row}
  .cmp-state.err{flex-direction:column;color:var(--danger-text)}.cmp-state.err p{margin:0}
  .cmp-spin{width:14px;height:14px;border-radius:50%;border:2px solid var(--border-strong);border-top-color:var(--accent);animation:cmp-rot .8s linear infinite}
  @keyframes cmp-rot{to{transform:rotate(360deg)}}
  @media (prefers-reduced-motion:reduce){.cmp-spin{animation:none}}
  .err{color:var(--danger-text)}.cmp-note{margin:0;font-size:12px}
  .cmp-bit{border:1px solid var(--border-strong);background:var(--info-bg);border-radius:10px;padding:12px 14px}
  .cmp-bit-head{display:flex;justify-content:space-between;align-items:center;gap:8px;margin-bottom:6px}
  .cmp-bit strong{display:inline-flex;align-items:center;gap:6px;font-size:13px}
  .cmp-bit-meta{display:inline-flex;gap:6px}
  .cmp-bit ul{margin:0;padding-left:18px;font-size:13px;line-height:1.55;color:var(--text)}
  .cmp-small{margin:6px 0 0;font-size:11.5px;color:var(--text-muted)}
  .cmp-bar{display:flex;justify-content:space-between;align-items:center;gap:12px}
  .cmp-same{margin:0;font-size:12px;color:var(--text-muted);background:var(--bg-subtle);border:1px solid var(--border);border-radius:999px;padding:5px 12px;min-width:0}
  .cmp-same-label{font-weight:600;color:var(--text-secondary)}
  .cmp-scroll{overflow-x:auto;border:1px solid var(--border);border-radius:10px;background:var(--bg-surface)}
  .cmp-table{width:100%;border-collapse:collapse;table-layout:fixed;font-size:12.5px}
  .cmp-table th,.cmp-table td{text-align:left;vertical-align:top;padding:10px 12px;border-bottom:1px solid var(--border)}
  .cmp-table tbody tr:last-child>*{border-bottom:0}
  .cmp-corner,.cmp-label{width:140px}
  .cmp-label{font-weight:600;color:var(--text-secondary)}
  .cmp-col{display:table-cell;background:var(--bg-subtle)}
  .cmp-col>*{display:flex;margin-top:6px}.cmp-col>.cmp-name{display:block;margin-top:0}
  .cmp-name{font-size:14px;color:var(--text)}
  .cmp-author{color:var(--text-muted);font-weight:400;font-size:12px}
  .cmp-badges{flex-wrap:wrap;gap:6px}
  .cmp-table td{display:table-cell}
  .cmp-table td :global(.ui-badge){margin-right:6px}
  .cmp-detail.first{margin-top:0}
  .cmp-detail{display:block;margin-top:5px;line-height:1.4;color:var(--text)}
  .cmp-src{display:block;margin-top:2px;font-size:10.5px;color:var(--text-muted);font-family:var(--font-mono,ui-monospace,monospace)}
  .cmp-empty{text-align:center!important;color:var(--text-muted);padding:22px 12px!important}
  .cmp-quotes{border:1px solid var(--border);border-radius:10px;padding:10px 14px;background:var(--bg-surface)}
  .cmp-quotes>summary{cursor:pointer;font-weight:600;font-size:13px}
  .cmp-quote-group h3{margin:12px 0 4px;font-size:12.5px}
  .cmp-quote-group figure{margin:6px 0;padding-left:10px;border-left:2px solid var(--border-strong)}
  .cmp-quote-group blockquote{margin:0;font-size:12.5px;line-height:1.5;color:var(--text-secondary)}
  .cmp-topic{font-size:10.5px;text-transform:uppercase;letter-spacing:.04em;color:var(--text-muted);margin-right:6px}
  .cmp-quote-group figcaption{font-size:11px;color:var(--text-muted);margin-top:2px;font-family:var(--font-mono,ui-monospace,monospace)}
</style>
