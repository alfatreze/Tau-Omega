<script lang="ts">
  /** Every BIOS or boot file the cores on this card read, and whether it is there. */
  import { onMount } from 'svelte';
  import { Badge, Button, Modal } from '@ui';
  import { errorMessage } from './backend';
  import { plural, size } from './coresFormat';
  import { coreNeededFiles } from './tau-api';
  import type { NeededFile } from './types';

  export let card: string;
  export let openCore: (id: string) => unknown;
  export let onClose: () => void;

  let files: NeededFile[] = [];
  let loading = true;
  let failure = '';

  onMount(async () => {
    try {
      files = await coreNeededFiles(card);
    } catch (err) {
      failure = errorMessage(err);
    } finally {
      loading = false;
    }
  });

  const STATE = { present: ['There', 'accent'], wrong_size: ['Wrong size', 'warn'], missing: ['Missing', 'warn'] } as const;
  const coreName = (id: string) => id.split('.').slice(1).join('.') || id;
  const coreBy = (id: string) => (id.includes('.') ? `${coreName(id)} by ${id.split('.')[0]}` : id);
  $: groups = [...new Set(files.map((f) => f.platform_name))].map((name) => ({ name, files: files.filter((f) => f.platform_name === name) }));
  $: todo = files.filter((f) => f.state !== 'present' && f.required).length;

  function add(f: NeededFile) {
    onClose();
    openCore(f.cores[0]);
  }
</script>

<Modal title="BIOS and system files" size="lg" {onClose}>
  <div class="nf" data-testid="needed-files">
    <p>Some cores read a file of a fixed name, such as a console's BIOS. Tau Omega cannot supply these: copy them from hardware you own.</p>
    {#if failure}<p role="alert">{failure}</p>
    {:else if loading}<p role="status">Looking at the card…</p>
    {:else if !files.length}<p role="status">No core on this card asks for one.</p>
    {:else}
      <p role="status"><strong>{todo ? `${plural(todo, 'file')} still to add.` : 'Every file the cores need is there.'}</strong></p>
      {#each groups as g (g.name)}
        <h3>{g.name}</h3>
        <ul>
          {#each g.files as f (`${f.folder_rel}/${f.filename}`)}
            <li>
              <span>
                <strong>{f.filename}</strong>
                <small>{f.slot}{f.size_exact ? `, exactly ${size(f.size_exact)}` : ''}{f.required ? '' : ' · the core also starts without it'}</small>
                <small>For {f.cores.map(coreBy).join(', ')} · goes in <code>{f.folder_rel}</code></small>
              </span>
              <Badge tone={f.state === 'missing' && !f.required ? 'neutral' : STATE[f.state][1]} size="sm">{STATE[f.state][0]}</Badge>
              {#if f.state !== 'present'}
                <Button variant="secondary" size="xs" ariaLabel={`Add ${f.filename}: open ${coreName(f.cores[0])}`} on:click={() => add(f)}>Add it in {coreName(f.cores[0])}</Button>
              {/if}
            </li>
          {/each}
        </ul>
      {/each}
    {/if}
  </div>
  <svelte:fragment slot="footer"><Button variant="primary" size="sm" on:click={onClose}>Done</Button></svelte:fragment>
</Modal>

<style>
  .nf { display: grid; gap: 10px; }
  .nf p, .nf h3 { margin: 0; }
  .nf p { font-size: 13px; line-height: 1.5; color: var(--text-secondary); }
  .nf h3 { font-size: 13px; }
  .nf ul { list-style: none; margin: 0; padding: 0; }
  .nf li { display: flex; gap: 10px; align-items: center; padding: 8px 0; border-top: 1px solid var(--border); font-size: 13px; }
  .nf li > span { flex: 1; min-width: 0; display: grid; gap: 2px; overflow-wrap: anywhere; }
  .nf small { color: var(--text-muted); font-size: 12px; }
</style>
