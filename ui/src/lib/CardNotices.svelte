<script lang="ts">
  // What the user should know after a card was written, whichever screen did it: favorites and play counts that could not follow the
  // new library, and why. Nothing is shown when all went well.
  import { onDestroy, onMount } from 'svelte';
  import { Button } from '@ui';
  import { onCardNotices } from './backend';

  let notices: string[] = [];
  let stop: (() => void) | null = null;
  let gone = false;
  onMount(async () => {
    try {
      const off = await onCardNotices((list) => { notices = [...notices, ...list.filter((n) => !notices.includes(n))]; });
      if (gone) off(); else stop = off;
    } catch { /* no app behind the page */ }
  });
  onDestroy(() => { gone = true; stop?.(); });
</script>

{#if notices.length}
  <div class="cn-bar" role="alert">
    <div>{#each notices as notice}<p>{notice}</p>{/each}</div>
    <Button variant="ghost" size="sm" on:click={() => (notices = [])}>Dismiss</Button>
  </div>
{/if}

<style>
  .cn-bar { display: flex; gap: 10px 16px; align-items: center; justify-content: space-between; margin: 12px 16px 14px; padding: 12px 56px 12px 16px; border: 1px solid var(--border-strong); border-radius: 10px; background: var(--info-bg); color: var(--text); font-size: 13px; line-height: 1.5; }
  .cn-bar p { margin: 0; } .cn-bar p + p { margin-top: 6px; }
</style>
