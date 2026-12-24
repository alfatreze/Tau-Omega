<script lang="ts">
  /** Imports made earlier, each of which can still be undone (D-042). */
  import { Badge, Button, Modal } from '@ui';
  import { errorMessage } from './backend';
  import { day, plural } from './coresFormat';
  import { importPast, importUndo, type PastImport, type UndoReport } from './tau-api';
  import type { VaultItemRecord } from './generated';

  /** Read again whenever the library's files change. */
  export let items: VaultItemRecord[] = [];
  export let onChanged: () => Promise<void> | void = async () => {};

  let past: PastImport[] = [];
  let open = false;
  let busy = false;
  let failure = '';
  let asking = '';
  let undone: Record<string, UndoReport> = {};

  async function load() {
    past = await importPast().catch(() => []);
  }
  $: items, void load();

  const what = (p: PastImport) =>
    [
      p.copied ? `${plural(p.copied, 'file')} copied` : '',
      p.moved ? `${plural(p.moved, 'file')} moved` : '',
      p.linked ? `${plural(p.linked, 'file')} left in place` : '',
    ].filter(Boolean).join(', ');

  async function undo(p: PastImport) {
    busy = true;
    failure = '';
    try {
      undone = { ...undone, [p.job]: await importUndo(p.job) };
      asking = '';
      await onChanged();
      await load();
    } catch (err) {
      failure = errorMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

{#if past.length}
  <p class="lpi" data-testid="past-imports-count">
    <span>{plural(past.length, 'past import')}.</span>
    <Button variant="ghost" size="xs" on:click={() => (open = true)}>Show or undo</Button>
  </p>
{/if}

{#if open}
  <Modal title="Past imports" size="lg" {busy} onClose={() => (open = false)}>
    <div class="lpi-body" data-testid="past-imports">
      <p>Undoing an import takes its files out of your library again. A file you changed since, or the only copy of a game, stays where it is.</p>
      {#if failure}<p role="alert">{failure}</p>{/if}
      <ul>
        {#each past as p (p.job)}
          <li>
            <div class="lpi-row">
              <span><strong>{day(p.created_at)}</strong> <small>{what(p)}{p.libraries.length ? ` · ${p.libraries.join(', ')}` : ''}</small></span>
              {#if p.remaining === 0}
                <Badge tone="neutral" size="sm">Undone</Badge>
              {:else if asking !== p.job}
                <Button variant="secondary" size="xs" disabled={busy} ariaLabel={`Undo the import of ${day(p.created_at)}, ${what(p)}`} on:click={() => (asking = p.job)}>Undo…</Button>
              {/if}
            </div>
            {#if asking === p.job}
              <div class="lpi-ask" role="group" aria-label="Undo this import?">
                <span>
                  {[p.copied ? 'Copies are deleted from the library.' : '', p.moved ? 'Moved files go back to where they were.' : '', p.linked ? 'Files left in place stay there and are only taken off the list.' : ''].filter(Boolean).join(' ')}
                </span>
                <Button variant="danger" size="xs" disabled={busy} on:click={() => undo(p)}>Undo this import</Button>
                <Button variant="ghost" size="xs" disabled={busy} on:click={() => (asking = '')}>Keep it</Button>
              </div>
            {/if}
            {#if undone[p.job]}
              {@const r = undone[p.job]}
              <p role="status">{[r.removed ? `${plural(r.removed, 'file')} removed` : '', r.restored ? `${plural(r.restored, 'file')} moved back` : '', r.unlinked ? `${plural(r.unlinked, 'file')} taken off the list` : ''].filter(Boolean).join(', ') || 'Nothing was taken back'}.</p>
              {#if r.left.length}<ul class="lpi-left" aria-label="Left as they are">{#each r.left as line}<li>{line}</li>{/each}</ul>{/if}
            {/if}
          </li>
        {/each}
      </ul>
    </div>
    <svelte:fragment slot="footer">
      <Button variant="primary" size="sm" disabled={busy} on:click={() => (open = false)}>Done</Button>
    </svelte:fragment>
  </Modal>
{/if}

<style>
  .lpi { display: flex; gap: 8px; align-items: center; margin: 0; font-size: 12px; color: var(--text-muted); }
  .lpi-body { display: grid; gap: 12px; }
  .lpi-body p { margin: 0; font-size: 13px; color: var(--text-secondary); line-height: 1.5; }
  .lpi-body ul { list-style: none; margin: 0; padding: 0; }
  .lpi-body > ul > li { display: grid; gap: 8px; padding: 10px 0; border-top: 1px solid var(--border); }
  .lpi-row, .lpi-ask { display: flex; gap: 8px; align-items: center; justify-content: space-between; flex-wrap: wrap; font-size: 13px; }
  .lpi-row small { color: var(--text-muted); font-size: 12px; margin-left: 4px; }
  .lpi-ask { justify-content: flex-start; padding: 8px 12px; border-radius: 9px; background: var(--bg-subtle); }
  .lpi-ask span { flex: 1 1 260px; }
  .lpi-left { display: grid; gap: 4px; font-size: 12.5px; color: var(--warn-text); overflow-wrap: anywhere; }
</style>
