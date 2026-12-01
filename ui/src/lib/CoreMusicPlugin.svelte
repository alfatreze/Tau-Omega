<script lang="ts">
  /**
   * Core plugin adapter rendering the Music Library Workbench pinned to the currently opened core.
   */
  import Workbench from './Workbench.svelte';
  import type { CoreExtensionRenderContext } from './coreExtensions';

  export let ctx: CoreExtensionRenderContext | null = null;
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
  targets={[]}
  otherTargets={[]}
  targetId={ctx?.coreId ?? ''}
  chooseTarget={() => {}}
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
