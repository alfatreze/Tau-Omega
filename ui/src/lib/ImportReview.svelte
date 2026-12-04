<script lang="ts">
  /** Taking in files (D-042): choose, review by how sure Omega is, say what happens to the originals, confirm, undo. */
  import { onDestroy, onMount } from 'svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import { Badge, Button, Icon, Modal, Select } from '@ui';
  import { errorMessage } from './backend';
  import { ALL_CATALOG_PLATFORMS, resolvePlatformMeta } from './platformCatalog';
  import { importCancel, importDatabaseCheck, importDatabasePlan, importExecute, importPlan, importScan, importUndo, librarySourcesList, type ImportReport, type UndoReport } from './tau-api';
  import LibraryDatabaseCheck from './LibraryDatabaseCheck.svelte';
  import { readImportDefaults, saveImportDefaults } from './importDefaults';
  import { GROUPS, baseName, clusters, reason, type Cluster } from './importReview';
  import type { Decision, Destination, Found, Group, Handling, ImportPlan, LibrarySourceConfig } from './generated';

  /** Files already dropped or picked; without them the first step asks. */
  export let paths: string[] = [];
  /** A system the user had picked before opening the import, for the files that need one. */
  export let preferSystem = '';
  /** Opens with a new library folder as the destination. */
  export let startNewLibrary = false;
  export let onClose: () => void;
  export let onChanged: () => Promise<void> | void = async () => {};
  /** The library folders that received files, for whatever follows an import. */
  export let onImported: (sourceIds: string[]) => void = () => {};

  type Step = 'choose' | 'looking' | 'review' | 'how' | 'plan' | 'done';
  const SHOWN = 100;

  let step: Step = 'choose';
  let busy = false;
  let failure = '';
  let session = '';
  let found: Found[] = [];
  let ticked = new Set<number>();
  let systems: Record<number, string> = {};
  let openGroups = new Set<Group>(['needs_you']);
  let openClusters = new Set<string>();
  let libraries: LibrarySourceConfig[] = [];
  let destination = '';
  let newFolder = '';
  let handling: Handling | '' = '';
  let perGroup: Partial<Record<Group, Handling>> = {};
  let remember = false;
  let plan: ImportPlan | null = null;
  let report: ImportReport | null = null;
  let undone: UndoReport | null = null;
  let progress = { done: 0, total: 0 };
  let checking = false;
  let unlisten: (() => void) | undefined;

  const files = (n: number) => `${n.toLocaleString()} ${n === 1 ? 'file' : 'files'}`;
  const size = (bytes: number) =>
    bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : bytes >= 1e6 ? `${(bytes / 1e6).toFixed(1)} MB` : `${Math.ceil(bytes / 1024)} KB`;
  const systemName = (id: string) => resolvePlatformMeta(id).name;
  const systemOf = (f: Found) => systems[f.id] ?? f.system ?? '';

  const outcome = (r: ImportReport) =>
    [r.copied && `${files(r.copied)} copied`, r.moved && `${files(r.moved)} moved`, r.linked && `${files(r.linked)} listed where they are`, r.already && `${files(r.already)} already there`]
      .filter(Boolean)
      .join(', ') + (r.copied || r.moved || r.linked || r.already ? '.' : 'Nothing was imported.');

  $: byId = new Map(found.map((f) => [f.id, f]));
  $: sections = GROUPS.map((g) => ({ ...g, clusters: clusters(found, g.id), count: found.filter((f) => f.group === g.id).length })).filter((s) => s.count);
  $: chosen = found.filter((f) => ticked.has(f.id));
  $: canLink = chosen.some((f) => f.root);
  // Disc sets are only linked, and a follower goes where its game goes: neither needs its own system.
  $: unplaced = chosen.filter((f) => f.group !== 'system_file' && f.group !== 'disc' && !(f.why === 'companion' && f.with !== null) && !systemOf(f));
  $: handlingFor = (f: Found): Handling | '' => (f.group === 'disc' ? 'link' : (perGroup[f.group] ?? handling));
  $: writes = chosen.some((f) => handlingFor(f) === 'copy' || handlingFor(f) === 'move');
  $: undecided = chosen.some((f) => !handlingFor(f));
  $: needsDestination = writes && (destination === '' || (destination === 'new' && !newFolder));
  $: chosenGroups = GROUPS.filter((g) => g.id !== 'disc' && chosen.some((f) => f.group === g.id));

  const selectable = (f: Found) => f.group !== 'already_have';

  /** A file with what stays with it: a disc set as one, a game with its saves and pictures. */
  function family(f: Found): Found[] {
    const head = f.why === 'disc_set' && f.with !== null ? (byId.get(f.with) ?? f) : f;
    return [head, ...found.filter((x) => x.with === head.id)];
  }

  function setTicked(list: Found[], on: boolean) {
    for (const f of list.flatMap(family).filter(selectable)) {
      if (on) ticked.add(f.id);
      else ticked.delete(f.id);
    }
    ticked = ticked;
  }

  function setSystem(cluster: Cluster, system: string) {
    for (const f of cluster.files) {
      if (system) systems[f.id] = system;
      else delete systems[f.id];
    }
    systems = systems;
    // Answering for a group is asking for it.
    if (system) setTicked(cluster.files, true);
  }

  function flip<T>(set: Set<T>, value: T): Set<T> {
    if (set.has(value)) set.delete(value);
    else set.add(value);
    return set;
  }

  async function pick(directory: boolean) {
    const picked = await open({ directory, multiple: !directory, title: directory ? 'Choose a folder to look through' : 'Choose files to import' });
    if (!picked) return;
    paths = Array.isArray(picked) ? picked : [picked];
    await look();
  }

  async function look() {
    step = 'looking';
    failure = '';
    session = `import-${Date.now().toString(36)}`;
    progress = { done: 0, total: 0 };
    try {
      const scan = await importScan(session, paths);
      found = scan.found;
      systems = {};
      // A system picked beforehand answers for the files with none of their own; what the evidence says stands.
      if (preferSystem) for (const f of found) if (f.group === 'needs_you') systems[f.id] = preferSystem;
      ticked = new Set(found.filter((f) => f.group === 'certain' || f.group === 'likely' || (preferSystem && f.group === 'needs_you')).map((f) => f.id));
      openGroups = new Set<Group>(['needs_you']);
      openClusters = new Set();
      step = 'review';
    } catch (err) {
      failure = errorMessage(err);
      step = 'choose';
    }
  }

  /** Matched files move to Certain and are ticked; what the user ticked or chose stays. */
  async function checkDatabases(refresh: boolean) {
    const result = await importDatabaseCheck(session, refresh);
    const matched = result.found.filter((f) => f.why === 'database' && byId.get(f.id)?.why !== 'database');
    found = result.found;
    for (const f of matched) {
      delete systems[f.id];
      ticked.add(f.id);
      for (const x of found) if (x.with === f.id) ticked.add(x.id);
    }
    systems = systems;
    ticked = ticked;
    return result.report;
  }

  async function chooseNewFolder() {
    const picked = await open({ directory: true, multiple: false, title: 'Choose an empty folder for the new library' });
    if (typeof picked === 'string') newFolder = picked;
  }

  const wantedDestination = (): Destination | null =>
    !writes ? null : destination === 'new' ? { kind: 'new_folder', value: newFolder } : { kind: 'library', value: destination };

  const decisions = (): Decision[] =>
    chosen
      .filter((f) => !(f.why === 'companion' && f.with !== null && ticked.has(f.with)))
      .map((f) => ({ id: f.id, handling: handlingFor(f) as Handling, system: systems[f.id] ?? null }));

  async function work(action: () => Promise<void>) {
    busy = true;
    failure = '';
    try {
      await action();
    } catch (err) {
      failure = errorMessage(err);
    } finally {
      busy = false;
    }
  }

  const review = () =>
    work(async () => {
      plan = await importPlan(session, decisions(), wantedDestination());
      step = 'plan';
    });

  const carryOut = () =>
    work(async () => {
      if (!plan) return;
      report = await importExecute(session, decisions(), wantedDestination(), plan.token);
      if (remember && handling) {
        const sources = await librarySourcesList();
        const library = !writes ? '' : destination === 'new' ? (sources.find((s) => s.location === newFolder)?.id ?? '') : destination;
        await saveImportDefaults({ handling, library });
      }
      step = 'done';
      await onChanged();
      onImported(report.sources);
    });

  const undo = () =>
    work(async () => {
      if (!report) return;
      undone = await importUndo(report.job);
      await onChanged();
    });

  function close() {
    if (step === 'looking') void importCancel(session);
    onClose();
  }

  onMount(async () => {
    const [sources, defaults] = await Promise.all([librarySourcesList().catch(() => []), readImportDefaults()]);
    libraries = sources.filter((s) => s.kind === 'local_vault');
    destination = startNewLibrary || !libraries.length ? 'new' : (libraries.find((l) => l.id === defaults.library) ?? libraries[0]).id;
    handling = defaults.handling === 'ask' ? '' : defaults.handling;
    if (window.__TAURI_INTERNALS__ && !window.__TAU_MOCK__) {
      const { listen } = await import('@tauri-apps/api/event');
      unlisten = await listen<{ session: string; done: number; total: number }>('tau://import-progress', (e) => {
        if (e.payload.session === session) progress = e.payload;
      });
    }
    if (paths.length) await look();
  });
  onDestroy(() => unlisten?.());

  $: planned = (h: Handling) => plan?.steps.filter((s) => s.handling === h && !s.already).length ?? 0;
  $: toImport = plan?.steps.length ?? 0;
