<script lang="ts">
  /**
   * Core plugin adapter rendering the Music Library Workbench for a core.
   */
  import Workbench from './Workbench.svelte';
  import type { CoreExtensionRenderContext } from './coreExtensions';
  import type { Core } from './types';

  export let ctx: CoreExtensionRenderContext | null = null;

  const formatsOf = (c: Core) => (c.library_capable ? 'library' : c.playlist ? 'playlist' : c.audio_formats.join(' + ').toUpperCase());
  // A core page is already about one core; a main-menu page lets the Library change it.
  $: pickable = !!ctx?.chooseCore;
  $: targets = pickable ? (ctx?.host?.audioCores ?? []).map((c) => ({ id: c.id, label: c.shortname || c.id, note: formatsOf(c) })) : [];
  $: otherTargets = pickable ? (ctx?.host?.otherTargets ?? []).map((c) => ({ id: c.id, label: c.shortname || c.id, note: '' })) : [];
</script>

<Workbench
  embedded={true}
  cores={(ctx?.host?.cores ?? []).map((c) => ({
    id: c.id,
    shortname: c.shortname,
    platform: c.platform,
    media_platform: c.media_platform,
    library_capable: c.library_capable,
  }))}
  cardPath={ctx?.card ?? ''}
  cardLabel={ctx?.cardLabel || 'No card open'}
  coreLabel={ctx?.coreLabel ?? ''}
  {targets}
  {otherTargets}
  targetId={ctx?.coreId ?? ''}
  chooseTarget={(id) => ctx?.chooseCore?.(id)}
  mediaRoot={ctx?.mediaRoot ?? ''}
  playlist={ctx?.core?.playlist ?? null}
  revision={ctx?.host?.revision ?? 0}
  refreshedAt={ctx?.host?.refreshedAt ?? ''}
  refresh={() => ctx?.host?.refresh()}
  openSettings={() => ctx?.host?.openSettings('sync')}
  connected={ctx?.host?.connected ?? null}
  ejectedSafely={ctx?.host?.ejectedSafely ?? false}
  openHistory={(id) => ctx?.host?.openHistory(id)}
/>
