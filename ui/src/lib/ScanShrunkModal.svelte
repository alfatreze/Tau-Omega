<script lang="ts">
  // Asked when a library folder suddenly shows far fewer games: an unplugged drive can leave an empty folder behind.
  import { Button, Modal } from '@ui';
  import { plural } from './format';
  import { showToast } from './toastStore';
  import { shrunkScan } from './vaultScanStore';

  async function accept() {
    const ask = $shrunkScan;
    shrunkScan.set(null);
    const items = await ask?.accept();
    if (items) showToast(`Library updated: ${plural(items.length, 'file')} listed.`);
  }
</script>

{#if $shrunkScan}
  <Modal
    title="Many games are missing"
    role="alertdialog"
    size="sm"
    closeLabel="Keep my list"
    on:close={() => shrunkScan.set(null)}
  >
    <p>{$shrunkScan.message}</p>
    <p class="where">{$shrunkScan.source.location}</p>
    <svelte:fragment slot="footer">
      <Button variant="secondary" on:click={accept}>Use the shorter list</Button>
    </svelte:fragment>
  </Modal>
{/if}

<style>
  .where { overflow-wrap: anywhere; color: var(--text-secondary); font-size: 13px; }
</style>
