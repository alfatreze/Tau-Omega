<script lang="ts">
  // Settings -> General: card & core behaviour preferences, update checks, and developer tools.
  import { onMount } from 'svelte';
  import {
    cardMarkerStatus,
    errorMessage,
    getPrefs,
    removeCardMarker,
    setCardMarker,
    setPrefs,
  } from './tau-api';
  import type { MarkerStatus, Prefs, PrefsView } from './types';
  import { showToast } from './toastStore';
  import { Button, ToggleSwitch } from '@ui';
  import JotegoRenameModal from './JotegoRenameModal.svelte';

  export let card = '';

  let marker: MarkerStatus | null = null;
  let prefs: PrefsView | null = null;
  let errorMsg = '';
  let showJotego = false;

  async function loadMarker() {
    try {
      marker = card ? await cardMarkerStatus(card) : null;
    } catch {
      marker = null;
    }
  }

  async function toggleMarker() {
    if (!prefs) return;
    const on = prefs.card_marker !== 'on';
    errorMsg = '';
    try {
      marker = await setCardMarker(on ? 'on' : 'off', card || null);
      prefs = await getPrefs();
      showToast(on ? 'Spotlight will be kept off Pocket cards.' : 'Cards will no longer get the marker.');
    } catch (error) {
      errorMsg = `Could not save: ${errorMessage(error)}`;
    }
  }

  async function dropMarker() {
    errorMsg = '';
    try {
      marker = await removeCardMarker(card);
      showToast('The marker was removed from this card.');
    } catch (error) {
      errorMsg = `Could not remove it: ${errorMessage(error)}`;
    }
  }

  async function update(change: Partial<Prefs>, message = 'Saved.') {
    if (!prefs) return;
    errorMsg = '';
    try {
      prefs = await setPrefs({ ...prefs, ...change });
      showToast(message);
    } catch (error) {
      errorMsg = `Could not save: ${errorMessage(error)}`;
    }
  }

  onMount(async () => {
    try {
      prefs = await getPrefs();
    } catch (error) {
      errorMsg = `Could not read preferences: ${errorMessage(error)}`;
    }
    await loadMarker();
  });
</script>