</script>

<Modal eyebrow="IMPORT" title={step === 'done' ? 'Imported' : 'Import games'} size="xl" {busy} onClose={close}>
  <div class="imp" data-testid="import-review">
    {#if failure}<p class="imp-warn" role="alert">{failure}</p>{/if}

    {#if step === 'choose'}
      <p>Choose a folder or files. Looking changes nothing: you see what was found and decide.</p>
      <div class="imp-actions">
        <Button variant="primary" size="md" on:click={() => pick(true)}><Icon name="folder" size={14} />Choose a folder…</Button>
        <Button variant="secondary" size="md" on:click={() => pick(false)}>Choose files…</Button>
      </div>
    {:else if step === 'looking'}
      <p role="status">Looking through the files… {progress.total ? `${progress.done} of ${progress.total}` : ''}</p>
    {:else if step === 'review'}
      <p class="imp-sum" role="status" data-testid="imp-summary">
        {files(found.length)} looked at. {sections.map((s) => `${s.title}: ${s.count}`).join(' · ') || 'Nothing found'}
      </p>
      {#each sections as section (section.id)}
        <div class="imp-group" role="group" aria-label={section.title} data-testid={`imp-group-${section.id}`}>
          <div class="imp-head">
            {#if section.id !== 'already_have'}
              <input
                type="checkbox"
                aria-label={`Take everything in ${section.title}`}
                checked={section.clusters.every((c) => c.files.every((f) => ticked.has(f.id)))}
                on:change={(e) => setTicked(found.filter((f) => f.group === section.id), e.currentTarget.checked)}
              />
            {/if}
            <button type="button" class="imp-toggle" aria-expanded={openGroups.has(section.id)} on:click={() => (openGroups = flip(openGroups, section.id))}>
              <Icon name={openGroups.has(section.id) ? 'caret-down' : 'caret-right'} size={12} />
              <strong>{section.title}</strong>
              <Badge tone="neutral" size="sm">{section.count}</Badge>
              <small>{section.note}</small>
            </button>
          </div>
          {#if openGroups.has(section.id)}
            <ul>
              {#each section.clusters as c (c.key)}
                <li class="imp-cluster" data-testid="imp-cluster">
                  <div class="imp-line">
                    {#if section.id !== 'already_have'}
                      <input type="checkbox" aria-label={`Take ${c.type} in ${c.folder}`} checked={c.files.every((f) => ticked.has(f.id))} on:change={(e) => setTicked(c.files, e.currentTarget.checked)} />
                    {/if}
                    <button type="button" class="imp-toggle" aria-expanded={openClusters.has(c.key)} on:click={() => (openClusters = flip(openClusters, c.key))}>
                      <Icon name={openClusters.has(c.key) ? 'caret-down' : 'caret-right'} size={12} />
                      <span class="mono">{c.folder || '/'}</span>
                      <span>{c.files.length} × {c.type}</span>
                      <small>{reason(c.why)}</small>
                    </button>
                    {#if section.id !== 'already_have'}
                      <Select ariaLabel={`System for ${c.type} in ${c.folder}`} value={systemOf(c.files[0])} on:change={(e) => setSystem(c, e.currentTarget.value)}>
                        <option value="">Choose system…</option>
                        {#each ALL_CATALOG_PLATFORMS as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
                      </Select>
                    {/if}
                  </div>
                  {#if openClusters.has(c.key)}
                    <ul class="imp-files">
                      {#each c.files.slice(0, SHOWN) as f (f.id)}
                        <li>
                          <label>
                            {#if selectable(f)}<input type="checkbox" checked={ticked.has(f.id)} on:change={(e) => setTicked([f], e.currentTarget.checked)} />{/if}
                            <span>{baseName(f.rel)}</span>
                          </label>
                          <small>
                            {size(f.bytes)}{systemOf(f) ? ` · ${systemName(systemOf(f))}` : ''}
                            {#if f.why === 'database' && f.detail} · {f.detail}{/if}
                            {#if f.why === 'disagrees' && f.detail} · contents say {systemName(f.detail)}{/if}
                            {#if f.why === 'duplicate' && f.detail} · {f.detail}{/if}
                            {#each found.filter((x) => x.why === 'companion' && x.with === f.id) as x (x.id)} · with {baseName(x.rel)}{/each}
                          </small>
                        </li>
                      {/each}
                      {#if c.files.length > SHOWN}<li><small>and {c.files.length - SHOWN} more, taken or left together.</small></li>{/if}
                    </ul>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        </div>
      {/each}
      <div class="imp-actions">
        <Button variant="secondary" size="sm" on:click={() => (checking = true)}><Icon name="check" size={13} />Check databases…</Button>
      </div>
      {#if unplaced.length}<p class="imp-warn" role="note">{files(unplaced.length)} ticked without a system. Choose one, or untick.</p>{/if}
    {:else if step === 'how'}
      <fieldset>
        <legend>What happens to the originals?</legend>
        <label><input type="radio" bind:group={handling} value="copy" /> <span><strong>Copy into the library</strong><small>Originals are not touched. Uses extra space.</small></span></label>
        <label><input type="radio" bind:group={handling} value="move" /> <span><strong>Move into the library</strong><small>Each original is removed only after its library copy is checked.</small></span></label>
        <label><input type="radio" bind:group={handling} value="link" disabled={!canLink} /> <span><strong>Leave them in place</strong><small>{canLink ? 'The chosen folder becomes a library folder. Files you did not tick stay out of its list.' : 'Only for a chosen folder, not single files.'}</small></span></label>
      </fieldset>
      {#if chosenGroups.length > 1}
        <details>
          <summary>Choose differently for each group</summary>
          {#each chosenGroups as g (g.id)}
            <div class="imp-line">
              <span>{g.title}</span>
              <Select ariaLabel={`Originals of ${g.title}`} value={perGroup[g.id] ?? ''} on:change={(e) => { perGroup = { ...perGroup, [g.id]: (e.currentTarget.value || undefined) as Handling | undefined }; }}>
                <option value="">Same as above</option>
                <option value="copy">Copy</option>
                <option value="move">Move</option>
                {#if canLink}<option value="link">Leave in place</option>{/if}
              </Select>
            </div>
          {/each}
        </details>
      {/if}
      {#if writes}
        <div class="imp-line">
          <span>Library folder</span>
          <Select ariaLabel="Library folder" bind:value={destination}>
            {#each libraries as l (l.id)}<option value={l.id}>{l.name}</option>{/each}
            <option value="new">New library folder…</option>
          </Select>
          {#if destination === 'new'}
            <Button variant="secondary" size="sm" on:click={chooseNewFolder}>Choose an empty folder…</Button>
            {#if newFolder}<code>{newFolder}</code>{/if}
          {/if}
        </div>
      {/if}
      <label class="imp-remember"><input type="checkbox" bind:checked={remember} disabled={!handling} /> Remember this as my default</label>
    {:else if step === 'plan' && plan}
      <ul class="imp-plan" data-testid="imp-plan">
        {#if planned('copy')}<li>Copy {files(planned('copy'))}</li>{/if}
        {#if planned('move')}<li><strong>Move {files(planned('move'))}</strong>: the originals are removed once checked</li>{/if}
        {#if planned('link')}<li>Leave {files(planned('link'))} in place and list them</li>{/if}
        {#if plan.steps.some((s) => s.already)}<li>{files(plan.steps.filter((s) => s.already).length)} already there: nothing is written and the original stays</li>{/if}
        {#if plan.bytes_to_write}<li>{size(plan.bytes_to_write)} to write into <code>{plan.folder}</code></li>{/if}
        {#if plan.kept_out.length}<li>{files(plan.kept_out.length)} in the linked folder kept out of its list</li>{/if}
      </ul>
      {#if plan.steps.some((s) => s.renamed)}
        <p>Given a number, because a different file has the name:</p>
        <ul class="imp-files">{#each plan.steps.filter((s) => s.renamed).slice(0, SHOWN) as s (s.id)}<li><span class="mono">{s.to}</span></li>{/each}</ul>
      {/if}
      {#if plan.refused.length}
        <p class="imp-warn">Not imported:</p>
        <ul class="imp-files" data-testid="imp-refused">{#each plan.refused.slice(0, SHOWN) as r (r.id)}<li><span>{baseName(r.path)}</span> <small>{r.reason}</small></li>{/each}</ul>
      {/if}
      <details>
        <summary>Every file and where it goes</summary>
        <ul class="imp-files">
          {#each plan.steps.slice(0, SHOWN) as s (s.id)}<li><span>{baseName(byId.get(s.id)?.rel ?? s.from)}</span> <small class="mono">{s.handling === 'link' ? 'stays in place' : s.to}</small></li>{/each}
          {#if plan.steps.length > SHOWN}<li><small>and {plan.steps.length - SHOWN} more.</small></li>{/if}
        </ul>
      </details>
      <p><small>Nothing in your library is ever replaced. Nothing has changed yet.</small></p>
    {:else if step === 'done' && report}
      {#if undone}
        <p role="status">Undone: {files(undone.removed)} removed, {files(undone.restored)} moved back, {files(undone.unlinked)} unlinked.</p>
        {#if undone.left.length}<ul class="imp-warn">{#each undone.left as line}<li>{line}</li>{/each}</ul>{/if}
      {:else}
        <p role="status">{outcome(report)}</p>
        {#if report.failed.length}<ul class="imp-warn">{#each report.failed as line}<li>{line}</li>{/each}</ul>{/if}
      {/if}
    {/if}
  </div>
  <svelte:fragment slot="footer">
    {#if step === 'review'}
      <Button variant="ghost" size="md" on:click={() => { paths = []; step = 'choose'; }}>Start over</Button>
      <Button variant="primary" size="md" disabled={!chosen.length || !!unplaced.length} on:click={() => (step = 'how')}>Continue with {files(chosen.length)}</Button>
    {:else if step === 'how'}
      <Button variant="ghost" size="md" on:click={() => (step = 'review')}>Back</Button>
      <Button variant="primary" size="md" disabled={busy || undecided || needsDestination} on:click={review}>Show the plan</Button>
    {:else if step === 'plan'}
      <Button variant="ghost" size="md" disabled={busy} on:click={() => (step = 'how')}>Back</Button>
      <Button variant="primary" size="md" disabled={busy || !toImport} on:click={carryOut}>{busy ? 'Importing…' : `Import ${files(toImport)}`}</Button>
    {:else if step === 'done'}
      {#if !undone || undone.left.length}<Button variant="ghost" size="md" disabled={busy} on:click={undo}>Undo this import</Button>{/if}
      <Button variant="primary" size="md" disabled={busy} on:click={close}>Done</Button>
    {/if}
  </svelte:fragment>
</Modal>

{#if checking}
  <LibraryDatabaseCheck loadPlan={() => importDatabasePlan(session)} runCheck={checkDatabases} nothing="There is nothing here a database could add to." onClose={() => (checking = false)} />
{/if}

<style>
  .imp { display: grid; gap: 10px; align-content: start; }
  .imp p { margin: 0; }
  .imp ul { margin: 0; padding: 0; list-style: none; display: grid; gap: 4px; }
  .imp-actions, .imp-line { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .imp-group { border: 1px solid var(--border); border-radius: 8px; padding: 8px 10px; display: grid; gap: 6px; }
  .imp-head { display: flex; gap: 8px; align-items: center; }
  .imp-toggle { display: flex; gap: 8px; align-items: center; flex: 1 1 auto; min-width: 0; background: none; border: 0; padding: 2px 0; color: inherit; font: inherit; text-align: left; cursor: pointer; flex-wrap: wrap; }
  .imp small { color: var(--text-muted); }
  .imp-cluster { border-top: 1px solid var(--border); padding-top: 4px; }
  .imp-files { padding: 4px 0 4px 28px !important; }
  .imp-files li { display: flex; gap: 8px; align-items: baseline; flex-wrap: wrap; }
  .imp-files label { display: flex; gap: 6px; align-items: center; }
  .imp fieldset { border: 0; margin: 0; padding: 0; display: grid; gap: 8px; }
  .imp fieldset label { display: flex; gap: 8px; align-items: flex-start; }
  .imp fieldset small { display: block; }
  .imp-warn { color: var(--warn-text, var(--text)); }
  .imp-plan { padding-left: 18px !important; list-style: disc !important; }
  .imp-remember { display: flex; gap: 8px; align-items: center; }
</style>
