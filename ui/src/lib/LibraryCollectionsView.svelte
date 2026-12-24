<script lang="ts">
  import { Badge, Button, EmptyState, Icon, Input, Modal, Select } from '@ui';
  import type {
    CardBindingRecord,
    CollectionKind,
    LibraryCollectionRecord,
    LibrarySourceConfig,
    SmartRule,
    SmartRuleField,
    SmartRuleMatch,
    SmartRuleOp,
    SyncPatchRecipe,
    VaultItemRecord,
  } from './generated';
  import type { IconName } from './icons/phosphor';
  import type { ModMetadataRecord } from './tau-api';
  import type { GameGroup } from './gameVariants';
  import { collectionItemKeyForGroup, evaluateCollectionGroups } from './collectionsEval';
  import { ALL_CATALOG_PLATFORMS, resolvePlatformMeta } from './platformCatalog';
  import { GAME_STATUS_OPTIONS, gameStatusKey, gameStatusMap } from './gameStatusStore';
  import GameStatusMenu from './GameStatusMenu.svelte';
  import LibrarySendModal from './LibrarySendModal.svelte';
  import AddToCardModal from './AddToCardModal.svelte';
  import { vaultCollectionDelete, vaultCollectionSetMembers, vaultCollectionUpsert } from './tau-api';
  import { errorMessage } from './backend';

  export let collections: LibraryCollectionRecord[] = [];
  export let groups: GameGroup[] = [];
  export let vaultByKey: Map<string, VaultItemRecord> = new Map();
  export let modItems: VaultItemRecord[] = [];
  export let modMetaByKey: Map<string, ModMetadataRecord> = new Map();
  export let syncRecipes: SyncPatchRecipe[] = [];
  export let sources: LibrarySourceConfig[] = [];
  export let bindings: CardBindingRecord[] = [];
  export let onOpenGame: (platformId: string, groupKey: string) => void = () => {};
  export let onChanged: () => Promise<void> | void = async () => {};
  export let onNotice: (msg: string) => void = () => {};

  const ICON_CHOICES = [
    { id: 'star', label: 'Star' },
    { id: 'game-controller', label: 'Controller' },
    { id: 'stack', label: 'Mods stack' },
    { id: 'trophy', label: 'Trophy' },
    { id: 'sparkle', label: 'Sparkle' },
    { id: 'folder', label: 'Folder' },
    { id: 'clock', label: 'Clock' },
    { id: 'flag-checkered', label: 'Flag' },
  ] as const;

  const FIELD_OPTIONS: { id: SmartRuleField; label: string; kind: 'text' | 'bool' | 'number' | 'select' }[] = [
    { id: 'platform', label: 'Platform', kind: 'select' },
    { id: 'title', label: 'Title', kind: 'text' },
    { id: 'region', label: 'Region', kind: 'text' },
    { id: 'status', label: 'Play Status', kind: 'select' },
    { id: 'has_mods', label: 'Has linked mods', kind: 'bool' },
    { id: 'has_patch_on_sync', label: 'Patched when sent', kind: 'bool' },
    { id: 'dat_verified', label: 'Official title confirmed', kind: 'bool' },
    { id: 'has_internal_id', label: 'Has a game code', kind: 'bool' },
    { id: 'mod_category', label: 'Mod category', kind: 'text' },
    { id: 'tag', label: 'Mod tag', kind: 'text' },
    { id: 'size_mb', label: 'Size (MB)', kind: 'number' },
  ];

  const OP_OPTIONS: Record<'text' | 'bool' | 'number' | 'select', { id: SmartRuleOp; label: string }[]> = {
    text: [
      { id: 'contains', label: 'contains' },
      { id: 'not_contains', label: 'does not contain' },
      { id: 'equals', label: 'equals' },
      { id: 'not_equals', label: 'does not equal' },
    ],
    select: [
      { id: 'equals', label: 'is' },
      { id: 'not_equals', label: 'is not' },
    ],
    bool: [
      { id: 'is_true', label: 'is true' },
      { id: 'is_false', label: 'is false' },
    ],
    number: [
      { id: 'greater_than', label: 'greater than' },
      { id: 'less_than', label: 'less than' },
      { id: 'equals', label: 'equals' },
    ],
  };

  let activeId = '';
  let sendOpen = false;
  let belongs: LibraryCollectionRecord | null = null;
  let sendGroups: GameGroup[] = [];
  let deleteConfirmId = '';
  let busy = false;

  // Create / Edit Modal state
  let modalOpen = false;
  let editId = '';
  let formName = '';
  let formDesc = '';
  let formIcon = 'star';
  let formKind: CollectionKind = 'smart';
  let formMatchMode: SmartRuleMatch = 'all';
  let formRules: SmartRule[] = [];
  let formItemKeys: string[] = [];

  $: evalCtx = {
    vaultByKey,
    modItems,
    modMetaByKey,
    syncRecipes,
    statusMap: $gameStatusMap,
  };

  $: evaluatedMap = new Map<string, GameGroup[]>(
    collections.map((col) => [col.id, evaluateCollectionGroups(col, groups, evalCtx)]),
  );

  $: smartCollections = collections.filter((c) => c.kind === 'smart');
  $: manualCollections = collections.filter((c) => c.kind === 'manual');
  $: activeCollection = activeId ? (collections.find((c) => c.id === activeId) ?? null) : null;
  $: activeGroups = activeCollection ? (evaluatedMap.get(activeCollection.id) ?? []) : [];

  $: previewMatchCount = formKind === 'smart'
    ? evaluateCollectionGroups(
        {
          id: editId || 'preview',
          name: formName || 'Preview',
          description: null,
          icon: formIcon,
          kind: 'smart',
          is_builtin: false,
          match_mode: formMatchMode,
          rules: formRules,
          item_keys: [],
          created_at_unix: 0,
          updated_at_unix: 0,
        },
        groups,
        evalCtx,
      ).length
    : formItemKeys.length;

  function fmtBytes(bytes: number): string {
    if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
    if (bytes >= 1e6) return `${(bytes / 1e6).toFixed(1)} MB`;
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }

  function fieldKind(field: SmartRuleField): 'text' | 'bool' | 'number' | 'select' {
    return FIELD_OPTIONS.find((f) => f.id === field)?.kind ?? 'text';
  }

  function defaultRuleFor(field: SmartRuleField): SmartRule {
    if (field === 'platform') return { field, op: 'equals', value: 'snes' };
    if (field === 'status') return { field, op: 'equals', value: 'now_playing' };
    if (field === 'has_mods' || field === 'has_patch_on_sync' || field === 'dat_verified' || field === 'has_internal_id') {
      return { field, op: 'is_true', value: '' };
    }
    if (field === 'size_mb') return { field, op: 'greater_than', value: '4' };
    return { field, op: 'contains', value: '' };
  }

  function openNewModal(kind: CollectionKind) {
    editId = '';
    formName = '';
    formDesc = '';
    formIcon = kind === 'smart' ? 'sparkle' : 'star';
    formKind = kind;
    formMatchMode = 'all';
    formRules = kind === 'smart' ? [defaultRuleFor('platform')] : [];
    formItemKeys = [];
    modalOpen = true;
  }

  function openEditModal(col: LibraryCollectionRecord) {
    editId = col.id;
    formName = col.name;
    formDesc = col.description ?? '';
    formIcon = col.icon ?? 'star';
    formKind = col.kind;
    formMatchMode = col.match_mode;
    formRules = col.rules.map((r) => ({ ...r }));
    formItemKeys = [...col.item_keys];
    modalOpen = true;
  }

  function duplicateAsManual(col: LibraryCollectionRecord) {
    const matched = evaluatedMap.get(col.id) ?? [];
    editId = '';
    formName = `${col.name} (Snapshot)`;
    formDesc = col.description ?? `Snapshot of ${col.name}`;
    formIcon = col.icon ?? 'star';
    formKind = 'manual';
    formMatchMode = 'all';
    formRules = [];
    formItemKeys = matched.map(collectionItemKeyForGroup);
    modalOpen = true;
  }

  function updateRuleField(idx: number, nextField: SmartRuleField) {
    const fresh = defaultRuleFor(nextField);
    formRules = formRules.map((r, i) => (i === idx ? fresh : r));
  }

  function removeRule(idx: number) {
    formRules = formRules.filter((_, i) => i !== idx);
  }

  async function saveModal() {
    if (!formName.trim()) {
      onNotice('Enter a collection name.');
      return;
    }
    busy = true;
    try {
      const saved = await vaultCollectionUpsert({
        id: editId,
        name: formName.trim(),
        description: formDesc.trim() || null,
        icon: formIcon,
        kind: formKind,
        is_builtin: editId.startsWith('builtin-'),
        match_mode: formMatchMode,
        rules: formKind === 'smart' ? formRules : [],
        item_keys: formKind === 'manual' ? formItemKeys : [],
        created_at_unix: 0,
        updated_at_unix: 0,
      });
      modalOpen = false;
      activeId = saved.id;
      await onChanged();
      onNotice(`Saved collection "${saved.name}".`);
    } catch (err) {
      onNotice(`Could not save collection: ${errorMessage(err)}`);
    } finally {
      busy = false;
    }
  }

  async function removeCollection(id: string) {
    busy = true;
    try {
      await vaultCollectionDelete(id);
      deleteConfirmId = '';
      if (activeId === id) activeId = '';
      await onChanged();
      onNotice('Collection deleted.');
    } catch (err) {
      onNotice(`Could not delete collection: ${errorMessage(err)}`);
    } finally {
      busy = false;
    }
  }

  async function removeMember(col: LibraryCollectionRecord, g: GameGroup) {
    const k = collectionItemKeyForGroup(g);
    const next = col.item_keys.filter((x) => x !== k);
    busy = true;
    try {
      await vaultCollectionSetMembers(col.id, next);
      await onChanged();
    } catch (err) {
      onNotice(`Could not update collection: ${errorMessage(err)}`);
    } finally {
      busy = false;
    }
  }

  function openSendFor(targetGroups: GameGroup[]) {
    if (!targetGroups.length) return;
    sendGroups = targetGroups;
    sendOpen = true;
  }

  function modCountForGroup(g: GameGroup): number {
    const rels = new Set(g.variants.map((v) => v.relPath));
    return (
      modItems.filter((m) => m.parent_rel_path && rels.has(`${m.source_id}:${m.parent_rel_path}`)).length +
      syncRecipes.filter((r) => rels.has(`${r.source_id}:${r.base_rel_path}`)).length
    );
  }
