<script lang="ts">
  // Changes are waiting for a card of this name, and Omega cannot tell whether it is this one. Nothing is sent before
  // the user says so (D-046).
  import { Button } from '@ui';
  import { errorMessage } from './backend';
  import { plural } from './format';
  import { offlineIntentSameCard } from './tau-api';
  import { refreshOfflineReconcile } from './systemStore';
  import type { OfflineIntentRecord } from './generated';

  export let card = '';
  export let label = '';
  export let unsure: OfflineIntentRecord[] = [];

  let busy = false;
  let error = '';
  $: names = unsure.slice(0, 3).map((i) => i.title).join(', ');

  async function answer(same: boolean) {
    busy = true;
    error = '';
    try {
      await offlineIntentSameCard(card, unsure.map((i) => i.id), same);
      await refreshOfflineReconcile(card);
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="scq" role="group" aria-labelledby="scq-title" data-testid="same-card-question">
  <div>
    <strong id="scq-title">Is this the same card?</strong>
    <p>
      {plural(unsure.length, 'change')} {unsure.length === 1 ? 'is' : 'are'} waiting for a card called {label}: {names}{unsure.length > 3 ? ` and ${unsure.length - 3} more` : ''}.
      Tau Omega cannot tell whether it is this one. Nothing is sent until you answer.
    </p>
    {#if error}<p role="alert">{error}</p>{/if}
  </div>
  <span class="scq-actions">
    <Button variant="secondary" size="sm" disabled={busy} on:click={() => answer(true)}>Yes, it is this card</Button>
    <Button variant="ghost" size="sm" disabled={busy} on:click={() => answer(false)}>No, another card</Button>
  </span>
</div>

<style>
  .scq { display: flex; flex-wrap: wrap; gap: 10px 16px; align-items: center; justify-content: space-between; margin: 12px 16px 14px; padding: 12px 16px; border: 1px solid var(--border-strong); border-radius: 10px; background: var(--info-bg); color: var(--text); font-size: 13px; line-height: 1.5; }
  .scq > div { flex: 1 1 360px; min-width: 0; overflow-wrap: anywhere; }
  .scq p { margin: 2px 0 0; }
  .scq-actions { display: flex; gap: 8px; flex-wrap: wrap; }
</style>
