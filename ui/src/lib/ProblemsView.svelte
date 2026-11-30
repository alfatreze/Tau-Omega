<script lang="ts">
  import { Badge, Button, EmptyState } from '@ui';
  import type { Problem, ProblemKind } from './types';
  export let path = ''; export let problems: Problem[] | null = null; export let notice = ''; export let loading = false;
  export let choose: () => void; export let scan: () => void;

  const LABELS: Record<ProblemKind, string> = {
    duplicate: 'Duplicate files',
    missing_tag: 'Missing title or artist tags',
    unsupported_format: 'Unsupported tag format',
    path_issue: 'Path issues',
    missing_cover: 'Missing cover art',
    will_not_play: 'The Pocket will not play these',
    replay_gain: 'Incomplete ReplayGain tags',
  };
  const ORDER: ProblemKind[] = ['duplicate', 'missing_tag', 'unsupported_format', 'path_issue', 'missing_cover', 'will_not_play', 'replay_gain'];

  $: byKind = ORDER.map((kind) => ({ kind, items: (problems ?? []).filter((p) => p.kind === kind) })).filter((g) => g.items.length);
</script>
<section class="page" aria-labelledby="problems-title">
  <header><div><p class="eyebrow">LIBRARY HEALTH</p><h1 id="problems-title">Problems</h1><p class="lede">Duplicate content, missing tags, path issues a card sync would rewrite or collide on, folders with no cover art, files the Pocket cannot play and incomplete ReplayGain tags. Nothing is changed or deleted.</p></div></header>
  <section class="settings-card"><div class="picker-row"><input bind:value={path} placeholder="/Users/me/Music"/><Button on:click={choose}>Choose</Button><Button variant="primary" disabled={loading} on:click={scan}>{loading ? 'Scanning…' : 'Find problems'}</Button></div><p class="notice" role="status">{notice}</p></section>
  {#if problems?.length}
    <section class="comparison-counts problems-counts"><span><b>{problems.length}</b> problems</span><span><b>{byKind.length}</b> categories</span></section>
    {#each byKind as group}
      <section class="settings-card">
        <h2>{LABELS[group.kind]} <Badge>{group.items.length}</Badge></h2>
        <div class="settings-values">
          {#each group.items as item}
            <div><span>{item.files.length} file{item.files.length === 1 ? '' : 's'}</span><strong title={item.files.join(' · ')}>{item.message}: {item.files.join(' · ')}</strong></div>
          {/each}
        </div>
      </section>
    {/each}
  {:else if problems}
    <EmptyState icon="check" title="No problems found" description="This media root has no duplicate content, tag, path, or cover issues." />
  {:else}
    <EmptyState icon="warning" title="No folder scanned" description="Choose a local media root to inspect it." />
  {/if}
</section>
<style>
  .problems-counts { grid-template-columns: repeat(2, 1fr); max-width: 360px; }
</style>
