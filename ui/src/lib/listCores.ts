// Cores that keep their own game list (D-039): a game sent to one goes through that list, not into a folder beside it.
import { get } from 'svelte/store';
import type { DeviceKind } from './generated';
import { matchingPlugins } from './pluginMatch';
import { activationOf, pluginSettings } from './pluginSettingsStore';
import type { PlatformNode } from './types';

export interface ListCore {
  coreId: string;
  name: string;
  pluginId: string;
  title: string;
  /** The system whose games go through the list. */
  platform: string;
}

export function listCoresOn(hardwareId: string, nodes: PlatformNode[]): ListCore[] {
  const out: ListCore[] = [];
  for (const c of nodes.flatMap((n) => n.cores).filter((core) => !core.disabled)) {
    for (const p of matchingPlugins({ device: hardwareId as DeviceKind, coreId: c.id, platformIds: [c.platform, ...c.platforms] })) {
      if (!p.library?.takes_library_sends || activationOf(get(pluginSettings), p.id) === 'off') continue;
      out.push({ coreId: c.id, name: c.shortname || c.id, pluginId: p.id, title: p.library.title, platform: p.library.platform });
    }
  }
  return out;
}
