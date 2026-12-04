// How an import treats originals when the user has saved a choice (D-042). 'ask' leaves it open each time.
import { hostKvGet, hostKvSet } from './tau-api';
import type { Handling } from './generated';

export interface ImportDefaults { handling: Handling | 'ask'; library: string }
const NS = 'import';
const KEY = 'defaults';

export async function readImportDefaults(): Promise<ImportDefaults> {
  try {
    const saved = JSON.parse((await hostKvGet(NS, KEY)) ?? '{}') as Partial<ImportDefaults>;
    return { handling: saved.handling ?? 'ask', library: saved.library ?? '' };
  } catch {
    return { handling: 'ask', library: '' };
  }
}

export const saveImportDefaults = (defaults: ImportDefaults) => hostKvSet(NS, KEY, JSON.stringify(defaults));
