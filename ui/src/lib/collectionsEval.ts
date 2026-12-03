// Pure TypeScript Smart & Manual Collection evaluator matching crates/tau-engine/src/collections.rs.
import type {
  LibraryCollectionRecord,
  SmartRule,
  SmartRuleOp,
  SyncPatchRecipe,
  VaultItemRecord,
} from './generated';
import type { ModMetadataRecord } from './tau-api';
import type { GameGroup } from './gameVariants';
import { gameStatusKey, type GameStatusId } from './gameStatusStore';

export interface CollectionEvalContext {
  vaultByKey: Map<string, VaultItemRecord>;
  modItems: VaultItemRecord[];
  modMetaByKey: Map<string, ModMetadataRecord>;
  syncRecipes: SyncPatchRecipe[];
  statusMap: Record<string, GameStatusId>;
}

export function collectionItemKeyForGroup(g: GameGroup): string {
  return gameStatusKey(g.platformId, g.key);
}

interface CandidateMeta {
  platformId: string;
  title: string;
  region: string;
  status: string;
  hasMods: boolean;
  datVerified: boolean;
  hasInternalId: boolean;
  hasPatchOnSync: boolean;
  modCategories: string[];
  tags: string[];
  sizeMb: number;
}

function buildCandidate(g: GameGroup, ctx: CollectionEvalContext): CandidateMeta {
  const items = g.variants
    .map((v) => ctx.vaultByKey.get(v.relPath))
    .filter((x): x is VaultItemRecord => !!x);

  const relSet = new Set(items.map((it) => `${it.source_id}:${it.rel_path}`));
  const mods = ctx.modItems.filter(
    (m) => m.parent_rel_path && relSet.has(`${m.source_id}:${m.parent_rel_path}`),
  );
  const recipes = ctx.syncRecipes.filter((r) => relSet.has(`${r.source_id}:${r.base_rel_path}`));

  const modCategories: string[] = [];
  const tags: string[] = [];
  for (const m of mods) {
    if (m.mod_label && !modCategories.includes(m.mod_label)) {
      modCategories.push(m.mod_label);
    }
    const meta = ctx.modMetaByKey.get(`${m.source_id}:${m.rel_path}`);
    if (meta?.category && !modCategories.includes(meta.category)) {
      modCategories.push(meta.category);
    }
    if (meta?.tags) {
      for (const t of meta.tags) {
        if (t && !tags.includes(t)) tags.push(t);
      }
    }
  }
  for (const r of recipes) {
    if (r.mod_label && !modCategories.includes(r.mod_label)) {
      modCategories.push(r.mod_label);
    }
  }

  const primaryItem = ctx.vaultByKey.get(g.primary.relPath);
  const status = ctx.statusMap[collectionItemKeyForGroup(g)] ?? '';
  const regions = [
    ...g.variants.flatMap((v) => v.regions),
    ...items.map((it) => it.region || ''),
  ]
    .filter(Boolean)
    .join(', ');

  return {
    platformId: g.platformId,
    title: primaryItem?.canonical_title || g.title,
    region: regions,
    status,
    hasMods: mods.length > 0,
    datVerified: items.some((it) => it.dat_verified),
    hasInternalId: items.some((it) => !!it.internal_id),
    hasPatchOnSync: recipes.length > 0,
    modCategories,
    tags,
    sizeMb: g.totalBytes / (1024 * 1024),
  };
}

function evalText(actual: string, op: SmartRuleOp, target: string): boolean {
  const a = actual.trim().toLowerCase();
  const t = target.trim().toLowerCase();
  switch (op) {
    case 'equals':
      return a === t;
    case 'not_equals':
      return a !== t;
    case 'contains':
      return t !== '' && a.includes(t);
    case 'not_contains':
      return t === '' || !a.includes(t);
    case 'is_true':
      return a !== '';
    case 'is_false':
      return a === '';
    default:
      return false;
  }
}

function evalList(items: string[], op: SmartRuleOp, target: string): boolean {
  const t = target.trim().toLowerCase();
  switch (op) {
    case 'equals':
      return items.some((s) => s.trim().toLowerCase() === t);
    case 'not_equals':
      return items.every((s) => s.trim().toLowerCase() !== t);
    case 'contains':
      return t !== '' && items.some((s) => s.toLowerCase().includes(t));
    case 'not_contains':
      return t === '' || items.every((s) => !s.toLowerCase().includes(t));
    case 'is_true':
      return items.length > 0;
    case 'is_false':
      return items.length === 0;
    default:
      return false;
  }
}

function evalBool(flag: boolean, op: SmartRuleOp, target: string): boolean {
  const t = target.trim().toLowerCase();
  const want = t === 'true' || t === '1' || t === 'yes';
  switch (op) {
    case 'is_true':
      return flag;
    case 'is_false':
      return !flag;
    case 'equals':
      return flag === want;
    case 'not_equals':
      return flag !== want;
    default:
      return false;
  }
}

function evalRule(rule: SmartRule, c: CandidateMeta): boolean {
  switch (rule.field) {
    case 'platform':
      return evalText(c.platformId, rule.op, rule.value);
    case 'title':
      return evalText(c.title, rule.op, rule.value);
    case 'region':
      return evalText(c.region, rule.op, rule.value);
    case 'status':
      return evalText(c.status, rule.op, rule.value);
    case 'has_mods':
      return evalBool(c.hasMods, rule.op, rule.value);
    case 'dat_verified':
      return evalBool(c.datVerified, rule.op, rule.value);
    case 'has_internal_id':
      return evalBool(c.hasInternalId, rule.op, rule.value);
    case 'has_patch_on_sync':
      return evalBool(c.hasPatchOnSync, rule.op, rule.value);
    case 'mod_category':
      return evalList(c.modCategories, rule.op, rule.value);
    case 'tag':
      return evalList(c.tags, rule.op, rule.value);
    case 'size_mb': {
      const n = Number(rule.value);
      if (!Number.isFinite(n)) return false;
      if (rule.op === 'greater_than') return c.sizeMb > n;
      if (rule.op === 'less_than') return c.sizeMb < n;
      if (rule.op === 'equals') return Math.abs(c.sizeMb - n) < 0.01;
      if (rule.op === 'not_equals') return Math.abs(c.sizeMb - n) >= 0.01;
      return false;
    }
  }
}

export function evaluateCollectionGroups(
  collection: LibraryCollectionRecord,
  groups: GameGroup[],
  ctx: CollectionEvalContext,
): GameGroup[] {
  if (collection.kind === 'manual') {
    const keySet = new Set(collection.item_keys);
    return groups.filter((g) => keySet.has(collectionItemKeyForGroup(g)));
  }
  if (!collection.rules.length) return [];
  return groups.filter((g) => {
    const c = buildCandidate(g, ctx);
    return collection.match_mode === 'any'
      ? collection.rules.some((r) => evalRule(r, c))
      : collection.rules.every((r) => evalRule(r, c));
  });
}
