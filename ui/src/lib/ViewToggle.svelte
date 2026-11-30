<script lang="ts">
  // Global icon-only List / Grid view mode toggle aligned to 32px toolbar height.
  export let value: 'list' | 'grid' = 'list';
  export let onChange: (mode: 'list' | 'grid') => void = () => {};
  export let label = 'View mode';
</script>

<div class="vt" role="group" aria-label={label}>
  <button
    type="button"
    class="vt-btn"
    class:active={value === 'list'}
    aria-label="List"
    title="List view"
    aria-pressed={value === 'list'}
    on:click={() => onChange('list')}
  >
    <svg viewBox="0 0 16 16" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" aria-hidden="true">
      <circle cx="2.75" cy="4" r="0.8" fill="currentColor" stroke="none" />
      <circle cx="2.75" cy="8" r="0.8" fill="currentColor" stroke="none" />
      <circle cx="2.75" cy="12" r="0.8" fill="currentColor" stroke="none" />
      <path d="M5.5 4h8M5.5 8h8M5.5 12h8" />
    </svg>
  </button>
  <button
    type="button"
    class="vt-btn"
    class:active={value === 'grid'}
    aria-label="Grid"
    title="Grid view"
    aria-pressed={value === 'grid'}
    on:click={() => onChange('grid')}
  >
    <svg viewBox="0 0 16 16" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" aria-hidden="true">
      <rect x="2.2" y="2.2" width="4.8" height="4.8" rx="1.2" />
      <rect x="9" y="2.2" width="4.8" height="4.8" rx="1.2" />
      <rect x="2.2" y="9" width="4.8" height="4.8" rx="1.2" />
      <rect x="9" y="9" width="4.8" height="4.8" rx="1.2" />
    </svg>
  </button>
</div>

<style>
  .vt {
    display: inline-flex;
    align-items: center;
    height: 32px;
    padding: 2px;
    gap: 2px;
    background: var(--bg-input);
    border: 1px solid var(--border-strong);
    border-radius: 8px;
    flex: none;
    box-sizing: border-box;
  }

  button.vt-btn {
    display: grid;
    place-items: center;
    width: 28px;
    height: 26px;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
    transition: background-color 0.14s ease, color 0.14s ease;
  }

  button.vt-btn:hover {
    color: var(--text);
  }

  button.vt-btn.active {
    background: var(--bg-hover);
    color: var(--accent);
  }

  button.vt-btn:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
</style>
