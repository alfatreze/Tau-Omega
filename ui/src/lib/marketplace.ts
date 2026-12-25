/** Pure helpers for the Marketplace page (kept out of the component so they can be checked on their own). */
import type { CatalogCore, CoreStatus, CoreStatusKind, MarketSource, Popularity } from './types';

export type Sort = 'newest' | 'played' | 'rated' | 'name';
/** Ratings and player counts by lowercase core id. They are about Analogue Pocket cores only. */
export type PopularityMap = Record<string, Popularity>;
export const popularityOf = (c: CatalogCore, map: PopularityMap): Popularity | null => ((c.device ?? 'analogue_pocket') === 'analogue_pocket' ? map[c.id.toLowerCase()] ?? null : null);
export const stars = (p: Popularity): string => (p.rating_tenths / 10).toFixed(1);
export const people = (n: number, one: string, many: string): string => `${n.toLocaleString('en-US')} ${n === 1 ? one : many}`;
export type Filters = { query: string; category: string; installedOnly: boolean; sort: Sort; source: string };

/** The marketplace sources, in the order they are offered, with the words people see. */
export const SOURCE_LABELS: Record<string, string> = { 'openfpga-library': 'openFPGA Library', 'tau-alpha': 'Tau Alpha', 'gamebub-directory': 'Game Bub Directory' };
export const sourceLabel = (id: string): string => SOURCE_LABELS[id] ?? id;
/** The sources that have at least one core in the list. */
/** The sources a core is listed by (every listing, else its own source). */
export const listedBy = (c: CatalogCore): string[] => (c.listings?.length ? [...new Set(c.listings.map((l) => l.source))] : [c.source]);
export const sourcesOf = (cores: CatalogCore[]): string[] => Object.keys(SOURCE_LABELS).filter((s) => cores.some((c) => listedBy(c).includes(s))).concat([...new Set(cores.flatMap(listedBy))].filter((s) => s && !(s in SOURCE_LABELS)));

/** Every word of the query must appear in the id, name, author, manufacturer or category (same rule as the engine's `Catalog::search`). */
export function matches(core: CatalogCore, f: Filters): boolean {
  const hay = `${core.id} ${core.name} ${core.author} ${core.manufacturer} ${core.category} ${core.channel}`.toLowerCase();
  return f.query.toLowerCase().split(/\s+/).filter(Boolean).every((w) => hay.includes(w))
    && (!f.category || core.category.toLowerCase() === f.category.toLowerCase())
    && (!f.source || listedBy(core).includes(f.source));
}

export function filterCores(cores: CatalogCore[], f: Filters, installed: Set<string>, popularity: PopularityMap = {}): CatalogCore[] {
  const out = cores.filter((c) => matches(c, f) && (!f.installedOnly || installed.has(c.id.toLowerCase())));
  if (f.sort === 'name') return out.sort((a, b) => a.name.localeCompare(b.name));
  // Unknown counts as 0, so those cores come last, newest first. `rank` already weighs the average by the number of votes.
  const figure = (c: CatalogCore) => (f.sort === 'newest' ? 0 : popularityOf(c, popularity)?.[f.sort === 'played' ? 'players' : 'rank'] ?? 0);
  return out.sort((a, b) => figure(b) - figure(a) || b.release_date.localeCompare(a.release_date) || a.name.localeCompare(b.name));
}

/** Cards per category among the other filters (the category itself is ignored so every chip shows what choosing it would give). */
export function categoryCounts(cores: CatalogCore[], f: Filters, installed: Set<string>): { all: number; byCategory: [string, number][] } {
  const rest = filterCores(cores, { ...f, category: '' }, installed);
  const map = new Map<string, number>();
  for (const c of rest) if (c.category) map.set(c.category, (map.get(c.category) ?? 0) + 1);
  return { all: rest.length, byCategory: [...map.entries()].sort((a, b) => a[0].localeCompare(b[0])) };
}

export const categories = (cores: CatalogCore[]): string[] => [...new Set(cores.map((c) => c.category).filter(Boolean))].sort();

/** The status chip text for an installed core, or null when nothing is worth saying. Colour is never the only signal. */
export function statusLabel(s: CoreStatusKind | undefined): string | null {
  if (!s) return null;
  if (typeof s === 'object') return 'Replaces an older core';
  return ({ UpToDate: 'Installed', UpdateAvailable: 'Update available', NewerThanCatalog: 'Installed (newer)', Unknown: 'Installed', NotInCatalog: null, Excluded: null } as const)[s];
}

export function statusMap(rows: CoreStatus[]): Map<string, CoreStatus> {
  return new Map(rows.map((r) => [r.id.toLowerCase(), r]));
}

/** What the user is told about where the list came from; null when it is fresh enough to say nothing. */
export function sourceNote(source: MarketSource, fetched: number, now = Date.now() / 1000): string | null {
  const ago = (secs: number) => (secs < 90 ? 'just now' : secs < 5400 ? `${Math.round(secs / 60)} min ago` : secs < 172800 ? `${Math.round(secs / 3600)} h ago` : `${Math.round(secs / 86400)} days ago`);
  const age = ago(Math.max(0, now - fetched));
  if (typeof source === 'object') return `Showing the saved list from ${age}. ${source.Offline}`;
  return `Updated ${age}`;
}

export const size = (bytes: number) => (bytes < 1024 ? `${bytes} B` : bytes < 1048576 ? `${(bytes / 1024).toFixed(0)} KB` : bytes < 1073741824 ? `${(bytes / 1048576).toFixed(1)} MB` : `${(bytes / 1073741824).toFixed(2)} GB`);
