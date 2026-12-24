<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  import type {
    BitActionPlan,
    BitChatResponse,
    BitConfig,
    BitCoreOption,
    BitMatchedGame,
    BitMessage,
    BitMissingCore,
    LibraryCollectionRecord,
    SmartRule,
  } from './generated';
  import type { DeviceKind } from './types';
  import {
    bitChat,
    bitOnlineAllow,
    bitOnlineNotice,
    bitConfigGet,
    bitQueueToCard,
    errorMessage,
    vaultCollectionUpsert,
  } from './tau-api';
  import { activeSystem, refreshOfflineReconcile } from './systemStore';
  import { activeVaultEnrich, startVaultEnrich } from './vaultEnrichStore';
  import { activeVaultScan } from './vaultScanStore';
  import {
    activityLabel,
    type BitAvatarActivity,
    type BitAvatarState,
  } from './bitAvatarChoreography';
  import {
    formatRelativeTime,
    loadBitSessions,
    saveBitSessions,
    type BitSessionRecord,
    type BitSessionTurn,
  } from './bitSessionStore';
  import {
    displayGameTitle,
    gameArtCacheKey,
    gameArtMap,
    requestGameArt,
  } from './gameArtStore';
  import { platformDefaultCoverUrl } from './platformCoverArt';
  import {
    normalizePlatformIdForCoreMatch,
    resolvePlatformMeta,
  } from './platformCatalog';
  import { Badge, Button, Icon, Input } from '@ui';
  import BitAvatar3D from './BitAvatar3D.svelte';
  import CoreCompareModal from './CoreCompareModal.svelte';
  import MultiInstall from './MultiInstall.svelte';
  import { showToast } from './toastStore';

  export let open = false;
  export let activeCard = '';
  export let close: () => void = () => {};
  export let openBitSettings: () => void = () => {};
  export let openGameInLibrary: (platformId: string, groupKey: string) => void = () => {};
  export let openLibraryTab: (tab: 'platforms' | 'collections' | 'files') => void = () => {};
  export let openCardsPage: () => void = () => {};
  export let onCoresInstalled: () => Promise<void> | void = async () => {};

  interface TurnItem {
    id: string;
    role: 'user' | 'assistant';
    text: string;
    response?: BitChatResponse;
    selectedGameKeys: Set<string>;
    selectedMissingPlatforms: Set<string>;
    chosenCoreByPlatform: Record<string, string>;
    expandedAlternatives: Set<string>;
    collectionNameDraft?: string;
    actionStatus?: string;
    actionError?: string;
    actionBusy?: boolean;
  }

  const STARTER_PROMPTS = [
    "What's the best GBA core?",
    'Search all Zelda games and add to my Analogue Pocket',
    'What metroidvania games do I have?',
    'Create a Smart Collection for Mario',
    'Run auto-enrichers for missing metadata and art',
    'Inspect Safe Trash Quarantine',
  ];

  let config: BitConfig | null = null;
  let promptInput = '';
  let inputFocused = false;
  let sending = false;
  let turns: TurnItem[] = [];
  let feedEl: HTMLDivElement | null = null;
  let filterByTurn: Record<string, string> = {};
  let pendingPromptActivity: BitAvatarActivity = 'none';
  let transientState: BitAvatarState | null = null;
  let transientActivity: BitAvatarActivity = 'none';
  let transientTimer: ReturnType<typeof setTimeout> | null = null;

  let historyOpen = false;
  let sessions: BitSessionRecord[] = [];
  let currentSessionId = '';
  let currentSessionCreatedAt = 0;

  let installModal: {
    turnId: string;
    card: string;
    device: DeviceKind;
    cores: { id: string; name: string }[];
  } | null = null;
  let compareModal: { coreIds: string[]; platformName: string; turnId: string } | null = null;

  function inferPromptActivity(text: string): BitAvatarActivity {
    const lc = text.toLowerCase();
    if (lc.includes('enrich') || lc.includes('artwork') || lc.includes('metadata')) return 'enriching';
    if (lc.includes('patch') || lc.includes('mod') || lc.includes('hack')) return 'patching';
    if (lc.includes('trash') || lc.includes('quarantine')) return 'quarantine';
    if (lc.includes('compare') || /\bcores?\b/.test(lc)) return 'searching';
    if (
      lc.includes('pocket') ||
      lc.includes('gamebub') ||
      lc.includes('dspico') ||
      lc.includes('add') ||
      lc.includes('sync')
    ) {
      return 'syncing_card';
    }
    return 'searching';
  }

  function flashState(nextState: BitAvatarState, act: BitAvatarActivity = 'none', ms = 1650) {
    if (transientTimer) clearTimeout(transientTimer);
    transientState = nextState;
    transientActivity = act;
    transientTimer = setTimeout(() => {
      transientState = null;
      transientActivity = 'none';
      transientTimer = null;
    }, ms);
  }

  $: anyActionBusy = sending || turns.some((t) => Boolean(t.actionBusy));

  $: avatarState = ((): BitAvatarState => {
    if (transientState) return transientState;
    if (sending || anyActionBusy) return 'thinking';
    if (inputFocused || promptInput.trim().length > 0) return 'listening';
    return 'idle';
  })();

  $: avatarActivity = ((): BitAvatarActivity => {
    if (installModal) return 'installing_core';
    if (transientActivity !== 'none') return transientActivity;
    if (sending) return pendingPromptActivity;
    if ($activeVaultScan.running) return 'scanning';
    if ($activeVaultEnrich.running) return 'enriching';
    const lastPlan = [...turns].reverse().find((t) => t.response?.plan)?.response?.plan;
    if (anyActionBusy && lastPlan?.kind === 'add_to_card') return 'syncing_card';
    if (anyActionBusy && lastPlan?.kind === 'run_enrichers') return 'enriching';
    return 'none';
  })();

  $: activeProfile =
    config?.profiles.find((p) => p.provider === config?.active_provider) ?? null;

  $: targetDeviceLabel = $activeSystem === 'game_bub' ? 'Game Bub' : 'Analogue Pocket';

  function romFileName(game: BitMatchedGame): string {
    const colon = game.group_key.indexOf(':');
    const rel = colon >= 0 ? game.group_key.slice(colon + 1) : game.group_key;
    return (rel.split(/[/\\]/).pop() ?? game.title).trim();
  }

  function artKeyForGame(game: BitMatchedGame): string {
    const pid = normalizePlatformIdForCoreMatch(game.platform_id);
    return gameArtCacheKey(pid, romFileName(game));
  }

  function systemBadgeLabel(game: BitMatchedGame): string {
    const meta = resolvePlatformMeta(normalizePlatformIdForCoreMatch(game.platform_id));
    return meta.shortName || meta.name;
  }

  function queueGameArtForTurns(list: TurnItem[]) {
    for (const t of list) {
      const games = t.response?.plan?.matched_games ?? [];
      for (const g of games) {
        const pid = normalizePlatformIdForCoreMatch(g.platform_id);
        const fname = romFileName(g);
        if (pid && fname) requestGameArt(pid, fname);
      }
    }
  }

  $: if (turns.length > 0) {
    queueGameArtForTurns(turns);
  }

  interface FilterOption {
    id: string;
    label: string;
  }

  function buildFilterOptions(games: BitMatchedGame[]): FilterOption[] {
    const opts: FilterOption[] = [{ id: 'all', label: `All (${games.length})` }];
    const sysSeen = new Map<string, string>();
    let hasMods = false;
    let hasOrig = false;
    for (const g of games) {
      if (g.is_mod) hasMods = true;
      else hasOrig = true;
      const pid = normalizePlatformIdForCoreMatch(g.platform_id);
      if (!sysSeen.has(pid)) sysSeen.set(pid, systemBadgeLabel(g));
    }
    if (sysSeen.size > 1) {
      for (const [pid, label] of sysSeen.entries()) {
        opts.push({ id: `plat:${pid}`, label });
      }
    }
    if (hasMods && hasOrig) {
      opts.push({ id: 'orig', label: 'Originals' });
      opts.push({ id: 'mods', label: 'Mods' });
    }
    return opts;
  }

  function filterGames(games: BitMatchedGame[], activeFilter: string): BitMatchedGame[] {
    if (!activeFilter || activeFilter === 'all') return games;
    if (activeFilter === 'orig') return games.filter((g) => !g.is_mod);
    if (activeFilter === 'mods') return games.filter((g) => g.is_mod);
    if (activeFilter.startsWith('plat:')) {
      const pid = activeFilter.slice(5);
      return games.filter((g) => normalizePlatformIdForCoreMatch(g.platform_id) === pid);
    }
    return games;
  }

  function setTurnFilter(turnId: string, filterId: string) {
    filterByTurn = { ...filterByTurn, [turnId]: filterId };
  }

  function nextFollowUpChips(plan: BitActionPlan | null | undefined): string[] {
    if (!plan) return [];
    const q = plan.query.trim();
    switch (plan.kind) {
      case 'search_only':
        return plan.matched_games.length > 0
          ? ['Run auto-enrichers for missing art', 'Search all Zelda games']
          : ['Run auto-enrichers for missing art', 'Inspect Safe Trash Quarantine'];
      case 'add_to_card':
        return [
          q ? `Create a Smart Collection for ${q}` : 'Create a Smart Collection',
          'Run auto-enrichers for missing art',
        ];
      case 'create_collection':
        return [
          q ? `Add ${q} to my ${targetDeviceLabel}` : `Add to my ${targetDeviceLabel}`,
          'Search all Zelda games',
        ];
      case 'run_enrichers':
        return ['What metroidvania games do I have?', 'Inspect Safe Trash Quarantine'];
      case 'inspect_trash':
        return [
          'Run auto-enrichers for missing art',
          'Search all Zelda games and add to my Analogue Pocket',
        ];
      case 'compare_cores':
        return [
          'Compare SNES cores',
          'Search all Zelda games and add to my Analogue Pocket',
        ];
      default:
        return ['What metroidvania games do I have?', 'Search all Zelda games and add to my Analogue Pocket'];
    }
  }

  function serializeTurns(list: TurnItem[]): BitSessionTurn[] {
    return list.map((t) => ({
      id: t.id,
      role: t.role,
      text: t.text,
      response: t.response,
      selectedGameKeys: [...t.selectedGameKeys],
      selectedMissingPlatforms: [...t.selectedMissingPlatforms],
      chosenCoreByPlatform: { ...t.chosenCoreByPlatform },
      expandedAlternatives: [...t.expandedAlternatives],
      collectionNameDraft: t.collectionNameDraft,
      actionStatus: t.actionStatus,
      actionError: t.actionError,
    }));
  }

  function hydrateTurns(saved: BitSessionTurn[]): TurnItem[] {
    return saved.map((t) => ({
      id: t.id,
      role: t.role,
      text: t.text,
      response: t.response,
      selectedGameKeys: new Set(t.selectedGameKeys ?? []),
      selectedMissingPlatforms: new Set(t.selectedMissingPlatforms ?? []),
      chosenCoreByPlatform: { ...(t.chosenCoreByPlatform ?? {}) },
      expandedAlternatives: new Set(t.expandedAlternatives ?? []),
      collectionNameDraft: t.collectionNameDraft,
      actionStatus: t.actionStatus,
      actionError: t.actionError,
    }));
  }

  async function persistCurrentSession(list: TurnItem[]) {
    if (!list.length) return;
    const now = Date.now();
    const firstUser = list.find((t) => t.role === 'user')?.text ?? 'Bit Request';
    const lastPlanSummary =
      [...list].reverse().find((t) => t.response?.plan?.summary)?.response?.plan?.summary ??
      `${list.length} message(s)`;

    if (!currentSessionId) {
      currentSessionId = `bit-s-${now}-${Math.random().toString(36).slice(2, 6)}`;
      currentSessionCreatedAt = now;
    }

    const record: BitSessionRecord = {
      id: currentSessionId,
      title: firstUser,
      summary: lastPlanSummary,
      createdAt: currentSessionCreatedAt || now,
      updatedAt: now,
      turns: serializeTurns(list),
    };

    const next = [record, ...sessions.filter((s) => s.id !== currentSessionId)].slice(0, 40);
    sessions = next;
    try {
      await saveBitSessions(next);
    } catch {
      // ignore storage errors
    }
  }

  /** A message waiting for the user's yes to use an online service. */
  let waiting: { text: string; service: string; host: string } | null = null;
  let waitingEl: HTMLElement | null = null;
  /** The user chose the built-in assistant for this visit. */
  let answerHere = false;

  async function answerWaiting(online: boolean) {
    if (!waiting) return;
    const { text, host } = waiting;
    if (online) {
      try {
        config = await bitOnlineAllow(host, true);
      } catch (e) {
        showToast(`Could not save that: ${errorMessage(e)}`, 'error');
        return;
      }
    } else {
      answerHere = true;
    }
    waiting = null;
    await sendPrompt(text);
  }

  async function refreshConfigAndHistory() {
    answerHere = false;
    try {
      config = await bitConfigGet();
    } catch {
      // Keep Bit useable offline before settings visit
    }
    sessions = await loadBitSessions();
  }

  $: if (open) {
    void refreshConfigAndHistory();
  }

  async function scrollToBottom() {
    await tick();
    if (feedEl) {
      feedEl.scrollTop = feedEl.scrollHeight;
    }
  }

  function makeInitialTurnState(resp: BitChatResponse): Omit<TurnItem, 'id' | 'role' | 'text'> {
    const plan = resp.plan;
    const selectedGameKeys = new Set<string>();
    const selectedMissingPlatforms = new Set<string>();
    const chosenCoreByPlatform: Record<string, string> = {};

    if (plan) {
      for (const g of plan.matched_games) {
        if (g.selected_by_default && g.supported_on_target) {
          selectedGameKeys.add(g.group_key);
        }
      }
      for (const mc of plan.missing_cores) {
        if (mc.install_selected) {
          selectedMissingPlatforms.add(mc.platform_id);
        }
        chosenCoreByPlatform[mc.platform_id] = mc.recommended.id;
      }
    }

    return {
      response: resp,
      selectedGameKeys,
      selectedMissingPlatforms,
      chosenCoreByPlatform,
      expandedAlternatives: new Set(),
      collectionNameDraft: plan?.collection_draft?.name ?? '',
    };
  }

  async function sendPrompt(overrideText?: string) {
    const text = (overrideText ?? promptInput).trim();
    if (!text || sending || waiting) return;
    if (!answerHere) {
      const ask = await bitOnlineNotice().catch(() => null);
      if (ask) {
        waiting = { text, ...ask };
        if (!overrideText) promptInput = '';
        await tick();
        waitingEl?.focus();
        return;
      }
    }
    if (!overrideText) promptInput = '';
    historyOpen = false;

    const userTurn: TurnItem = {
      id: `u-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      role: 'user',
      text,
      selectedGameKeys: new Set(),
      selectedMissingPlatforms: new Set(),
      chosenCoreByPlatform: {},
      expandedAlternatives: new Set(),
    };
    turns = [...turns, userTurn];
    pendingPromptActivity = inferPromptActivity(text);
    sending = true;
    await scrollToBottom();

    try {
      const history: BitMessage[] = turns.map((t) => ({
        role: t.role,
        content: t.text,
      }));
      const resp = await bitChat({
        history,
        activeCard: activeCard || null,
        activeDevice: $activeSystem === 'game_bub' ? 'gamebub' : 'pocket',
        onThisComputer: answerHere,
      });
      const assistantTurn: TurnItem = {
        id: `a-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        role: 'assistant',
        text: resp.reply,
        ...makeInitialTurnState(resp),
      };
      turns = [...turns, assistantTurn];
      queueGameArtForTurns([assistantTurn]);
      await persistCurrentSession(turns);
      if (
        (resp.plan?.matched_games.length ?? 0) > 0 ||
        resp.plan?.kind === 'inspect_trash' ||
        resp.plan?.kind === 'compare_cores'
      ) {
        flashState('yes', pendingPromptActivity, 1100);
      }
    } catch (e) {
      flashState('no', pendingPromptActivity, 1400);
      turns = [
        ...turns,
        {
          id: `e-${Date.now()}`,
          role: 'assistant',
          text: `Could not process request: ${errorMessage(e)}`,
          selectedGameKeys: new Set(),
          selectedMissingPlatforms: new Set(),
          chosenCoreByPlatform: {},
          expandedAlternatives: new Set(),
        },
      ];
      await persistCurrentSession(turns);
    } finally {
      sending = false;
      await scrollToBottom();
    }
  }

  function updateTurn(turnId: string, updater: (t: TurnItem) => TurnItem, persist = false) {
    turns = turns.map((t) => (t.id === turnId ? updater(t) : t));
    if (persist) void persistCurrentSession(turns);
  }

  function toggleGameSelection(turnId: string, groupKey: string) {
    updateTurn(turnId, (t) => {
      const next = new Set(t.selectedGameKeys);
      if (next.has(groupKey)) next.delete(groupKey);
      else next.add(groupKey);
      return { ...t, selectedGameKeys: next };
    });
  }

  function selectAllSupported(turnId: string, plan: BitActionPlan, select: boolean) {
    updateTurn(turnId, (t) => {
      const next = new Set<string>();
      if (select) {
        for (const g of plan.matched_games) {
          if (g.supported_on_target) next.add(g.group_key);
        }
      }
      return { ...t, selectedGameKeys: next };
    });
  }

  function toggleMissingPlatform(turnId: string, platformId: string) {
    updateTurn(turnId, (t) => {
      const next = new Set(t.selectedMissingPlatforms);
      if (next.has(platformId)) next.delete(platformId);
      else next.add(platformId);
      return { ...t, selectedMissingPlatforms: next };
    });
  }

  function toggleAlternatives(turnId: string, platformId: string) {
    updateTurn(turnId, (t) => {
      const next = new Set(t.expandedAlternatives);
      if (next.has(platformId)) next.delete(platformId);
      else next.add(platformId);
      return { ...t, expandedAlternatives: next };
    });
  }

  function chooseCoreForPlatform(turnId: string, platformId: string, coreId: string) {
    updateTurn(turnId, (t) => {
      const nextMissing = new Set(t.selectedMissingPlatforms);
      nextMissing.add(platformId);
      return {
        ...t,
        selectedMissingPlatforms: nextMissing,
        chosenCoreByPlatform: {
          ...t.chosenCoreByPlatform,
          [platformId]: coreId,
        },
      };
    });
  }

  function allCoreChoices(mc: BitMissingCore): BitCoreOption[] {
    return [mc.recommended, ...mc.alternatives];
  }

  function selectedCoreOption(turn: TurnItem, mc: BitMissingCore): BitCoreOption {
    const chosenId = turn.chosenCoreByPlatform[mc.platform_id] ?? mc.recommended.id;
    return allCoreChoices(mc).find((c) => c.id === chosenId) ?? mc.recommended;
  }

  function deviceKindFromTarget(targetDevice: string | null | undefined): DeviceKind {
    return targetDevice === 'gamebub' ? 'game_bub' : 'analogue_pocket';
  }

  function startMissingCoreInstall(turn: TurnItem, plan: BitActionPlan) {
    if (!plan.target_card_id) return;
    const cores: { id: string; name: string }[] = [];
    for (const mc of plan.missing_cores) {
      if (!turn.selectedMissingPlatforms.has(mc.platform_id)) continue;
      const opt = selectedCoreOption(turn, mc);
      cores.push({ id: opt.id, name: `${opt.name} (${mc.platform_name})` });
    }
    if (!cores.length) return;
    installModal = {
      turnId: turn.id,
      card: plan.target_card_id,
      device: deviceKindFromTarget(plan.target_device),
      cores,
    };
  }

  async function handleCoresInstalled() {
    const finished = installModal;
    installModal = null;
    if (!finished) return;
    const installedIds = new Set(finished.cores.map((c) => c.id));
    updateTurn(
      finished.turnId,
      (t) => {
        const plan = t.response?.plan;
        if (!plan) return t;
        const remainingMissing = plan.missing_cores.filter((mc) => {
          const chosen = selectedCoreOption(t, mc);
          return !installedIds.has(chosen.id);
        });
        const updatedGames = plan.matched_games.map((g) => {
          const wasInstalled = plan.missing_cores.some(
            (mc) =>
              mc.platform_id === g.platform_id &&
              installedIds.has(selectedCoreOption(t, mc).id),
          );
          return wasInstalled ? { ...g, core_installed: true, missing_core_id: null } : g;
        });
        return {
          ...t,
          actionStatus: `Installed ${finished.cores.length} missing core(s) onto your card.`,
          response: t.response
            ? {
                ...t.response,
                plan: {
                  ...plan,
                  missing_cores: remainingMissing,
                  matched_games: updatedGames,
                },
              }
            : undefined,
        };
      },
      true,
    );
    flashState('yes', 'installing_core', 1800);
    await onCoresInstalled();
  }

  async function confirmQueueGames(turn: TurnItem, plan: BitActionPlan) {
    if (!plan.target_card_id || turn.selectedGameKeys.size === 0) return;
    updateTurn(turn.id, (t) => ({ ...t, actionBusy: true, actionError: undefined }));
    try {
      const count = await bitQueueToCard({
        cardKey: plan.target_card_id,
        cardLabel: plan.target_card_label || 'Target Card',
        targetDevice: plan.target_device || 'pocket',
        groupKeys: [...turn.selectedGameKeys],
      });
      await refreshOfflineReconcile(plan.target_card_id);
      updateTurn(
        turn.id,
        (t) => ({
          ...t,
          actionBusy: false,
          actionStatus: `Queued ${count} game(s) to sync to ${plan.target_card_label ?? 'your card'}.`,
        }),
        true,
      );
      flashState('yes', 'syncing_card', 1800);
    } catch (e) {
      updateTurn(
        turn.id,
        (t) => ({
          ...t,
          actionBusy: false,
          actionError: errorMessage(e),
        }),
        true,
      );
      flashState('no', 'syncing_card', 1400);
    }
  }

  async function quickCreateCollection(turn: TurnItem, plan: BitActionPlan) {
    const q = plan.query.trim();
    const label = q ? `${q.charAt(0).toUpperCase() + q.slice(1)} Collection` : 'Bit Selection';
    updateTurn(turn.id, (t) => ({ ...t, actionBusy: true, actionError: undefined }));
    try {
      const now = Math.floor(Date.now() / 1000);
      const rules: SmartRule[] = q ? [{ field: 'title', op: 'contains', value: q }] : [];
      const record: LibraryCollectionRecord = {
        id: `bit-col-${now}`,
        name: label,
        description: `Created from Bit search${q ? ` ("${q}")` : ''}`,
        icon: 'sparkle',
        kind: rules.length > 0 ? 'smart' : 'manual',
        is_builtin: false,
        match_mode: 'all',
        rules,
        item_keys: rules.length > 0 ? [] : [...turn.selectedGameKeys],
        created_at_unix: now,
        updated_at_unix: now,
      };
      await vaultCollectionUpsert(record);
      updateTurn(
        turn.id,
        (t) => ({
          ...t,
          actionBusy: false,
          actionStatus: `Saved collection "${record.name}".`,
        }),
        true,
      );
      flashState('yes', 'none', 1600);
    } catch (e) {
      updateTurn(
        turn.id,
        (t) => ({
          ...t,
          actionBusy: false,
          actionError: errorMessage(e),
        }),
        true,
      );
      flashState('no', 'none', 1400);
    }
  }

  async function confirmSaveCollection(turn: TurnItem, plan: BitActionPlan) {
    const draft = plan.collection_draft;
    if (!draft) return;
    const name = (turn.collectionNameDraft ?? draft.name).trim() || draft.name;
    updateTurn(turn.id, (t) => ({ ...t, actionBusy: true, actionError: undefined }));
    try {
      const now = Math.floor(Date.now() / 1000);
      const rules: SmartRule[] = [];
      if (draft.query.trim()) {
        rules.push({ field: 'title', op: 'contains', value: draft.query.trim() });
      }
      for (const pid of draft.platform_ids) {
        rules.push({ field: 'platform', op: 'equals', value: pid });
      }
      if (draft.include_mods !== null && draft.include_mods !== undefined) {
        rules.push({
          field: 'has_mods',
          op: draft.include_mods ? 'is_true' : 'is_false',
          value: '',
        });
      }
      const record: LibraryCollectionRecord = {
        id: `bit-col-${now}`,
        name,
        description: draft.description,
        icon: 'sparkle',
        kind: draft.smart && rules.length > 0 ? 'smart' : 'manual',
        is_builtin: false,
        match_mode: 'all',
        rules: draft.smart ? rules : [],
        item_keys: draft.smart ? [] : [...turn.selectedGameKeys],
        created_at_unix: now,
        updated_at_unix: now,
      };
      await vaultCollectionUpsert(record);
      updateTurn(
        turn.id,
        (t) => ({
          ...t,
          actionBusy: false,
          actionStatus: `Saved collection "${record.name}".`,
        }),
        true,
      );
      flashState('yes', 'none', 1600);
    } catch (e) {
      updateTurn(
        turn.id,
        (t) => ({
          ...t,
          actionBusy: false,
          actionError: errorMessage(e),
        }),
        true,
      );
      flashState('no', 'none', 1400);
    }
  }

  async function confirmRunEnrichers(turn: TurnItem) {
    updateTurn(turn.id, (t) => ({ ...t, actionBusy: true, actionError: undefined }));
    try {
      await startVaultEnrich({});
      updateTurn(
        turn.id,
        (t) => ({
          ...t,
          actionBusy: false,
          actionStatus: 'Auto-Enrichers finished updating library metadata & artwork.',
        }),
        true,
      );
      flashState('yes', 'enriching', 1800);
    } catch (e) {
      updateTurn(
        turn.id,
        (t) => ({
          ...t,
          actionBusy: false,
          actionError: errorMessage(e),
        }),
        true,
      );
      flashState('no', 'enriching', 1400);
    }
  }

  function startNewRequest() {
    turns = [];
    filterByTurn = {};
    currentSessionId = '';
    currentSessionCreatedAt = 0;
    historyOpen = false;
  }

  async function resumeSession(session: BitSessionRecord) {
    turns = hydrateTurns(session.turns);
    currentSessionId = session.id;
    currentSessionCreatedAt = session.createdAt;
    historyOpen = false;
    queueGameArtForTurns(turns);
    await scrollToBottom();
  }

  async function deleteSession(id: string) {
    sessions = sessions.filter((s) => s.id !== id);
    if (currentSessionId === id) {
      currentSessionId = '';
      currentSessionCreatedAt = 0;
    }
    try {
      await saveBitSessions(sessions);
    } catch {
      // ignore
    }
  }

  onMount(() => {
    void refreshConfigAndHistory();
  });

  onDestroy(() => {
    if (transientTimer) clearTimeout(transientTimer);
  });