{#if errorMsg}
  <p class="gs-err" role="alert">{errorMsg}</p>
{/if}

{#if prefs}
  <section class="gs-card" aria-labelledby="gs-card-title">
    <h2 id="gs-card-title">Cards &amp; cores</h2>
    {#if marker?.applies !== false}
    <div class="ls-row gs-first">
      <div>
        <b>Keep Spotlight off Pocket cards</b>
        <small>
          Adds an empty <code>.metadata_never_index</code> file at the card’s root when Tau Omega writes to a card, so macOS stops scanning it (faster writes, fewer “in use” errors).
          {prefs.card_marker === 'ask' ? 'Not decided yet.' : prefs.card_marker === 'on' ? 'On.' : 'Off.'}{#if marker?.is_card}{' '}This card: {marker.present ? 'has the marker' : 'no marker'}.{/if}
        </small>
      </div>
      <div class="ls-btns">
        <ToggleSwitch checked={prefs.card_marker === 'on'} label="Keep Spotlight off Pocket cards" on:click={toggleMarker} />
        {#if marker?.present}
          <Button variant="ghost" size="xs" on:click={dropMarker}>Remove from this card</Button>
        {/if}
      </div>
    </div>
    {/if}

    <div class="ls-row">
      <div>
        <b>Cores the Pocket cannot use</b>
        <small>
          When a core is missing a file it needs, or is broken, it clutters the Pocket’s menu. Nothing is ever deleted: a hidden core is moved to <code>Disabled Cores</code> and can be enabled again from Cores.
        </small>
      </div>
      <div>
        <label class="ls-sel">
          <span class="sr">What to do about cores the Pocket cannot use</span>
          <select
            value={prefs.core_disable}
            on:change={(e) => void update({ core_disable: e.currentTarget.value as 'ask' | 'auto' | 'never' }, 'Saved.')}
          >
            <option value="ask">Ask me when I open a card</option>
            <option value="auto">Hide them automatically</option>
            <option value="never">Never suggest hiding</option>
          </select>
        </label>
      </div>
    </div>

    <div class="ls-row">
      <div>
        <b>Manage clean Jotego names on card</b>
        <small>Replace stock jt* platform slugs in Platforms/jt*.json with clean game names after installs and updates. Never touches Cores/ or custom names.</small>
      </div>
      <div class="ls-btns">
        {#if card}
          <Button variant="ghost" size="xs" on:click={() => (showJotego = true)}>Review card names...</Button>
        {/if}
        <ToggleSwitch
          checked={prefs.manage_jotego_names}
          label="Manage clean Jotego names on card"
          on:click={() => {
            const on = !prefs?.manage_jotego_names;
            void update({ manage_jotego_names: on }, on ? 'Clean Jotego names will be kept up to date.' : 'Jotego names are left alone.');
          }}
        />
      </div>
    </div>

    <div class="ls-row">
      <div>
        <b>Write the cue index anyway (testing)</b>
        <small>Cue sheets and chapters go into the library even when a Tau core on the card cannot read them. That core will show an empty library until it is updated or removed. Leave this off unless you are testing.</small>
      </div>
      <div>
        <ToggleSwitch
          checked={!!prefs.force_cue_index}
          label="Write the cue index anyway"
          on:click={() => {
            const on = !prefs?.force_cue_index;
            void update({ force_cue_index: on }, on ? 'The cue index will be written even for cores that cannot read it.' : 'Cores that cannot read cue sheets keep a plain library.');
          }}
        />
      </div>
    </div>

    <div class="ls-row">
      <div>
        <b>Check for Tau updates</b>
        <small>When the app starts, ask GitHub for the public release list (nothing about you or your card is sent). Installing is always your action.</small>
      </div>
      <div>
        <ToggleSwitch
          checked={prefs.check_updates}
          label="Check for Tau updates"
          on:click={() => {
            const on = !prefs?.check_updates;
            void update({ check_updates: on, update_notice_shown: true }, on ? 'Update checks are on.' : 'Update checks are off.');
          }}
        />
      </div>
    </div>

    <div class="ls-row">
      <div>
        <b>Notices</b>
        <small>Show the one-time messages again.</small>
      </div>
      <div>
        <Button
          variant="ghost"
          size="xs"
          disabled={!prefs.remove_explained && !prefs.slow_alert_suppressed && prefs.card_marker === 'ask' && !prefs.update_notice_shown}
          on:click={() =>
            update(
              { remove_explained: false, slow_alert_suppressed: false, update_notice_shown: false, card_marker: 'ask' },
              'Notices will show again.',
            )}
        >
          Reset notices
        </Button>
      </div>
    </div>
  </section>
{:else if !errorMsg}
  <section class="gs-card"><p class="gs-loading">Loading preferences…</p></section>
{/if}

{#if showJotego && card}
  <JotegoRenameModal {card} onClose={() => (showJotego = false)} onApplied={() => window.dispatchEvent(new CustomEvent('tau-cores-changed'))} />
{/if}

<style>
  .gs-card {
    max-width: 820px;
    margin-bottom: 14px;
    padding: 22px 24px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--bg-card);
  }
  h2 {
    margin: 0 0 12px;
  }
  .gs-loading {
    margin: 0;
    color: var(--text-muted);
    font-size: 13px;
  }
  .gs-err {
    max-width: 820px;
    margin: 0 0 12px;
    padding: 10px 14px;
    border-radius: 10px;
    border: 1px solid var(--danger-border);
    background: var(--danger-bg);
    color: var(--danger-text);
    font-size: 13px;
  }
  .ls-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    padding: 12px 0;
    border-top: 1px solid var(--border);
  }
  .ls-row.gs-first {
    border-top: 0;
    padding-top: 4px;
  }
  .ls-row > div:first-child {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .ls-row small {
    color: var(--text-muted);
    font-size: 12px;
    line-height: 1.45;
  }
  .ls-btns {
    display: flex;
    gap: 8px;
    align-items: center;
    flex-wrap: wrap;
    justify-content: flex-end;
  }
  .ls-sel select {
    font: inherit;
    font-size: 13px;
    color: var(--text);
    background: var(--bg-input);
    border: 1px solid var(--border-strong);
    border-radius: 9px;
    padding: 8px 10px;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
  }
</style>
