<script lang="ts">
  // After a scan: files that were moved or renamed outside Omega and were recognised.
  import { Button, Modal } from '@ui';
  import { plural } from './format';
  import { movedFiles } from './vaultScanStore';

  let open = false;
  $: folders = Object.entries($movedFiles);
  $: count = folders.reduce((n, [, f]) => n + f.moves.length, 0);

  function dismiss() {
    open = false;
    movedFiles.set({});
  }
</script>

{#if count}
  <p class="lmf" role="status" data-testid="library-moved">
    <span>{plural(count, 'moved file')} recognised. What you added to {count === 1 ? 'it' : 'them'} is kept.</span>
    <Button variant="ghost" size="xs" on:click={() => (open = true)}>Show the list</Button>
    <Button variant="ghost" size="xs" ariaLabel="Dismiss the moved files message" on:click={dismiss}>Dismiss</Button>
  </p>
{/if}

{#if open}
  <Modal title="Moved files" size="lg" onClose={() => (open = false)}>
    <div class="lmf-body">
      <p>These files have a new place or name in your library folder. Mods, patches and the systems you chose went along with them.</p>
      {#each folders as [id, folder] (id)}
        {#if folders.length > 1}<h3>{folder.name}</h3>{/if}
        <ul aria-label={`Moved files in ${folder.name}`}>
          {#each folder.moves as move (move.to)}
            <li><span>{move.to}</span> <small>was {move.from}</small></li>
          {/each}
        </ul>
      {/each}
    </div>
    <svelte:fragment slot="footer">
      <Button variant="primary" size="sm" on:click={dismiss}>Done</Button>
    </svelte:fragment>
  </Modal>
{/if}

<style>
  .lmf { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; margin: 0; font-size: 13px; color: var(--text-secondary); }
  .lmf-body { display: grid; gap: 12px; }
  .lmf-body p { margin: 0; font-size: 13px; color: var(--text-secondary); line-height: 1.5; }
  .lmf-body h3 { margin: 0; font-size: 13px; }
  .lmf-body ul { list-style: none; margin: 0; padding: 0; max-height: 50vh; overflow: auto; }
  .lmf-body li { display: grid; gap: 2px; padding: 8px 0; border-top: 1px solid var(--border); font-size: 13px; overflow-wrap: anywhere; }
  .lmf-body small { color: var(--text-muted); font-size: 12px; }
</style>
