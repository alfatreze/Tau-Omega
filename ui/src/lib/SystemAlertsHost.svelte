<script lang="ts">
  // Modular per-system alerts & updaters host.
  // Renders card-level alerts and updaters scoped to the systems actually installed/active,
  // plus app-wide Omega self-update notice.
  import { Button } from '@ui';
  import CardMarkerPrompt from './CardMarkerPrompt.svelte';
  import SettingsFileWarning from './SettingsFileWarning.svelte';
  import DisableCoresDialog from './DisableCoresDialog.svelte';
  import UpdateBanner from './UpdateBanner.svelte';
  import OmegaUpdate from './OmegaUpdate.svelte';
  import CardNotices from './CardNotices.svelte';
  import OfflineReconcileModal from './OfflineReconcileModal.svelte';
  import SameCardQuestion from './SameCardQuestion.svelte';
  import ScanShrunkModal from './ScanShrunkModal.svelte';
  import { firmwareStatus } from './tau-api';
  import { sentSummary } from './sendStore';
  import { profileChanges, reviewAsked } from './cardProfileStore';
  import { cardDevice, cardTargetInspectStore, offlineReconcilePlanStore } from './systemStore';
  import { installedSystemUpdaters } from './systemUpdaters';
  import type { Core, FirmwareCardStatus } from './types';

  export let path = '';
  /** The Spotlight question is about the card, so it is asked on the Card page only. */
  export let onCardPage = true;
  export let cores: Core[] = [];
  export let openPackage: (zipPath: string) => void;
  export let changed: () => void = () => {};
  /** Opens what belongs on the card. */
  export let openProfile: () => void = () => {};
  export let openFirmware: (systemId: 'analogue_pocket' | 'game_bub' | 'dspico') => void = () => {};

  $: hasPocket = $installedSystemUpdaters.some((u) => u.id === 'analogue_pocket');
  $: hasGameBub = $installedSystemUpdaters.some((u) => u.id === 'game_bub');
  $: hasDspico = $installedSystemUpdaters.some((u) => u.id === 'dspico');

  $: activeHardware = $cardTargetInspectStore?.hardware_id ?? $cardDevice?.device ?? 'analogue_pocket';
  $: isPocketCard = activeHardware === 'analogue_pocket';

  let gbStatus: FirmwareCardStatus | null = null;
  let lastGbKey = '';
  $: if (hasGameBub && `${path}|${activeHardware}` !== lastGbKey) {
    lastGbKey = `${path}|${activeHardware}`;
    firmwareStatus(path || null, 'game_bub')
      .then((s) => {
        gbStatus = s;
      })
      .catch(() => {
        gbStatus = null;
      });
  } else if (!hasGameBub) {
    gbStatus = null;
  }

  $: gbUf2Ready = !!gbStatus?.uf2_drives.length;
  $: gbMinFw = gbStatus?.required_min_firmware ?? null;

  let reconcileModalOpen = false;
  let lastReconcileNotice = '';
  $: reconcilePlan = $offlineReconcilePlanStore;
</script>

{#if reconcilePlan?.unsure.length}
  <SameCardQuestion card={path} label={reconcilePlan.card_label} unsure={reconcilePlan.unsure} />
{/if}
{#if reconcilePlan && reconcilePlan.items.length > 0}
  <div class="sys-alert-bar" role="status" data-system-alert="offline_intent">
    <span>
      <strong>{reconcilePlan.items.length}</strong> {reconcilePlan.items.length === 1 ? 'file is' : 'files are'} waiting for <strong>{reconcilePlan.card_label}</strong>:
      {reconcilePlan.ready_count} ready{#if reconcilePlan.conflict_count}, {reconcilePlan.conflict_count} changed on the card{/if}{#if reconcilePlan.satisfied_count}, {reconcilePlan.satisfied_count} already on card{/if}.
    </span>
    <span class="sys-alert-actions">
      <Button variant="primary" size="sm" on:click={() => (reconcileModalOpen = true)}>
        Review and send…
      </Button>
    </span>
  </div>
{/if}
{#if $profileChanges}
  <div class="sys-alert-bar" role="status" data-system-alert="card_profile">
    <span><strong>{$profileChanges.count}</strong> {$profileChanges.count === 1 ? 'change' : 'changes'} to review for <strong>{$profileChanges.label}</strong>, from what belongs on it.</span>
    <span class="sys-alert-actions">
      <Button variant="primary" size="sm" on:click={() => { openProfile(); reviewAsked.set(true); }}>Review…</Button>
    </span>
  </div>
{/if}
{#if lastReconcileNotice}
  <p class="sys-reconcile-note" role="status">{lastReconcileNotice}</p>
{/if}
{#if reconcileModalOpen && reconcilePlan}
  <OfflineReconcileModal
    card={path}
    plan={reconcilePlan}
    on:close={() => (reconcileModalOpen = false)}
    on:applied={(e) => {
      lastReconcileNotice = sentSummary(e.detail);
      changed();
    }}
  />
{/if}

<ScanShrunkModal />

{#if hasPocket && isPocketCard}
  {#if onCardPage}<CardMarkerPrompt card={path} />{/if}
  <SettingsFileWarning card={path} />
  <DisableCoresDialog card={path} ready={cores.length > 0} {changed} />
  <UpdateBanner card={path} {openPackage} />
{/if}

{#if hasGameBub && (gbUf2Ready || (activeHardware === 'game_bub' && gbMinFw))}
  <div class="sys-alert-bar" role="status" data-system-alert="game_bub">
    <span>
      {#if gbUf2Ready}
        Game Bub USB update drive (<code>{gbStatus?.uf2_drives[0]?.label}</code>) connected and ready to flash.
      {:else}
        Installed Game Bub cores require firmware <strong>{gbMinFw}+</strong>.
      {/if}
    </span>
    <span class="sys-alert-actions">
      <Button variant="primary" size="sm" on:click={() => openFirmware('game_bub')}>
        Open Game Bub updater
      </Button>
    </span>
  </div>
{/if}

{#if hasDspico && activeHardware === 'dspico' && $cardTargetInspectStore}
  <div class="sys-alert-bar" role="status" data-system-alert="dspico">
    <span>
      DSpico card active ({$cardTargetInspectStore.rom_count} ROMs). Connect DSpico in RP2040 bootloader mode (<code>RPI-RP2</code>) or manage Pico Loader from the DSpico updater.
    </span>
    <span class="sys-alert-actions">
      <Button variant="ghost" size="sm" on:click={() => openFirmware('dspico')}>
        DSpico updater
      </Button>
    </span>
  </div>
{/if}

<OmegaUpdate />
<CardNotices />

<style>
  .sys-alert-bar{display:flex;flex-wrap:wrap;gap:10px 16px;align-items:center;justify-content:space-between;margin:12px 16px 14px;padding:12px 16px;border:1px solid var(--border-strong);border-radius:10px;background:var(--info-bg);color:var(--text);font-size:13px;line-height:1.5}
  .sys-alert-actions{display:flex;gap:8px}
  .sys-reconcile-note{margin:6px 16px;font-size:12.5px;color:var(--accent-soft-text)}
  code{font-size:12px}
</style>
