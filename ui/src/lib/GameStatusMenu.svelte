<script lang="ts">
  import { Icon } from '@ui';
  import {
    GAME_STATUS_BY_ID,
    GAME_STATUS_OPTIONS,
    gameStatusMap,
    setGameStatus,
    type GameStatusId,
  } from './gameStatusStore';

  export let statusKey: string;
  export let compact = false;

  let open = false;

  $: currentId = ($gameStatusMap[statusKey] ?? null) as GameStatusId | null;
  $: current = currentId ? GAME_STATUS_BY_ID[currentId] : null;

  function choose(next: GameStatusId | null) {
    setGameStatus(statusKey, next);
    open = false;
  }

  function onKey(e: KeyboardEvent) {
    if (open && e.key === 'Escape') {
      e.stopPropagation();
      open = false;
    }
  }
</script>

<svelte:window on:keydown={onKey} />

<div class="gsm-wrap" class:compact>
  <button
    type="button"
    class="gsm-trigger"
    class:has-status={!!current}
    data-status={currentId ?? 'none'}
    aria-haspopup="menu"
    aria-expanded={open}
    title={current ? `Status: ${current.label}` : 'Set play status'}
    on:click|stopPropagation={() => (open = !open)}
  >
    <Icon name={current ? current.icon : 'clock'} size={13} />
    {#if !compact}
      <span>{current ? current.label : 'Set status'}</span>
      <Icon name="caret-down" size={11} />
    {:else if current}
      <span class="gsm-dot-label">{current.label}</span>
    {/if}
  </button>

  {#if open}
    <div
      class="gsm-backdrop"
      role="presentation"
      on:click|stopPropagation={() => (open = false)}
    ></div>
    <div class="gsm-menu" role="menu" aria-label="Game play status">
      {#each [1, 2, 3] as grp, gi (grp)}
        {#if gi > 0}
          <div class="gsm-sep" role="separator"></div>
        {/if}
        {#each GAME_STATUS_OPTIONS.filter((o) => o.group === grp) as opt (opt.id)}
          <button
            type="button"
            class="gsm-item"
            class:selected={currentId === opt.id}
            role="menuitemradio"
            aria-checked={currentId === opt.id}
            on:click|stopPropagation={() => choose(currentId === opt.id ? null : opt.id)}
          >
            <Icon name={opt.icon} size={15} className="gsm-item-ic" />
            <span class="gsm-item-lbl">{opt.label}</span>
            {#if currentId === opt.id}
              <Icon name="check" size={13} className="gsm-item-check" />
            {/if}
          </button>
        {/each}
      {/each}
      {#if current}
        <div class="gsm-sep" role="separator"></div>
        <button
          type="button"
          class="gsm-item gsm-clear"
          role="menuitem"
          on:click|stopPropagation={() => choose(null)}
        >
          <Icon name="x" size={14} className="gsm-item-ic" />
          <span class="gsm-item-lbl">Clear status</span>
        </button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .gsm-wrap {
    position: relative;
    display: inline-flex;
  }

  .gsm-trigger {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: var(--ctrl-h-xs);
    padding: 0 9px;
    border-radius: 7px;
    border: 1px solid var(--border-strong);
    background: var(--bg-elevated);
    color: var(--text-secondary);
    font: inherit;
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
    white-space: nowrap;
    transition: border-color 0.14s ease, background-color 0.14s ease, color 0.14s ease;
  }

  .gsm-wrap.compact .gsm-trigger {
    height: 24px;
    padding: 0 7px;
    font-size: 11px;
  }

  .gsm-trigger:hover {
    border-color: var(--accent);
    color: var(--text);
  }

  .gsm-trigger.has-status {
    border-color: var(--accent-soft-border);
    background: var(--accent-soft-bg);
    color: var(--accent-soft-text);
    font-weight: 600;
  }

  .gsm-dot-label {
    max-width: 92px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .gsm-backdrop {
    position: fixed;
    inset: 0;
    z-index: 90;
  }

  .gsm-menu {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    z-index: 91;
    min-width: 196px;
    padding: 5px;
    border-radius: 11px;
    border: 1px solid var(--border-strong);
    background: var(--bg-elevated);
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.34);
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .gsm-sep {
    height: 1px;
    margin: 4px 6px;
    background: var(--border);
  }

  .gsm-item {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    padding: 7px 9px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }

  .gsm-item:hover {
    background: var(--bg-hover);
  }

  .gsm-item.selected {
    background: var(--accent-soft-bg);
    color: var(--accent-soft-text);
    font-weight: 600;
  }

  .gsm-item :global(.gsm-item-ic) {
    color: var(--text-muted);
    flex: none;
  }

  .gsm-item.selected :global(.gsm-item-ic),
  .gsm-item.selected :global(.gsm-item-check) {
    color: var(--accent);
  }

  .gsm-item-lbl {
    flex: 1;
    min-width: 0;
  }

  .gsm-clear {
    color: var(--text-muted);
  }
</style>
