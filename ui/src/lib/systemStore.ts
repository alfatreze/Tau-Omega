// Global per-system and modular Target Pack state (`D-026`, `D-029`).
// Keeps Analogue Pocket built-in by default while letting users enable/disable
// additional hardware/stack packs and bind each opened SD card via CardSetupWizard.
import { derived, writable } from 'svelte/store';
import type {
  CardBindingRecord,
  CardDetectionResult,
  PackCatalogEntry,
  ReconcilePlan,
  TargetCardInspect,
} from './generated';
import {
  cardDetectCandidates,
  cardDetectDevice,
  cardInspectTarget,
  offlineIntentReconcile,
  packsCatalog,
  packsSetEnabled,
  systemsList,
} from './tau-api';
import type { CardDeviceInfo, DeviceKind, SystemProfile } from './types';
import { checkProfile } from './cardProfileStore';

export const DEFAULT_SYSTEMS: SystemProfile[] = [
  {
    id: 'analogue_pocket',
    name: 'Analogue Pocket',
    short_name: 'Pocket',
    beta: false,
    firmware_method: 'sd_card_root',
    supports_music_library: true,
  },
];

function initialSystem(): DeviceKind {
  try {
    const saved = localStorage.getItem('tau.system');
    if (saved === 'analogue_pocket' || saved === 'game_bub') return saved;
  } catch { /* ignore */ }
  return 'analogue_pocket';
}

export const systemsStore = writable<SystemProfile[]>(DEFAULT_SYSTEMS);
export const activeSystem = writable<DeviceKind>(initialSystem());
export const cardDevice = writable<CardDeviceInfo | null>(null);

export const packCatalogStore = writable<PackCatalogEntry[]>([]);
export const cardBindingStore = writable<CardBindingRecord | null>(null);
export const cardTargetInspectStore = writable<TargetCardInspect | null>(null);
export const offlineReconcilePlanStore = writable<ReconcilePlan | null>(null);
export const cardWizardStore = writable<{
  open: boolean;
  cardPath: string;
  detection: CardDetectionResult | null;
}>({ open: false, cardPath: '', detection: null });

export const activeSystemProfile = derived(
  [systemsStore, activeSystem],
  ([$systems, $active]) => $systems.find((s) => s.id === $active) ?? DEFAULT_SYSTEMS[0],
);

export function setActiveSystem(id: DeviceKind) {
  activeSystem.set(id);
  try { localStorage.setItem('tau.system', id); } catch { /* ignore */ }
}

function syncSystemsFromPacks(packs: PackCatalogEntry[], allLegacy: SystemProfile[]) {
  const enabledMultiCore = packs.filter(
    (p) => p.kind === 'hardware' && p.enabled && (p.topology === 'multi_core_host' || p.id === 'analogue_pocket'),
  );
  if (!enabledMultiCore.length) return;
  const ids = new Set(enabledMultiCore.map((p) => p.id));
  const filtered = allLegacy.filter((s) => ids.has(s.id));
  if (filtered.length) systemsStore.set(filtered);
}

let cachedLegacySystems: SystemProfile[] = DEFAULT_SYSTEMS;

export async function refreshPackCatalog() {
  try {
    const packs = await packsCatalog();
    packCatalogStore.set(packs);
    syncSystemsFromPacks(packs, cachedLegacySystems);
    return packs;
  } catch {
    return [];
  }
}

export async function togglePackEnabled(packId: string, enabled: boolean) {
  const updated = await packsSetEnabled(packId, enabled);
  packCatalogStore.set(updated);
  syncSystemsFromPacks(updated, cachedLegacySystems);
  return updated;
}

let loadedSystems = false;
export function loadSystems() {
  if (loadedSystems) return;
  loadedSystems = true;
  systemsList().then(
    (list) => {
      if (list.length) {
        cachedLegacySystems = list;
        systemsStore.set(list);
      }
      void refreshPackCatalog();
    },
    () => {
      void refreshPackCatalog();
    },
  );
}

let syncedFor = '';
export async function syncSystemForCard(card: string) {
  if (!card) {
    syncedFor = '';
    cardDevice.set(null);
    return;
  }
  if (syncedFor === card) return;
  syncedFor = card;
  try {
    const info = await cardDetectDevice(card);
    if (syncedFor !== card) return;
    cardDevice.set(info);
    if (info.device) setActiveSystem(info.device);
  } catch {
    if (syncedFor === card) cardDevice.set(null);
  }
}

export async function refreshOfflineReconcile(card: string): Promise<ReconcilePlan | null> {
  if (!card.trim()) {
    offlineReconcilePlanStore.set(null);
    return null;
  }
  try {
    const plan = await offlineIntentReconcile(card);
    offlineReconcilePlanStore.set(plan.items.length || plan.unsure.length ? plan : null);
    return plan;
  } catch {
    return null;
  }
}

export async function inspectAndMaybeWizard(card: string, forceWizard = false): Promise<CardDetectionResult | null> {
  if (!card.trim()) {
    cardBindingStore.set(null);
    cardTargetInspectStore.set(null);
    offlineReconcilePlanStore.set(null);
    void checkProfile('');
    return null;
  }
  try {
    const det = await cardDetectCandidates(card);
    cardBindingStore.set(det.binding);
    if (det.binding) {
      void refreshPackCatalog();
    }
    const insp = await cardInspectTarget(card).catch(() => null);
    cardTargetInspectStore.set(insp);
    if (det.needs_wizard || forceWizard) {
      await refreshPackCatalog();
      cardWizardStore.set({ open: true, cardPath: card, detection: det });
    }
    void refreshOfflineReconcile(card);
    void checkProfile(card);
    return det;
  } catch {
    return null;
  }
}

export async function openCardWizard(card: string) {
  return inspectAndMaybeWizard(card, true);
}

export function closeCardWizard() {
  cardWizardStore.set({ open: false, cardPath: '', detection: null });
}
