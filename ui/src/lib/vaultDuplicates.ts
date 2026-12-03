import type { VaultItemRecord } from './generated';
import { parseVariantFilename } from './gameVariants';
import { normalizePlatformIdForCoreMatch } from './platformCatalog';

export type DuplicateMatchKind = 'exact_hash' | 'internal_id' | 'title_match';

export interface DuplicateGroup {
  id: string;
  kind: DuplicateMatchKind;
  reasonLabel: string;
  platformId: string;
  displayTitle: string;
  items: VaultItemRecord[];
  recommendedKeepKey: string;
  reclaimableBytes: number;
}

export interface DuplicateSummary {
  groups: DuplicateGroup[];
  groupCount: number;
  extraCopyCount: number;
  reclaimableBytes: number;
}

export function vaultItemKey(it: VaultItemRecord): string {
  return `${it.source_id}:${it.rel_path}`;
}

function fileNameOnly(p: string): string {
  return p.split(/[/\\]/).filter(Boolean).pop() ?? p;
}

function keepScore(it: VaultItemRecord): number {
  const name = fileNameOnly(it.rel_path);
  const parsed = parseVariantFilename(name);
  const lowerRel = it.rel_path.toLowerCase();
  const canonPlat = normalizePlatformIdForCoreMatch(it.platform_id);
  let score = 0;

  if (it.dat_verified) score += 120;
  if (parsed.verified) score += 50;
  if (!parsed.isPatched && parsed.patchTags.length === 0) score += 40;
  if (/\[(?:b|o|h)\d*\]|crc error|\bbad\b/i.test(name)) score -= 40;

  if (parsed.regions.includes('USA')) score += 30;
  else if (parsed.regions.includes('World')) score += 25;
  else if (parsed.regions.includes('Europe')) score += 20;
  else if (parsed.regions.includes('Japan')) score += 10;

  if (canonPlat && canonPlat !== 'other' && lowerRel.startsWith(`${canonPlat}/`)) {
    score += 15;
  }

  score -= it.rel_path.length * 0.1;
  return score;
}

function makeGroup(
  id: string,
  kind: DuplicateMatchKind,
  reasonLabel: string,
  bucket: VaultItemRecord[],
): DuplicateGroup {
  const sorted = [...bucket].sort((a, b) => keepScore(b) - keepScore(a));
  const best = sorted[0];
  const parsed = parseVariantFilename(fileNameOnly(best.rel_path));
  const platformId = normalizePlatformIdForCoreMatch(best.platform_id);
  const displayTitle =
    best.canonical_title?.trim() || best.title?.trim() || parsed.baseTitle || fileNameOnly(best.rel_path);

  const reclaimableBytes = sorted.slice(1).reduce((sum, it) => sum + Math.max(0, it.bytes), 0);

  return {
    id,
    kind,
    reasonLabel,
    platformId,
    displayTitle,
    items: sorted,
    recommendedKeepKey: vaultItemKey(best),
    reclaimableBytes,
  };
}

function exactHashKey(it: VaultItemRecord): string | null {
  if (it.normalized_sha256?.trim()) {
    return `nsha:${it.normalized_sha256.trim().toLowerCase()}`;
  }
  if (it.raw_sha256?.trim()) {
    return `rsha:${it.raw_sha256.trim().toLowerCase()}`;
  }
  if (it.normalized_crc32?.trim() && it.bytes > 0) {
    return `ncrc:${it.normalized_crc32.trim().toLowerCase()}:${it.bytes}`;
  }
  if (it.raw_crc32?.trim() && it.bytes > 0) {
    return `rcrc:${it.raw_crc32.trim().toLowerCase()}:${it.bytes}`;
  }
  return null;
}

const KIND_ORDER: Record<DuplicateMatchKind, number> = {
  exact_hash: 0,
  internal_id: 1,
  title_match: 2,
};