</script>

<div class="lcv" data-testid="library-collections-view">
  {#if activeCollection}
    {@const totalBytes = activeGroups.reduce((sum, g) => sum + g.totalBytes, 0)}
    <header class="lcv-detail-head">
      <div class="lcv-crumbs">
        <Button variant="ghost" size="xs" on:click={() => (activeId = '')}>
          <Icon name="caret-left" size={13} />
          Collections
        </Button>
        <div class="lcv-title-row">
          <div class="lcv-icon-box"><Icon name={activeCollection.icon || 'star'} size={20} /></div>
          <div>
            <h2>{activeCollection.name}</h2>
            {#if activeCollection.description}
              <p class="lcv-sub">{activeCollection.description}</p>
            {/if}
          </div>
          <Badge tone={activeCollection.kind === 'smart' ? 'info' : 'accent'} size="sm">
            {activeCollection.kind === 'smart' ? 'Smart' : 'Manual'}
          </Badge>
          <Badge tone="neutral" size="sm">
            {activeGroups.length} {activeGroups.length === 1 ? 'game' : 'games'} · {fmtBytes(totalBytes)}
          </Badge>
        </div>
      </div>

      <div class="lcv-actions">
        <Button
          variant="primary"
          size="sm"
          disabled={activeGroups.length === 0}
          on:click={() => openSendFor(activeGroups)}
        >
          <Icon name="sd-card" size={14} />
          Send collection to card
        </Button>
        <Button variant="secondary" size="sm" on:click={() => (belongs = activeCollection)}>Add to a card…</Button>
        {#if activeCollection.kind === 'smart'}
          <Button variant="secondary" size="sm" on:click={() => activeCollection && duplicateAsManual(activeCollection)}>
            <Icon name="stack" size={14} />
            Duplicate as manual
          </Button>
        {/if}
        {#if !activeCollection.is_builtin}
          <Button variant="secondary" size="sm" on:click={() => activeCollection && openEditModal(activeCollection)}>
            <Icon name="pencil-simple" size={14} />
            Edit
          </Button>
          {#if deleteConfirmId === activeCollection.id}
            <Button variant="danger" size="sm" disabled={busy} on:click={() => activeCollection && removeCollection(activeCollection.id)}>
              Confirm delete
            </Button>
            <Button variant="ghost" size="sm" on:click={() => (deleteConfirmId = '')}>Cancel</Button>
          {:else}
            <Button variant="ghost" size="sm" on:click={() => activeCollection && (deleteConfirmId = activeCollection.id)}>
              <Icon name="trash" size={14} />
              Delete
            </Button>
          {/if}
        {/if}
      </div>
    </header>

    {#if activeCollection.kind === 'smart' && activeCollection.rules.length > 0}
      <div class="lcv-rules-bar">
        <span class="lcv-rules-label">
          Match {activeCollection.match_mode === 'all' ? 'ALL' : 'ANY'}:
        </span>
        {#each activeCollection.rules as r}
          <Badge tone="neutral" size="sm">
            {r.field.replace(/_/g, ' ')} {r.op.replace(/_/g, ' ')}{r.value ? ` "${r.value}"` : ''}
          </Badge>
        {/each}
      </div>
    {/if}

    {#if activeGroups.length === 0}
      <EmptyState
        icon={(activeCollection.icon || 'star') as IconName}
        title="No matching games yet"
        description={activeCollection.kind === 'smart'
          ? 'No indexed ROMs currently satisfy all rules in this smart collection.'
          : 'Open any game in your Library and click "Collections" to add it here.'}
      />
    {:else}
      <ul class="lcv-games" aria-label="Games in collection">
        {#each activeGroups as g (`${g.platformId}:${g.key}`)}
          {@const mods = modCountForGroup(g)}
          <li class="lcv-game-row">
            <button
              type="button"
              class="lcv-game-btn"
              on:click={() => onOpenGame(g.platformId, g.key)}
            >
              <Badge tone="accent" size="sm">{resolvePlatformMeta(g.platformId).shortName}</Badge>
              <span class="lcv-game-title">{g.title}</span>
              {#if mods > 0}
                <Badge tone="info" size="sm">{mods} {mods === 1 ? 'mod' : 'mods'}</Badge>
              {/if}
              <small class="mono">{fmtBytes(g.totalBytes)}</small>
            </button>
            <div class="lcv-game-ctrls">
              <GameStatusMenu statusKey={gameStatusKey(g.platformId, g.key)} compact />
              {#if activeCollection.kind === 'manual'}
                <Button
                  variant="ghost"
                  size="xs"
                  title="Remove from collection"
                  on:click={() => activeCollection && removeMember(activeCollection, g)}
                >
                  <Icon name="x" size={12} />
                </Button>
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  {:else}
    <div class="lcv-head">
      <div>
        <h2>Collections &amp; Smart Views</h2>
        <p class="lcv-sub">Curated playlists synced to your game status, mods, verification, or custom rule filters.</p>
      </div>
      <div class="lcv-actions">
        <Button variant="secondary" size="sm" on:click={() => openNewModal('manual')}>
          <Icon name="plus" size={14} />
          New collection
        </Button>
        <Button variant="primary" size="sm" on:click={() => openNewModal('smart')}>
          <Icon name="sparkle" size={14} />
          New smart collection
        </Button>
      </div>
    </div>

    <section class="lcv-section">
      <h3>Smart collections</h3>
      <div class="lcv-grid">
        {#each smartCollections as col (col.id)}
          {@const matched = evaluatedMap.get(col.id) ?? []}
          {@const totalBytes = matched.reduce((s, g) => s + g.totalBytes, 0)}
          <button
            type="button"
            class="lcv-card"
            data-testid={`collection-card-${col.id}`}
            on:click={() => (activeId = col.id)}
          >
            <div class="lcv-card-top">
              <div class="lcv-icon-box"><Icon name={col.icon || 'sparkle'} size={18} /></div>
              <Badge tone="info" size="sm">{matched.length}</Badge>
            </div>
            <strong>{col.name}</strong>
            <small>{col.description || `${col.rules.length} live rules`}</small>
            <span class="lcv-card-meta mono">
              {col.is_builtin ? 'Built-in' : `${col.rules.length} rules`} · {fmtBytes(totalBytes)}
            </span>
          </button>
        {/each}
      </div>
    </section>

    <section class="lcv-section">
      <h3>My manual collections</h3>
      {#if manualCollections.length === 0}
        <EmptyState
          icon="star"
          title="No manual collections yet"
          description="Create a manual collection for travel picks, Flashcart sets, or curations across platforms."
        >
          <Button variant="primary" size="sm" on:click={() => openNewModal('manual')}>
            <Icon name="plus" size={14} />
            Create manual collection
          </Button>
        </EmptyState>
      {:else}
        <div class="lcv-grid">
          {#each manualCollections as col (col.id)}
            {@const matched = evaluatedMap.get(col.id) ?? []}
            {@const totalBytes = matched.reduce((s, g) => s + g.totalBytes, 0)}
            <button
              type="button"
              class="lcv-card"
              data-testid={`collection-card-${col.id}`}
              on:click={() => (activeId = col.id)}
            >
              <div class="lcv-card-top">
                <div class="lcv-icon-box"><Icon name={col.icon || 'star'} size={18} /></div>
                <Badge tone="accent" size="sm">{matched.length}</Badge>
              </div>
              <strong>{col.name}</strong>
              <small>{col.description || 'Manual curated game list'}</small>
              <span class="lcv-card-meta mono">
                {matched.length} {matched.length === 1 ? 'game' : 'games'} · {fmtBytes(totalBytes)}
              </span>
            </button>
          {/each}
        </div>
      {/if}
    </section>
  {/if}
</div>

{#if modalOpen}
  <Modal
    eyebrow={formKind === 'smart' ? 'SMART COLLECTION' : 'MANUAL COLLECTION'}
    title={editId ? `Edit "${formName || 'Collection'}"` : formKind === 'smart' ? 'Create smart collection' : 'Create manual collection'}
    size="lg"
    {busy}
    closeLabel="Cancel"
    on:close={() => (modalOpen = false)}
  >
    <div class="lcv-form">
      <div class="lcv-form-row">
        <label class="lcv-field">
          <span>Name</span>
          <Input type="text" placeholder="e.g. SNES Translations" bind:value={formName} />
        </label>
        <label class="lcv-field">
          <span>Icon</span>
          <Select ariaLabel="Collection icon" bind:value={formIcon}>
            {#each ICON_CHOICES as ic}
              <option value={ic.id}>{ic.label}</option>
            {/each}
          </Select>
        </label>
      </div>

      <label class="lcv-field">
        <span>Description (optional)</span>
        <Input type="text" placeholder="What belongs in this collection?" bind:value={formDesc} />
      </label>

      {#if !editId}
        <div class="lcv-kind-row">
          <span>Collection type</span>
          <div class="lcv-seg">
            <button type="button" class:active={formKind === 'smart'} on:click={() => {
              formKind = 'smart';
              if (!formRules.length) formRules = [defaultRuleFor('platform')];
            }}>Smart rules</button>
            <button type="button" class:active={formKind === 'manual'} on:click={() => (formKind = 'manual')}>Manual list</button>
          </div>
        </div>
      {/if}

      {#if formKind === 'smart'}
        <div class="lcv-rule-head">
          <label class="lcv-inline">
            <span>Match</span>
            <Select ariaLabel="Match mode" bind:value={formMatchMode}>
              <option value="all">ALL rules (AND)</option>
              <option value="any">ANY rule (OR)</option>
            </Select>
          </label>
          <Badge tone="info" size="sm">Matches {previewMatchCount} {previewMatchCount === 1 ? 'game' : 'games'} right now</Badge>
        </div>

        <ul class="lcv-rule-list">
          {#each formRules as rule, idx (idx)}
            {@const fk = fieldKind(rule.field)}
            <li class="lcv-rule-row">
              <Select
                ariaLabel={`Rule ${idx + 1} field`}
                value={rule.field}
                on:change={(e) => updateRuleField(idx, e.currentTarget.value as SmartRuleField)}
              >
                {#each FIELD_OPTIONS as f}
                  <option value={f.id}>{f.label}</option>
                {/each}
              </Select>
              <Select ariaLabel={`Rule ${idx + 1} operator`} bind:value={rule.op}>
                {#each OP_OPTIONS[fk] as op}
                  <option value={op.id}>{op.label}</option>
                {/each}
              </Select>
              {#if fk === 'select' && rule.field === 'platform'}
                <Select ariaLabel={`Rule ${idx + 1} platform`} bind:value={rule.value}>
                  {#each ALL_CATALOG_PLATFORMS as p (p.id)}
                    <option value={p.id}>{p.name} ({p.shortName})</option>
                  {/each}
                </Select>
              {:else if fk === 'select' && rule.field === 'status'}
                <Select ariaLabel={`Rule ${idx + 1} status`} bind:value={rule.value}>
                  {#each GAME_STATUS_OPTIONS as st (st.id)}
                    <option value={st.id}>{st.label}</option>
                  {/each}
                </Select>
              {:else if fk === 'bool'}
                <span class="lcv-bool-hint">Auto-evaluated</span>
              {:else}
                <Input
                  type={fk === 'number' ? 'number' : 'text'}
                  placeholder={fk === 'number' ? 'MB' : 'Value…'}
                  bind:value={rule.value}
                />
              {/if}
              <Button variant="ghost" size="xs" on:click={() => removeRule(idx)}>
                <Icon name="x" size={12} />
              </Button>
            </li>
          {/each}
        </ul>
        <div>
          <Button variant="secondary" size="sm" on:click={() => (formRules = [...formRules, defaultRuleFor('title')])}>
            <Icon name="plus" size={13} />
            Add rule
          </Button>
        </div>
      {/if}
    </div>

    <svelte:fragment slot="footer">
      <Button variant="primary" size="md" disabled={busy || !formName.trim()} on:click={saveModal}>
        {busy ? 'Saving…' : editId ? 'Save changes' : 'Create collection'}
      </Button>
    </svelte:fragment>
  </Modal>
{/if}

{#if belongs}
  <AddToCardModal entries={[{ kind: 'collection', key: belongs.id, title: belongs.name, versions: 'best' }]} onClose={() => (belongs = null)} />
{/if}
{#if sendOpen}
  <LibrarySendModal
    groups={sendGroups}
    {vaultByKey}
    {sources}
    {bindings}
    {syncRecipes}
    onClose={() => (sendOpen = false)}
    onSent={(msg) => onNotice(msg)}
  />
{/if}

<style>
  .lcv { display: flex; flex-direction: column; gap: 18px; }
  .lcv-head, .lcv-detail-head { display: flex; justify-content: space-between; align-items: flex-start; gap: 14px; flex-wrap: wrap; }
  .lcv-head h2, .lcv-title-row h2 { margin: 0; font-size: 19px; }
  .lcv-sub { margin: 3px 0 0; font-size: 12.5px; color: var(--text-muted); }
  .lcv-actions { display: flex; gap: 8px; flex-wrap: wrap; align-items: center; }
  .lcv-crumbs { display: flex; flex-direction: column; gap: 8px; align-items: flex-start; }
  .lcv-title-row { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .lcv-icon-box {
    width: 34px; height: 34px; border-radius: 9px; display: grid; place-items: center;
    background: var(--accent-soft-bg); color: var(--accent-soft-text); border: 1px solid var(--accent-soft-border);
  }
  .lcv-section { display: flex; flex-direction: column; gap: 10px; }
  .lcv-section h3 { margin: 0; font-size: 13px; text-transform: uppercase; letter-spacing: 0.04em; color: var(--text-muted); }
  .lcv-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 12px; }
  .lcv-card {
    text-align: left; display: flex; flex-direction: column; gap: 6px; padding: 14px;
    border-radius: 12px; border: 1px solid var(--border); background: var(--bg-card);
    color: var(--text); cursor: pointer; transition: border-color 0.14s ease, transform 0.12s ease;
  }
  .lcv-card:hover { border-color: var(--accent); transform: translateY(-1px); }
  .lcv-card-top { display: flex; justify-content: space-between; align-items: center; margin-bottom: 2px; }
  .lcv-card strong { font-size: 14px; }
  .lcv-card small { font-size: 12px; color: var(--text-secondary); line-height: 1.4; }
  .lcv-card-meta { margin-top: auto; padding-top: 6px; font-size: 11.5px; color: var(--text-muted); }

  .lcv-rules-bar { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .lcv-rules-label { font-size: 12px; font-weight: 600; color: var(--text-secondary); }
  .lcv-games { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .lcv-game-row {
    display: flex; align-items: center; gap: 10px; padding: 6px 10px;
    border-radius: 10px; border: 1px solid var(--border); background: var(--bg-card);
  }
  .lcv-game-btn {
    flex: 1; min-width: 0; display: flex; align-items: center; gap: 10px; text-align: left;
    background: none; border: 0; color: var(--text); cursor: pointer; padding: 4px 2px;
  }
  .lcv-game-btn:hover .lcv-game-title { color: var(--accent-soft-text); }
  .lcv-game-title { flex: 1; min-width: 0; font-size: 13.5px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .lcv-game-ctrls { display: flex; align-items: center; gap: 6px; }

  .lcv-form { display: flex; flex-direction: column; gap: 12px; }
  .lcv-form-row { display: grid; grid-template-columns: 1fr 180px; gap: 10px; }
  .lcv-field { display: grid; gap: 4px; font-size: 12px; color: var(--text-secondary); }
  .lcv-kind-row { display: flex; align-items: center; justify-content: space-between; font-size: 12.5px; color: var(--text-secondary); }
  .lcv-seg { display: inline-flex; border: 1px solid var(--border); border-radius: 8px; overflow: hidden; }
  .lcv-seg button { background: var(--bg-input); border: 0; color: var(--text-secondary); padding: 6px 12px; font-size: 12px; cursor: pointer; }
  .lcv-seg button.active { background: var(--accent-soft-bg); color: var(--accent-soft-text); font-weight: 600; }
  .lcv-rule-head { display: flex; justify-content: space-between; align-items: center; gap: 10px; flex-wrap: wrap; }
  .lcv-inline { display: inline-flex; align-items: center; gap: 8px; font-size: 12.5px; color: var(--text-secondary); }
  .lcv-rule-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 8px; }
  .lcv-rule-row { display: grid; grid-template-columns: 160px 140px 1fr auto; gap: 8px; align-items: center; }
  .lcv-bool-hint { font-size: 12px; color: var(--text-muted); padding: 0 8px; }
  .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12px; color: var(--text-muted); }
</style>