</script>

{#if open}
  <button
    type="button"
    class="bit-backdrop"
    aria-label="Close Bit drawer"
    tabindex="-1"
    on:click={close}
  ></button>

  <!-- Using div[role=region] avoids global styles.css rules on aside and header -->
  <div class="bit-drawer" role="region" aria-label="Bit Assistant">
    <div class="bd-head">
      <div class="bd-brand">
        <BitAvatar3D size={76} state={avatarState} activity={avatarActivity} />
        <div class="bd-brand-copy">
          <div class="bd-title-row">
            <h2>Bit</h2>
            {#if activeProfile}
              <Badge tone={config?.active_provider === 'offline' ? 'neutral' : 'accent'} size="sm">
                {config?.active_provider === 'offline'
                  ? 'Offline'
                  : `${activeProfile.label} · ${activeProfile.model}`}
              </Badge>
            {/if}
          </div>
          <p class="bd-sub">
            {#if avatarActivity !== 'none'}
              {activityLabel(avatarActivity)}...
            {:else}
              Pocket & Library Assistant
            {/if}
          </p>
        </div>
      </div>

      <div class="bd-head-actions">
        <Button
          variant={historyOpen ? 'secondary' : 'ghost'}
          size="xs"
          active={historyOpen}
          title="Agent request history"
          ariaLabel="Toggle request history"
          on:click={() => (historyOpen = !historyOpen)}
        >
          <Icon name="clock" size={14} />
          {#if sessions.length > 0}
            <span>{sessions.length}</span>
          {/if}
        </Button>
        {#if turns.length > 0 || historyOpen}
          <Button
            variant="ghost"
            size="xs"
            iconOnly
            title="New request"
            ariaLabel="New request"
            on:click={startNewRequest}
          >
            <Icon name="plus" size={15} />
          </Button>
        {/if}
        <Button
          variant="ghost"
          size="xs"
          iconOnly
          title="Configure Bit AI providers"
          ariaLabel="Configure Bit AI providers"
          on:click={openBitSettings}
        >
          <Icon name="gear" size={15} />
        </Button>
        <Button
          variant="ghost"
          size="xs"
          iconOnly
          title="Close Bit (Esc)"
          ariaLabel="Close Bit"
          on:click={close}
        >
          <Icon name="x" size={16} />
        </Button>
      </div>
    </div>

    <div class="bd-feed" bind:this={feedEl}>
      {#if historyOpen}
        <section class="bd-history" aria-label="Past agent requests">
          <div class="bd-history-head">
            <div>
              <h3>Recent requests</h3>
              <p>Pick up any previous search or workflow right where you left off.</p>
            </div>
            {#if turns.length > 0}
              <Button variant="ghost" size="xs" on:click={() => (historyOpen = false)}>
                Back to chat
              </Button>
            {/if}
          </div>

          {#if sessions.length === 0}
            <p class="bd-history-empty">No saved requests yet. Start asking Bit below.</p>
          {:else}
            <div class="bd-history-list">
              {#each sessions as s (s.id)}
                <div class="bd-history-row" class:current={s.id === currentSessionId}>
                  <button
                    type="button"
                    class="bd-history-open"
                    on:click={() => resumeSession(s)}
                  >
                    <span class="bd-history-title">{s.title}</span>
                    <span class="bd-history-meta">
                      {s.summary} · {formatRelativeTime(s.updatedAt)}
                    </span>
                  </button>
                  <Button
                    variant="ghost"
                    size="xs"
                    iconOnly
                    title="Delete from history"
                    ariaLabel={`Delete "${s.title}"`}
                    on:click={() => deleteSession(s.id)}
                  >
                    <Icon name="trash" size={13} />
                  </Button>
                </div>
              {/each}
            </div>
          {/if}
        </section>
      {:else if turns.length === 0}
        <div class="bd-welcome">
          <div class="bd-hero">
            <button
              type="button"
              class="bd-hero-orb"
              title="Interact with Bit"
              aria-label="Interact with Bit 3D Avatar"
              on:click={() => flashState('yes', 'none', 1300)}
            >
              <BitAvatar3D
                size={188}
                interactive
                state={avatarState}
                activity={avatarActivity}
                label="Bit 3D Assistant"
              />
            </button>
            <h3>Ask Bit to find games or prep your handheld</h3>
            <p>
              Search your vault, inspect missing cores on your card, review alternatives, and confirm changes safely.
            </p>
          </div>

          <div class="bd-starters" role="group" aria-label="Suggested prompts">
            {#each STARTER_PROMPTS as starter}
              <button
                type="button"
                class="bd-starter-chip"
                on:click={() => sendPrompt(starter)}
              >
                <Icon name="caret-right" size={12} />
                <span>{starter}</span>
              </button>
            {/each}
          </div>

          {#if sessions.length > 0}
            <div class="bd-recent-block">
              <div class="bd-recent-head">
                <span>Pick up where you left off</span>
                {#if sessions.length > 4}
                  <Button variant="ghost" size="xs" on:click={() => (historyOpen = true)}>
                    View all ({sessions.length})
                  </Button>
                {/if}
              </div>
              <div class="bd-history-list">
                {#each sessions.slice(0, 4) as s (s.id)}
                  <div class="bd-history-row">
                    <button
                      type="button"
                      class="bd-history-open"
                      on:click={() => resumeSession(s)}
                    >
                      <span class="bd-history-title">{s.title}</span>
                      <span class="bd-history-meta">
                        {s.summary} · {formatRelativeTime(s.updatedAt)}
                      </span>
                    </button>
                  </div>
                {/each}
              </div>
            </div>
          {/if}
        </div>
      {:else}
        {#each turns as turn, idx (turn.id)}
          <div class="bd-turn" class:user={turn.role === 'user'} class:assistant={turn.role === 'assistant'}>
            <div class="bd-bubble">
              <p>{turn.text}</p>
            </div>

            {#if turn.response?.fell_back_offline && turn.response.fallback_reason}
              <div class="bd-fallback">
                <Icon name="info" size={14} />
                <span>
                  Used Offline fallback ({turn.response.fallback_reason}).
                </span>
                <Button variant="ghost" size="xs" on:click={openBitSettings}>Settings</Button>
              </div>
            {/if}

            {#if turn.response?.plan}
              {@const plan = turn.response.plan}

              {#if plan.warnings.length > 0}
                <div class="bd-warnings">
                  {#each plan.warnings as w}
                    <p><Icon name="warning" size={14} /> {w}</p>
                  {/each}
                </div>
              {/if}

              {#if plan.missing_cores.length > 0}
                {@const isComparePlan = plan.kind === 'compare_cores'}
                <section class="bd-card bd-cores-card" aria-label={isComparePlan ? 'Core comparison prompt' : 'Missing cores prompt'}>
                  <div class="bd-card-head">
                    <div>
                      <strong>
                        {isComparePlan
                          ? `${plan.compare_platform_name || 'Core'} comparison`
                          : `Missing cores on ${plan.target_card_label ?? 'card'}`}
                      </strong>
                      <p class="bd-card-sub">
                        {isComparePlan
                          ? 'Best match is ranked first — compare specs side-by-side or pick another core below.'
                          : 'Best match is preselected for each system — review alternatives below before installing.'}
                      </p>
                    </div>
                    <Badge tone={isComparePlan ? 'accent' : 'warn'} size="sm">
                      {isComparePlan
                        ? `${Math.max(plan.compare_core_ids.length, 1 + plan.missing_cores[0].alternatives.length)} core${Math.max(plan.compare_core_ids.length, 1 + plan.missing_cores[0].alternatives.length) === 1 ? '' : 's'}`
                        : `${plan.missing_cores.length} needed`}
                    </Badge>
                  </div>

                  <div class="bd-missing-list">
                    {#each plan.missing_cores as mc (mc.platform_id)}
                      {@const chosen = selectedCoreOption(turn, mc)}
                      {@const expanded = turn.expandedAlternatives.has(mc.platform_id)}
                      <div class="bd-missing-item">
                        <div class="bd-missing-top">
                          {#if plan.target_card_id}
                            <label class="bd-check-label">
                              <input
                                type="checkbox"
                                checked={turn.selectedMissingPlatforms.has(mc.platform_id)}
                                on:change={() => toggleMissingPlatform(turn.id, mc.platform_id)}
                              />
                              <span class="bd-plat-name">{mc.platform_name}</span>
                              {#if mc.affected_game_count > 0}
                                <span class="bd-muted">({mc.affected_game_count} game{mc.affected_game_count === 1 ? '' : 's'})</span>
                              {/if}
                            </label>
                          {:else}
                            <div class="bd-check-label">
                              <span class="bd-plat-name">{mc.platform_name}</span>
                              {#if mc.affected_game_count > 0}
                                <span class="bd-muted">({mc.affected_game_count} in vault)</span>
                              {/if}
                            </div>
                          {/if}
                          {#if mc.alternatives.length > 0}
                            <Button
                              variant="ghost"
                              size="xs"
                              on:click={() => toggleAlternatives(turn.id, mc.platform_id)}
                            >
                              <Icon name={expanded ? 'caret-down' : 'caret-right'} size={12} />
                              {mc.alternatives.length} other core{mc.alternatives.length === 1 ? '' : 's'}
                            </Button>
                          {/if}
                        </div>

                        <div class="bd-chosen-core">
                          <div class="bd-chosen-main">
                            <Badge tone="accent" size="sm">
                              {chosen.id === mc.recommended.id ? 'Best match' : 'Selected'}
                            </Badge>
                            <span class="bd-core-title">{chosen.name}</span>
                            <span class="bd-muted">by {chosen.author} · v{chosen.version}</span>
                          </div>
                          <p class="bd-core-reason">{chosen.reason}</p>
                        </div>

                        {#if expanded && mc.alternatives.length > 0}
                          <div class="bd-alt-list" role="radiogroup" aria-label={`Cores for ${mc.platform_name}`}>
                            {#each allCoreChoices(mc) as opt (opt.id)}
                              <label class="bd-alt-row" class:picked={chosen.id === opt.id}>
                                <input
                                  type="radio"
                                  name={`core-${turn.id}-${mc.platform_id}`}
                                  checked={chosen.id === opt.id}
                                  on:change={() => chooseCoreForPlatform(turn.id, mc.platform_id, opt.id)}
                                />
                                <div class="bd-alt-copy">
                                  <div class="bd-alt-title-row">
                                    <strong>{opt.name}</strong>
                                    <span class="bd-muted">{opt.author} · v{opt.version}</span>
                                    {#if opt.id === mc.recommended.id}
                                      <Badge tone="accent" size="sm">Best</Badge>
                                    {/if}
                                    {#if opt.requires_license}
                                      <Badge tone="warn" size="sm">License required</Badge>
                                    {/if}
                                  </div>
                                  <span class="bd-core-reason">{opt.reason}</span>
                                </div>
                              </label>
                            {/each}
                          </div>
                        {/if}
                      </div>
                    {/each}
                  </div>

                  {#if plan.target_card_id || (plan.compare_core_ids?.length ?? 0) >= 2}
                    <div class="bd-card-actions">
                      {#if (plan.compare_core_ids?.length ?? 0) >= 2}
                        <Button
                          variant={isComparePlan ? 'primary' : 'secondary'}
                          size="sm"
                          on:click={() =>
                            (compareModal = {
                              coreIds: plan.compare_core_ids ?? [],
                              platformName: plan.compare_platform_name ?? '',
                              turnId: turn.id,
                            })}
                        >
                          <Icon name="stack" size={14} />
                          Compare {plan.compare_core_ids.length} cores side-by-side
                        </Button>
                      {/if}
                      {#if plan.target_card_id}
                        <Button
                          variant={isComparePlan ? 'secondary' : 'primary'}
                          size="sm"
                          disabled={turn.selectedMissingPlatforms.size === 0}
                          on:click={() => startMissingCoreInstall(turn, plan)}
                        >
                          <Icon name="package" size={14} />
                          Install {turn.selectedMissingPlatforms.size} selected core{turn.selectedMissingPlatforms.size === 1 ? '' : 's'}
                        </Button>
                      {/if}
                    </div>
                  {/if}
                </section>
              {/if}

              {#if plan.matched_games.length > 0}
                {@const activeFilter = filterByTurn[turn.id] ?? 'all'}
                {@const filterOpts = buildFilterOptions(plan.matched_games)}
                {@const visibleGames = filterGames(plan.matched_games, activeFilter)}
                {@const hasGroupedVariants = plan.matched_games.some((g) => (g.variant_count ?? 1) > 1)}
                <section class="bd-card bd-games-card" aria-label="Matched library games">
                  <div class="bd-card-head-block">
                    <div class="bd-card-head">
                      <div>
                        <strong>{visibleGames.length} matched title{visibleGames.length === 1 ? '' : 's'}</strong>
                        {#if plan.unsupported_platforms.length > 0}
                          <p class="bd-card-sub">
                            Unsupported on {plan.target_device ?? 'target'}: {plan.unsupported_platforms.join(', ')}
                          </p>
                        {:else if hasGroupedVariants}
                          <p class="bd-card-sub">Duplicate dumps grouped by title</p>
                        {/if}
                      </div>
                      {#if plan.kind === 'add_to_card'}
                        <div class="bd-inline-btns">
                          <Button
                            variant="ghost"
                            size="xs"
                            on:click={() => selectAllSupported(turn.id, plan, true)}
                          >
                            All
                          </Button>
                          <Button
                            variant="ghost"
                            size="xs"
                            on:click={() => selectAllSupported(turn.id, plan, false)}
                          >
                            None
                          </Button>
                        </div>
                      {/if}
                    </div>

                    {#if filterOpts.length > 1}
                      <div class="bd-filter-strip" role="group" aria-label="Filter results">
                        {#each filterOpts as opt (opt.id)}
                          <button
                            type="button"
                            class="bd-filter-pill"
                            class:picked={activeFilter === opt.id}
                            on:click={() => setTurnFilter(turn.id, opt.id)}
                          >
                            {opt.label}
                          </button>
                        {/each}
                      </div>
                    {/if}
                  </div>

                  <div class="bd-game-list">
                    {#each visibleGames as g (g.group_key)}
                      {@const art = $gameArtMap[artKeyForGame(g)]}
                      {@const sysLabel = systemBadgeLabel(g)}
                      <div class="bd-game-row" class:unsupported={!g.supported_on_target}>
                        {#if plan.kind === 'add_to_card' || plan.kind === 'create_collection'}
                          <input
                            type="checkbox"
                            disabled={!g.supported_on_target}
                            checked={turn.selectedGameKeys.has(g.group_key)}
                            aria-label={`Select ${g.title}`}
                            on:change={() => toggleGameSelection(turn.id, g.group_key)}
                          />
                        {/if}
                        <button
                          type="button"
                          class="bd-game-link"
                          title={`Open ${g.title} in Library`}
                          on:click={() => {
                            openGameInLibrary(g.platform_id, g.group_key);
                            close();
                          }}
                        >
                          <div class="bd-cover" aria-hidden="true">
                            <img
                              src={art?.data_url ?? platformDefaultCoverUrl(g.platform_id)}
                              alt=""
                              loading="lazy"
                            />
                          </div>
                          <div class="bd-game-info">
                            <span class="bd-game-title">{displayGameTitle(g.title)}</span>
                            <div class="bd-game-meta">
                              <Badge tone="info" size="sm">{sysLabel}</Badge>
                              {#if g.region && g.region !== 'Unknown'}
                                <span class="bd-region">{g.region}</span>
                              {/if}
                              {#if (g.variant_count ?? 1) > 1}
                                <span class="bd-region">· {g.variant_count} dumps</span>
                              {/if}
                              {#if g.is_mod}
                                <Badge tone="neutral" size="sm">Mod</Badge>
                              {/if}
                              {#if plan.kind === 'add_to_card' && !g.supported_on_target}
                                <Badge tone="warn" size="sm">Unsupported</Badge>
                              {:else if plan.kind === 'add_to_card' && !g.core_installed && g.missing_core_id}
                                <Badge tone="warn" size="sm">Core missing</Badge>
                              {/if}
                            </div>
                          </div>
                          <span class="bd-row-chev" aria-hidden="true">
                            <Icon name="caret-right" size={13} />
                          </span>
                        </button>
                      </div>
                    {/each}
                  </div>

                  {#if plan.kind === 'add_to_card' && plan.target_card_id}
                    <div class="bd-card-footer">
                      <Button
                        variant="primary"
                        size="sm"
                        disabled={turn.actionBusy || turn.selectedGameKeys.size === 0}
                        on:click={() => confirmQueueGames(turn, plan)}
                      >
                        <Icon name="sd-card" size={14} />
                        {turn.actionBusy
                          ? 'Queuing...'
                          : `Add ${turn.selectedGameKeys.size} to ${plan.target_card_label ?? 'card'}`}
                      </Button>
                      <Button
                        variant="secondary"
                        size="sm"
                        disabled={turn.actionBusy}
                        on:click={() => quickCreateCollection(turn, plan)}
                      >
                        Smart Collection
                      </Button>
                    </div>
                  {:else if plan.kind === 'search_only'}
                    <div class="bd-card-footer">
                      <Button
                        variant="primary"
                        size="sm"
                        disabled={sending}
                        on:click={() => sendPrompt(`Add these to my ${targetDeviceLabel}`)}
                      >
                        <Icon name="sd-card" size={14} />
                        Add {visibleGames.length} to {targetDeviceLabel}
                      </Button>
                      <Button
                        variant="secondary"
                        size="sm"
                        disabled={turn.actionBusy}
                        on:click={() => quickCreateCollection(turn, plan)}
                      >
                        Smart Collection
                      </Button>
                    </div>
                  {/if}
                </section>
              {/if}

              {#if plan.kind === 'create_collection' && plan.collection_draft}
                <section class="bd-card">
                  <div class="bd-card-head">
                    <div>
                      <strong>Collection draft</strong>
                      <p class="bd-card-sub">{plan.collection_draft.description}</p>
                    </div>
                    <Badge tone="accent" size="sm">
                      {plan.collection_draft.smart ? 'Smart' : 'Manual'}
                    </Badge>
                  </div>
                  <Input
                    type="text"
                    size="sm"
                    placeholder="Collection name"
                    value={turn.collectionNameDraft ?? plan.collection_draft.name}
                    on:input={(e) =>
                      updateTurn(turn.id, (t) => ({
                        ...t,
                        collectionNameDraft: e.currentTarget.value,
                      }))}
                  />
                  <div class="bd-card-actions">
                    <Button
                      variant="primary"
                      size="sm"
                      disabled={turn.actionBusy}
                      on:click={() => confirmSaveCollection(turn, plan)}
                    >
                      <Icon name="stack" size={14} />
                      Save Collection
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      on:click={() => {
                        openLibraryTab('collections');
                        close();
                      }}
                    >
                      View Collections
                    </Button>
                  </div>
                </section>
              {/if}

              {#if plan.kind === 'run_enrichers'}
                <section class="bd-card">
                  <div class="bd-card-head">
                    <div>
                      <strong>Auto-Enrichers</strong>
                      <p class="bd-card-sub">{plan.enricher_summary ?? 'Ready to enrich metadata and artwork.'}</p>
                    </div>
                  </div>
                  <div class="bd-card-actions">
                    <Button
                      variant="primary"
                      size="sm"
                      disabled={turn.actionBusy}
                      on:click={() => confirmRunEnrichers(turn)}
                    >
                      <Icon name="sparkle" size={14} />
                      {turn.actionBusy ? 'Enriching...' : 'Run Auto-Enrichers now'}
                    </Button>
                  </div>
                </section>
              {/if}

              {#if plan.kind === 'inspect_trash'}
                <section class="bd-card">
                  <div class="bd-card-head">
                    <div>
                      <strong>Safe Trash Quarantine</strong>
                      <p class="bd-card-sub">{plan.trash_count ?? 0} quarantined item(s).</p>
                    </div>
                  </div>
                  <div class="bd-card-actions">
                    <Button
                      variant="secondary"
                      size="sm"
                      on:click={() => {
                        openLibraryTab('files');
                        close();
                      }}
                    >
                      <Icon name="trash" size={14} />
                      Open Quarantine in Library
                    </Button>
                  </div>
                </section>
              {/if}

              {#if turn.actionStatus}
                <div class="bd-status ok">
                  <Icon name="check" size={14} />
                  <span>{turn.actionStatus}</span>
                  {#if plan.kind === 'add_to_card'}
                    <Button
                      variant="ghost"
                      size="xs"
                      on:click={() => {
                        openCardsPage();
                        close();
                      }}
                    >
                      Review in Cards
                    </Button>
                  {/if}
                </div>
              {/if}

              {#if turn.actionError}
                <div class="bd-status err">
                  <Icon name="warning" size={14} />
                  <span>{turn.actionError}</span>
                </div>
              {/if}

              {#if idx === turns.length - 1 && !sending}
                {@const nextChips = nextFollowUpChips(plan)}
                {#if nextChips.length > 0}
                  <div class="bd-next-row" aria-label="Suggested next steps">
                    <span class="bd-next-label">Next:</span>
                    {#each nextChips as chip}
                      <button
                        type="button"
                        class="bd-next-chip"
                        on:click={() => sendPrompt(chip)}
                      >
                        {chip}
                      </button>
                    {/each}
                  </div>
                {/if}
              {/if}
            {/if}
          </div>
        {/each}
      {/if}
    </div>

    {#if waiting}
      <div class="bd-consent" role="group" aria-labelledby="bd-consent-title" tabindex="-1" bind:this={waitingEl} data-testid="bit-consent">
        <strong id="bd-consent-title">Send this to {waiting.service}?</strong>
        <p>
          To answer, Bit sends {waiting.host} the latest messages in this chat, how many games you have for each system, and the names of your
          cards. It never sends your games, saves or music.
        </p>
        <div class="bd-consent-actions">
          <Button variant="secondary" size="sm" on:click={() => answerWaiting(false)}>Answer on this computer</Button>
          <Button variant="primary" size="sm" on:click={() => answerWaiting(true)}>Send and don’t ask again</Button>
        </div>
      </div>
    {/if}

    <form
      class="bd-compose"
      on:focusin={() => (inputFocused = true)}
      on:focusout={() => (inputFocused = false)}
      on:submit|preventDefault={() => sendPrompt()}
    >
      <div class="bd-compose-input">
        <Input
          type="text"
          size="md"
          placeholder="Ask Bit (e.g. search all Zelda games and add to my Pocket)..."
          disabled={sending || !!waiting}
          bind:value={promptInput}
        />
      </div>
      <Button
        type="submit"
        variant="primary"
        size="md"
        disabled={sending || !!waiting || !promptInput.trim()}
      >
        <Icon name="sparkle" size={14} />
        {sending ? 'Thinking...' : 'Ask'}
      </Button>
    </form>
  </div>
{/if}

{#if installModal}
  <MultiInstall
    card={installModal.card}
    device={installModal.device}
    cores={installModal.cores}
    close={() => (installModal = null)}
    installed={handleCoresInstalled}
  />
{/if}

{#if compareModal}
  <CoreCompareModal
    coreIds={compareModal.coreIds}
    platformLabel={compareModal.platformName}
    isInstalled={() => false}
    onInstall={(id) => {
      const ctx = compareModal;
      compareModal = null;
      if (!activeCard) {
        showToast('Connect or open a Pocket card to install cores.', 'info');
        return;
      }
      installModal = {
        turnId: ctx?.turnId ?? '',
        card: activeCard,
        device: $activeSystem === 'game_bub' ? 'game_bub' : 'analogue_pocket',
        cores: [{ id, name: ctx?.platformName ? `${id} (${ctx.platformName})` : id }],
      };
    }}
    onClose={() => (compareModal = null)}
  />
{/if}

<style>
  .bit-backdrop {
    position: fixed; inset: 0; border: 0; padding: 0; margin: 0;
    background: rgba(8, 10, 16, 0.45); backdrop-filter: blur(2px);
    z-index: 60; cursor: default;
  }
  .bit-drawer {
    position: fixed; top: 10px; right: 10px; bottom: 10px;
    width: min(500px, calc(100vw - 24px));
    background: var(--bg-elevated, var(--bg-card));
    border: 1px solid var(--border);
    border-radius: 16px;
    box-shadow: 0 22px 54px rgba(0, 0, 0, 0.45);
    display: flex; flex-direction: column; overflow: hidden;
    z-index: 61;
  }
  .bd-head {
    display: flex; align-items: center; justify-content: space-between; gap: 10px;
    padding: 8px 14px; border-bottom: 1px solid var(--border); flex-shrink: 0;
  }
  .bd-brand { display: flex; align-items: center; gap: 8px; flex: 1; min-width: 0; }
  .bd-brand-copy { min-width: 0; }
  .bd-title-row { display: flex; align-items: center; gap: 7px; flex-wrap: wrap; }
  .bd-title-row h2 { margin: 0; font-size: 16px; }
  .bd-sub {
    margin: 2px 0 0; font-size: 11.5px; color: var(--text-muted);
    white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
  }
  .bd-head-actions { display: flex; align-items: center; gap: 2px; flex-shrink: 0; }
  .bd-feed {
    flex: 1; overflow-y: auto; overflow-x: hidden; padding: 14px 16px;
    display: flex; flex-direction: column; gap: 12px;
  }
  .bd-welcome { display: grid; gap: 14px; }
  .bd-hero {
    display: grid; justify-items: center; text-align: center; gap: 6px;
    padding: 6px 8px 2px;
  }
  .bd-hero-orb {
    background: none; border: 0; padding: 0; border-radius: 28px; line-height: 0;
  }
  .bd-hero h3 { margin: 0; font-size: 15px; font-weight: 600; color: var(--text); }
  .bd-hero p { margin: 0; font-size: 12.5px; color: var(--text-muted); line-height: 1.5; max-width: 38ch; }
  .bd-starters { display: grid; gap: 7px; }
  .bd-starter-chip {
    display: flex; align-items: center; gap: 8px; width: 100%; text-align: left;
    padding: 9px 12px; border-radius: 10px; border: 1px solid var(--border);
    background: var(--bg-card); color: var(--text-secondary);
    font-size: 12.5px; cursor: pointer; transition: border-color 0.14s ease, color 0.14s ease;
  }
  .bd-starter-chip:hover { border-color: var(--accent); color: var(--text); }

  .bd-history { display: grid; gap: 12px; }
  .bd-history-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 10px; }
  .bd-history-head h3 { margin: 0; font-size: 14.5px; }
  .bd-history-head p { margin: 2px 0 0; font-size: 12px; color: var(--text-muted); }
  .bd-history-empty { margin: 8px 0; font-size: 12.5px; color: var(--text-muted); }
  .bd-recent-block { display: grid; gap: 8px; padding-top: 8px; border-top: 1px solid var(--border); }
  .bd-recent-head {
    display: flex; align-items: center; justify-content: space-between;
    font-size: 11.5px; font-weight: 600; text-transform: uppercase;
    letter-spacing: 0.04em; color: var(--text-muted);
  }
  .bd-history-list { display: grid; gap: 6px; }
  .bd-history-row {
    display: flex; align-items: center; gap: 6px; padding: 8px 10px; border-radius: 10px;
    border: 1px solid var(--border); background: var(--bg-card);
  }
  .bd-history-row.current { border-color: var(--accent-soft-border); background: var(--accent-soft-bg); }
  .bd-history-open {
    flex: 1; min-width: 0; display: grid; gap: 2px; text-align: left;
    background: none; border: 0; padding: 0; color: var(--text); cursor: pointer;
  }
  .bd-history-title {
    font-size: 12.5px; font-weight: 600;
    white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
  }
  .bd-history-open:hover .bd-history-title { color: var(--accent-soft-text); }
  .bd-history-meta {
    font-size: 11.5px; color: var(--text-muted);
    white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
  }

  .bd-turn { display: grid; gap: 8px; }
  .bd-turn.user .bd-bubble {
    justify-self: end; max-width: 88%;
    background: var(--accent-soft-bg); color: var(--accent-soft-text);
    border: 1px solid var(--accent-soft-border); border-radius: 12px 12px 4px 12px;
    padding: 8px 12px;
  }
  .bd-turn.assistant .bd-bubble {
    background: var(--bg-card); border: 1px solid var(--border);
    border-radius: 12px 12px 12px 4px; padding: 9px 12px;
  }
  .bd-bubble p { margin: 0; font-size: 13px; line-height: 1.45; white-space: pre-line; }
  .bd-fallback {
    display: flex; align-items: center; gap: 8px; flex-wrap: wrap;
    font-size: 11.5px; color: var(--text-muted); padding: 6px 10px;
    border-radius: 8px; background: var(--bg-card); border: 1px solid var(--border);
  }
  .bd-warnings {
    display: grid; gap: 4px; padding: 8px 10px; border-radius: 8px;
    border: 1px solid var(--border); background: var(--bg-card); font-size: 12px; color: var(--text-secondary);
  }
  .bd-warnings p { margin: 0; display: flex; align-items: flex-start; gap: 6px; }
  .bd-card {
    display: grid; gap: 10px; padding: 12px; border-radius: 12px;
    border: 1px solid var(--border); background: var(--bg-card);
    min-width: 0;
  }
  .bd-games-card { padding: 0; gap: 0; overflow: hidden; }
  .bd-games-card .bd-card-head-block {
    display: grid; gap: 8px; padding: 11px 12px;
    border-bottom: 1px solid var(--border); background: var(--bg-card);
  }
  .bd-cores-card { border-color: var(--accent-soft-border); }
  .bd-card-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 8px; }
  .bd-card-head strong { font-size: 13px; }
  .bd-card-sub { margin: 2px 0 0; font-size: 11.5px; color: var(--text-muted); line-height: 1.35; }
  .bd-filter-strip {
    display: flex; align-items: center; gap: 5px;
    overflow-x: auto; padding-bottom: 1px; scrollbar-width: none;
  }
  .bd-filter-pill {
    flex-shrink: 0; padding: 3px 9px; border-radius: 999px; font-size: 11.5px; font-weight: 500;
    border: 1px solid var(--border); background: var(--bg-input);
    color: var(--text-secondary); cursor: pointer;
    transition: border-color 0.12s ease, background 0.12s ease, color 0.12s ease;
  }
  .bd-filter-pill:hover { border-color: var(--accent); color: var(--text); }
  .bd-filter-pill.picked {
    border-color: var(--accent-soft-border); background: var(--accent-soft-bg);
    color: var(--accent-soft-text); font-weight: 600;
  }

  .bd-missing-list { display: grid; gap: 10px; }
  .bd-missing-item {
    display: grid; gap: 6px; padding: 9px 10px; border-radius: 10px;
    border: 1px solid var(--border); background: var(--bg-elevated, var(--bg-input));
  }
  .bd-missing-top { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .bd-check-label { display: flex; align-items: center; gap: 7px; font-size: 12.5px; cursor: pointer; }
  .bd-plat-name { font-weight: 600; }
  .bd-muted { font-size: 11.5px; color: var(--text-muted); }
  .bd-chosen-core { display: grid; gap: 3px; padding-left: 22px; }
  .bd-chosen-main { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .bd-core-title { font-size: 12.5px; font-weight: 600; }
  .bd-core-reason { margin: 0; font-size: 11.5px; color: var(--text-muted); line-height: 1.35; }
  .bd-alt-list {
    display: grid; gap: 5px; margin-left: 22px; padding-top: 4px;
    border-top: 1px dashed var(--border);
  }
  .bd-alt-row {
    display: flex; align-items: flex-start; gap: 8px; padding: 6px 8px; border-radius: 8px;
    border: 1px solid transparent; cursor: pointer;
  }
  .bd-alt-row.picked { border-color: var(--accent-soft-border); background: var(--accent-soft-bg); }
  .bd-alt-copy { display: grid; gap: 2px; }
  .bd-alt-title-row { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; font-size: 12px; }
  .bd-inline-btns { display: flex; align-items: center; gap: 2px; }

  .bd-game-list {
    display: flex; flex-direction: column;
    max-height: 290px; overflow-y: auto; overflow-x: hidden;
  }
  .bd-game-row {
    display: flex; align-items: center; gap: 8px; padding: 7px 11px;
    min-width: 0; border-bottom: 1px solid var(--border);
  }
  .bd-game-row:last-child { border-bottom: 0; }
  .bd-game-row:hover { background: var(--bg-hover); }
  .bd-game-row.unsupported { opacity: 0.6; }
  .bd-game-link {
    flex: 1; min-width: 0; display: flex; align-items: center; gap: 10px;
    background: none; border: 0; padding: 0; text-align: left;
    color: var(--text); cursor: pointer;
  }
  .bd-cover {
    width: 38px; height: 50px; border-radius: 6px; overflow: hidden; flex-shrink: 0;
    border: 1px solid var(--border); background: var(--bg-input);
    display: flex; align-items: center; justify-content: center;
  }
  .bd-cover img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .bd-game-info { flex: 1; min-width: 0; display: grid; gap: 4px; }
  .bd-game-title {
    font-size: 12.5px; font-weight: 600;
    white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
  }
  .bd-game-link:hover .bd-game-title { color: var(--accent-soft-text); }
  .bd-game-meta { display: flex; align-items: center; gap: 5px; flex-wrap: wrap; }
  .bd-region { font-size: 11px; color: var(--text-muted); }
  .bd-row-chev { color: var(--text-muted); flex-shrink: 0; display: inline-flex; }

  .bd-card-footer {
    display: flex; align-items: center; gap: 8px; flex-wrap: wrap;
    padding: 9px 11px; border-top: 1px solid var(--border);
    background: var(--bg-elevated, var(--bg-input));
  }
  .bd-card-footer > :global(button:first-child) { flex: 1; min-width: 170px; justify-content: center; }

  .bd-card-actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .bd-status {
    display: flex; align-items: center; gap: 7px; flex-wrap: wrap;
    padding: 8px 10px; border-radius: 9px; font-size: 12px;
  }
  .bd-status.ok {
    background: var(--accent-soft-bg); color: var(--accent-soft-text);
    border: 1px solid var(--accent-soft-border);
  }
  .bd-status.err { color: var(--danger-text); border: 1px solid var(--border); }

  .bd-next-row { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; padding-top: 2px; }
  .bd-next-label { font-size: 11.5px; font-weight: 600; color: var(--text-muted); }
  .bd-next-chip {
    display: inline-flex; align-items: center;
    padding: 4px 10px; border-radius: 999px;
    border: 1px solid var(--border); background: var(--bg-card);
    color: var(--text-secondary); font-size: 12px; cursor: pointer;
    transition: border-color 0.14s ease, color 0.14s ease, background 0.14s ease;
  }
  .bd-next-chip:hover {
    border-color: var(--accent); color: var(--accent-soft-text); background: var(--accent-soft-bg);
  }

  .bd-consent {
    display: flex; flex-direction: column; gap: 8px; padding: 12px 14px; font-size: 13px; line-height: 1.5;
    border-top: 1px solid var(--border-strong); background: var(--info-bg); color: var(--text); flex-shrink: 0;
  }
  .bd-consent p { margin: 0; }
  .bd-consent-actions { display: flex; flex-wrap: wrap; gap: 8px; justify-content: flex-end; }
  .bd-compose {
    display: flex; align-items: center; gap: 8px; padding: 11px 14px;
    border-top: 1px solid var(--border); background: var(--bg-card); flex-shrink: 0;
  }
  .bd-compose-input { flex: 1; min-width: 0; }
</style>
