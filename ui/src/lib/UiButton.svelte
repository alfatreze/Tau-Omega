<script lang="ts">
  // Global button component for consistent sizing, variants, and focus states across views.
  export let variant: 'primary' | 'secondary' | 'ghost' | 'danger' = 'secondary';
  export let size: 'sm' | 'md' = 'sm';
  export let iconOnly = false;
  export let pill = false;
  export let active = false;
  export let disabled = false;
  export let type: 'button' | 'submit' | 'reset' = 'button';
  export let title = '';
  export let ariaLabel = '';
  export let ariaPressed: boolean | undefined = undefined;
  export let ariaExpanded: boolean | undefined = undefined;
  export let ariaHaspopup: 'menu' | 'listbox' | 'dialog' | undefined = undefined;
  export let className = '';
</script>

<button
  {type}
  {disabled}
  title={title || undefined}
  aria-label={ariaLabel || undefined}
  aria-pressed={ariaPressed}
  aria-expanded={ariaExpanded}
  aria-haspopup={ariaHaspopup}
  class={`ui-btn v-${variant} s-${size} ${iconOnly ? 'is-icon' : ''} ${pill ? 'is-pill' : ''} ${active ? 'is-active' : ''} ${className}`.trim()}
  on:click
>
  <slot />
</button>

<style>
  button.ui-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    font: inherit;
    line-height: 1;
    white-space: nowrap;
    border-radius: 8px;
    border: 1px solid transparent;
    cursor: pointer;
    flex: none;
    transition: background-color 0.14s ease, border-color 0.14s ease, color 0.14s ease, filter 0.14s ease;
  }

  button.ui-btn.s-sm {
    height: 32px;
    padding: 0 12px;
    font-size: 12.5px;
  }

  button.ui-btn.s-md {
    height: 36px;
    padding: 0 14px;
    font-size: 13px;
  }

  button.ui-btn.s-sm.is-icon {
    width: 32px;
    padding: 0;
  }

  button.ui-btn.s-md.is-icon {
    width: 36px;
    padding: 0;
  }

  button.ui-btn.is-pill {
    height: auto;
    padding: 4px 10px;
    font-size: 11.5px;
    border-radius: 999px;
  }

  button.ui-btn.v-primary {
    background: var(--accent-solid);
    color: var(--accent-on-solid);
    border-color: transparent;
    font-weight: 600;
  }
  button.ui-btn.v-primary:hover:not(:disabled) {
    filter: brightness(1.06);
  }

  button.ui-btn.v-secondary {
    background: var(--bg-surface);
    color: var(--text);
    border-color: var(--border-strong);
    font-weight: 500;
  }
  button.ui-btn.v-secondary:hover:not(:disabled) {
    background: var(--bg-hover);
    border-color: var(--accent);
    color: var(--accent);
  }

  button.ui-btn.v-ghost {
    background: transparent;
    color: var(--text-secondary);
    border-color: transparent;
    font-weight: 500;
  }
  button.ui-btn.v-ghost:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--text);
  }

  button.ui-btn.v-danger {
    background: transparent;
    color: var(--danger-text);
    border-color: var(--danger-border);
    font-weight: 500;
  }
  button.ui-btn.v-danger:hover:not(:disabled) {
    background: var(--danger-bg);
  }

  button.ui-btn.is-active {
    background: var(--accent-soft-bg);
    border-color: var(--accent-soft-border);
    color: var(--accent);
  }

  button.ui-btn:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  button.ui-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
</style>
