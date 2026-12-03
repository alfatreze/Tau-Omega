/** Evaluates the compiled-in plugin manifests (D-033). `generated/corePlugins.json` is written from the Rust registry;
 * this matcher and the Rust one are both tested against `testdata/plugins/match-cases.json`. */
import corePlugins from './generated/corePlugins.json';
import type { DeviceKind, MatchClause, PluginManifest } from './generated';
import type { Core } from './types';

export const PLUGINS = corePlugins as unknown as PluginManifest[];

export type MatchContext = {
  device: DeviceKind;
  coreId: string;
  platformIds: string[];
  core?: Pick<Core, 'id' | 'author' | 'platform' | 'media_platform' | 'library_capable' | 'playlist' | 'audio_formats'> | null;
};

function holds(clause: MatchClause, ctx: MatchContext): boolean {
  const core = ctx.core ?? null;
  const id = ((core ? core.id : ctx.coreId) || '').toLowerCase();
  const same = (a: string | null | undefined, b: string) => (a ?? '').toLowerCase() === b.toLowerCase();
  const listed = (p: string) => ctx.platformIds.some((l) => same(l, p));
  switch (clause.kind) {
    case 'id_word': {
      const word = clause.value.toLowerCase();
      return id === word || [' ', '.', '_'].some((sep) => id.startsWith(word + sep));
    }
    case 'id_prefix':
      return id.startsWith(clause.value.toLowerCase());
    case 'platform':
      return core ? same(core.platform, clause.value) || same(core.media_platform, clause.value) : listed(clause.value);
    case 'listed_platform':
      return listed(clause.value);
    case 'library_capable':
      return !!core?.library_capable;
    case 'author_with_playlist':
      return !!core?.playlist && same(core.author, clause.value);
    case 'plays_audio':
      return !!core?.audio_formats?.length;
  }
}

export function pluginMatches(plugin: PluginManifest, ctx: MatchContext): boolean {
  return plugin.matches.some(
    (rule) => rule.device === ctx.device && rule.any.some((c) => holds(c, ctx)) && !rule.none.some((c) => holds(c, ctx)),
  );
}

/** The plugins that belong to a core. A fallback plugin steps aside where another matching plugin offers one of its sections. */
export function matchingPlugins(ctx: MatchContext): PluginManifest[] {
  const found = PLUGINS.filter((p) => pluginMatches(p, ctx));
  const taken = new Set(found.filter((p) => !p.fallback).flatMap((p) => p.sections.map((s) => s.id)));
  return found.filter((p) => !p.fallback || p.sections.every((s) => !taken.has(s.id)));
}
