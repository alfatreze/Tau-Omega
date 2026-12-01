// Modular registry mapping installed/enabled target systems to their updater
// channels, card alert hooks, and firmware delivery methods.
import { derived, writable } from 'svelte/store';
import type { PackCatalogEntry } from './generated';
import { activeSystem, cardDevice, cardTargetInspectStore, packCatalogStore, systemsStore } from './systemStore';
import type { DeviceKind } from './types';

export type SystemModuleId = 'analogue_pocket' | 'game_bub' | 'dspico';
export const selectedFirmwareModule = writable<SystemModuleId>('analogue_pocket');

export type SystemUpdaterDescriptor = {
  id: SystemModuleId;
  name: string;
  shortName: string;
  beta: boolean;
  updaterMode: 'sd_card_root' | 'usb_uf2' | 'usb_uf2_and_loader';
  releaseRepo: string;
  artifactHint: string;
  alertKinds: ('card_marker' | 'meter_settings_repair' | 'disable_broken_cores' | 'core_updates' | 'uf2_ready' | 'min_firmware')[];
};

const BUILTIN_UPDATERS: Record<SystemModuleId, SystemUpdaterDescriptor> = {
  analogue_pocket: {
    id: 'analogue_pocket',
    name: 'Analogue Pocket',
    shortName: 'Pocket',
    beta: false,
    updaterMode: 'sd_card_root',
    releaseRepo: 'analogue-pocket',
    artifactHint: 'pocket_firmware_*.bin on SD root',
    alertKinds: ['card_marker', 'meter_settings_repair', 'disable_broken_cores', 'core_updates'],
  },
  game_bub: {
    id: 'game_bub',
    name: 'Game Bub',
    shortName: 'Game Bub',
    beta: true,
    updaterMode: 'usb_uf2',
    releaseRepo: 'eli-lippert/gamebub',
    artifactHint: 'gamebub-*.uf2 via USB-C bootloader',
    alertKinds: ['uf2_ready', 'min_firmware'],
  },
  dspico: {
    id: 'dspico',
    name: 'DSpico',
    shortName: 'DSpico',
    beta: true,
    updaterMode: 'usb_uf2_and_loader',
    releaseRepo: 'LNH-team/dspico-firmware',
    artifactHint: 'DSpico.uf2 via RPI-RP2 + Pico Loader',
    alertKinds: ['uf2_ready'],
  },
};

function isKnownModule(id: string): id is SystemModuleId {
  return id === 'analogue_pocket' || id === 'game_bub' || id === 'dspico';
}

export function resolveInstalledUpdaters(
  catalog: PackCatalogEntry[],
  systems: { id: DeviceKind }[],
  inspectedHardwareId?: string | null,
): SystemUpdaterDescriptor[] {
  const enabledIds = new Set<SystemModuleId>();
  for (const entry of catalog) {
    if (entry.enabled && isKnownModule(entry.id)) {
      enabledIds.add(entry.id);
    }
  }
  for (const sys of systems) {
    if (isKnownModule(sys.id)) enabledIds.add(sys.id);
  }
  if (inspectedHardwareId && isKnownModule(inspectedHardwareId)) {
    enabledIds.add(inspectedHardwareId);
  }
  // Analogue Pocket remains available whenever no pack catalog override disabled it.
  if (enabledIds.size === 0 || catalog.length === 0) {
    enabledIds.add('analogue_pocket');
  }
  const order: SystemModuleId[] = ['analogue_pocket', 'game_bub', 'dspico'];
  return order.filter((id) => enabledIds.has(id)).map((id) => BUILTIN_UPDATERS[id]);
}

export const installedSystemUpdaters = derived(
  [packCatalogStore, systemsStore, cardTargetInspectStore],
  ([$catalog, $systems, $inspect]) =>
    resolveInstalledUpdaters($catalog, $systems, $inspect?.hardware_id ?? null),
);

export const activeSystemUpdater = derived(
  [installedSystemUpdaters, activeSystem, cardDevice, cardTargetInspectStore],
  ([$installed, $active, $dev, $inspect]) => {
    const targetId = $inspect?.hardware_id ?? $dev?.device ?? $active;
    return $installed.find((u) => u.id === targetId) ?? $installed[0] ?? BUILTIN_UPDATERS.analogue_pocket;
  },
);

export function updaterForSystem(id: string): SystemUpdaterDescriptor | null {
  return isKnownModule(id) ? BUILTIN_UPDATERS[id] : null;
}