export function findVaultDuplicates(items: VaultItemRecord[]): DuplicateSummary {
  const claimed = new Set<string>();
  const groups: DuplicateGroup[] = [];

  // Pass 1: Exact content hashes across the vault
  const byHash = new Map<string, VaultItemRecord[]>();
  for (const it of items) {
    const hKey = exactHashKey(it);
    if (!hKey) continue;
    const list = byHash.get(hKey);
    if (list) list.push(it);
    else byHash.set(hKey, [it]);
  }
  for (const [hKey, bucket] of byHash.entries()) {
    if (bucket.length < 2) continue;
    for (const it of bucket) claimed.add(vaultItemKey(it));
    groups.push(makeGroup(`hash:${hKey}`, 'exact_hash', 'Exact copy', bucket));
  }

  // Pass 2: Same internal ROM ID on the same platform (ignoring intentional mods & distinct discs)
  const byInternalId = new Map<string, VaultItemRecord[]>();
  for (const it of items) {
    const key = vaultItemKey(it);
    if (claimed.has(key) || it.parent_rel_path || !it.internal_id?.trim()) continue;
    const canonPlat = normalizePlatformIdForCoreMatch(it.platform_id);
    if (!canonPlat || canonPlat === 'other') continue;
    const parsed = parseVariantFilename(fileNameOnly(it.rel_path));
    const discKey = (parsed.disc ?? '').trim().toLowerCase();
    const idKey = `${canonPlat}::${it.internal_id.trim().toUpperCase()}::${discKey}`;
    const list = byInternalId.get(idKey);
    if (list) list.push(it);
    else byInternalId.set(idKey, [it]);
  }
  for (const [idKey, bucket] of byInternalId.entries()) {
    if (bucket.length < 2) continue;
    for (const it of bucket) claimed.add(vaultItemKey(it));
    groups.push(makeGroup(`id:${idKey}`, 'internal_id', 'Same ROM ID', bucket));
  }

  // Pass 3a: Same normalized title + platform + exact byte size (works even without hashes)
  const byTitleSize = new Map<string, VaultItemRecord[]>();
  for (const it of items) {
    const key = vaultItemKey(it);
    if (claimed.has(key) || it.parent_rel_path || it.is_recognized === false || it.bytes <= 0) continue;
    const canonPlat = normalizePlatformIdForCoreMatch(it.platform_id);
    if (!canonPlat || canonPlat === 'other') continue;
    const parsed = parseVariantFilename(fileNameOnly(it.rel_path));
    if (parsed.isPatched) continue;
    const rawTitle = (it.canonical_title?.trim() || parsed.baseTitle || '').toLowerCase();
    const titleKey = rawTitle.replace(/[^a-z0-9]+/g, ' ').trim();
    if (!titleKey) continue;
    const discKey = (parsed.disc ?? '').trim().toLowerCase();
    const bucketKey = `${canonPlat}::${titleKey}::${discKey}::${it.bytes}`;
    const list = byTitleSize.get(bucketKey);
    if (list) list.push(it);
    else byTitleSize.set(bucketKey, [it]);
  }
  for (const [tKey, bucket] of byTitleSize.entries()) {
    if (bucket.length < 2) continue;
    for (const it of bucket) claimed.add(vaultItemKey(it));
    groups.push(makeGroup(`tsize:${tKey}`, 'title_match', 'Same title & size', bucket));
  }

  // Pass 3b: Same normalized title + platform + same primary region (unpatched)
  const byTitleRegion = new Map<string, VaultItemRecord[]>();
  for (const it of items) {
    const key = vaultItemKey(it);
    if (claimed.has(key) || it.parent_rel_path || it.is_recognized === false) continue;
    const canonPlat = normalizePlatformIdForCoreMatch(it.platform_id);
    if (!canonPlat || canonPlat === 'other') continue;
    const parsed = parseVariantFilename(fileNameOnly(it.rel_path));
    if (parsed.isPatched || parsed.regions.length === 0) continue;
    const rawTitle = (it.canonical_title?.trim() || parsed.baseTitle || '').toLowerCase();
    const titleKey = rawTitle.replace(/[^a-z0-9]+/g, ' ').trim();
    if (!titleKey) continue;
    const discKey = (parsed.disc ?? '').trim().toLowerCase();
    const regionKey = parsed.regions.join(',').toLowerCase();
    const bucketKey = `${canonPlat}::${titleKey}::${discKey}::${regionKey}`;
    const list = byTitleRegion.get(bucketKey);
    if (list) list.push(it);
    else byTitleRegion.set(bucketKey, [it]);
  }
  for (const [trKey, bucket] of byTitleRegion.entries()) {
    if (bucket.length < 2) continue;
    for (const it of bucket) claimed.add(vaultItemKey(it));
    groups.push(makeGroup(`treg:${trKey}`, 'title_match', 'Same title & region', bucket));
  }

  groups.sort(
    (a, b) =>
      KIND_ORDER[a.kind] - KIND_ORDER[b.kind] ||
      b.reclaimableBytes - a.reclaimableBytes ||
      a.displayTitle.localeCompare(b.displayTitle),
  );

  let extraCopyCount = 0;
  let reclaimableBytes = 0;
  for (const g of groups) {
    extraCopyCount += Math.max(0, g.items.length - 1);
    reclaimableBytes += g.reclaimableBytes;
  }

  return {
    groups,
    groupCount: groups.length,
    extraCopyCount,
    reclaimableBytes,
  };
}
