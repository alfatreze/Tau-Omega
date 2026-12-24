<script lang="ts">
  // The first three things to do, on the Card page. It goes away for good once they are done or when the user hides it.
  import { onMount } from 'svelte';
  import { Badge, Button, Icon } from '@ui';
  import { librarySourcesList } from './tau-api';

  /** A card is open and readable. */
  export let cardOpen = false;
  /** False for cards that take no cores (flashcarts). */
  export let takesCores = true;
  export let coreCount = 0;
  export let tracks = 0;
  /** The card has a core that plays music. */
  export let playsMusic = false;
  /** Cards used before are known but none is open: this is not a first run. */
  export let returning = false;
  export let openCard: () => unknown;
  export let openMarketplace: () => unknown;
  export let openLibrary: () => unknown;
  export let openMusic: () => unknown;

  const KEY = 'tau.startGuide';
  const saved = () => { try { return localStorage.getItem(KEY) !== null; } catch { return false; } };
  let finished = saved();
  let hasGames: boolean | null = null;

  onMount(async () => {
    if (finished) return;
    try { hasGames = (await librarySourcesList()).length > 0; } catch { hasGames = false; }
  });

  function finish() {
    finished = true;
    try { localStorage.setItem(KEY, '"done"'); } catch { /* it shows again next time */ }
  }

  $: coreDone = cardOpen && (!takesCores || coreCount > 0);
  $: filesDone = !!hasGames || tracks > 0;
  $: if (!finished && cardOpen && coreDone && filesDone) finish();
  $: steps = [
    { id: 'card', done: cardOpen, title: 'Open your card', text: 'Put the SD card in this computer and choose it. Opening a card changes nothing on it.' },
    ...(takesCores ? [{ id: 'core', done: coreDone, title: 'Install a core', text: 'A core lets your device run one system, such as the Game Boy, or play music.' }] : []),
    { id: 'files', done: filesDone, title: playsMusic ? 'Add games or music' : 'Add your games', text: 'Choose the folder on this computer. You see what will be copied before anything is written.' },
  ];
  $: current = steps.find((s) => !s.done)?.id ?? '';
</script>

{#if !finished && !returning && hasGames !== null}
  <section class="sg" aria-labelledby="sg-title" data-testid="start-guide">
    <div class="sg-head">
      <h2 id="sg-title">Get started</h2>
      <Button variant="ghost" size="sm" on:click={finish}>Hide this guide</Button>
    </div>
    <ol>
      {#each steps as s, i (s.id)}
        <li class:done={s.done} aria-current={s.id === current ? 'step' : undefined}>
          <span class="sg-num" aria-hidden="true">{#if s.done}<Icon name="check" size={14} />{:else}{i + 1}{/if}</span>
          <div class="sg-text">
            <strong>{s.title}</strong>
            {#if s.done}<Badge tone="accent" size="sm">Done</Badge>{:else}<p>{s.text}</p>{/if}
          </div>
          {#if !s.done}
            <span class="sg-actions">
              {#if s.id === 'card'}
                <Button variant={s.id === current ? 'primary' : 'secondary'} size="sm" on:click={openCard}>Open card…</Button>
              {:else if s.id === 'core'}
                <Button variant={s.id === current ? 'primary' : 'secondary'} size="sm" disabled={!cardOpen} on:click={openMarketplace}>Find a core</Button>
              {:else}
                {#if playsMusic}<Button variant="secondary" size="sm" on:click={openMusic}>Add music</Button>{/if}
                <Button variant={s.id === current ? 'primary' : 'secondary'} size="sm" on:click={openLibrary}>Add games</Button>
              {/if}
            </span>
          {/if}
        </li>
      {/each}
    </ol>
  </section>
{/if}

<style>
  .sg { border: 1px solid var(--border); border-radius: 12px; background: var(--bg-surface); padding: 14px 16px; margin: 0 0 18px; }
  .sg-head { display: flex; justify-content: space-between; align-items: center; gap: 12px; }
  .sg-head h2 { margin: 0; font-size: 17px; }
  ol { list-style: none; margin: 8px 0 0; padding: 0; display: grid; }
  li { display: flex; align-items: center; gap: 12px; padding: 10px 0; border-top: 1px solid var(--border); }
  .sg-num { flex-shrink: 0; width: 26px; height: 26px; display: grid; place-items: center; border-radius: 99px; background: var(--bg-elevated); color: var(--text); font-size: 13px; font-weight: 700; }
  .done .sg-num { background: var(--accent-soft-bg); color: var(--accent-soft-text); }
  .sg-text { flex: 1; min-width: 0; font-size: 14px; }
  .done .sg-text { display: flex; align-items: center; gap: 8px; color: var(--text-secondary); }
  .sg-text p { margin: 2px 0 0; font-size: 13px; line-height: 1.45; color: var(--text-secondary); }
  .sg-actions { display: flex; gap: 8px; flex-wrap: wrap; justify-content: flex-end; }
  @media (max-width: 720px) { li { flex-wrap: wrap; } }
</style>
