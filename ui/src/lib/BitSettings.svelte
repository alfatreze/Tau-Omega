<script lang="ts">
  import { onMount } from 'svelte';
  import type {
    BitConfig,
    BitConnectionTestResult,
    BitProviderKind,
    BitProviderProfile,
  } from './generated';
  import {
    bitConfigGet,
    bitConfigSet,
    bitDeleteApiKey,
    bitListModels,
    bitOnlineAllow,
    bitSetApiKey,
    bitTestConnection,
    errorMessage,
  } from './tau-api';
  import { Badge, Button, Icon, Input, Select } from '@ui';
  import BitAvatar3D from './BitAvatar3D.svelte';

  let config: BitConfig | null = null;
  let loading = true;
  let saving = false;
  let selectedProvider: BitProviderKind = 'offline';
  let baseUrlInput = '';
  let modelInput = '';
  let presetChoice = '';
  let apiKeyInput = '';
  let showKey = false;
  let discoveredModels: string[] = [];
  let detectingModels = false;
  let testing = false;
  let testResult: BitConnectionTestResult | null = null;
  let notice = '';

  const PROVIDER_HINTS: Record<BitProviderKind, string> = {
    openai: 'GPT models, with your own OpenAI account. Sends your messages online.',
    anthropic: 'Claude models, with your own Anthropic account. Sends your messages online.',
    gemini: 'Gemini models, with your own Google account. Sends your messages online.',
    ollama: 'Models that run on this computer with Ollama. Nothing is sent online.',
    openai_compatible: 'Connect LM Studio, llama.cpp, vLLM, or any other local server that works like OpenAI’s.',
    offline: 'Works on this computer. Sends nothing online and needs no account.',
  };

  $: selectedProfile =
    config?.profiles.find((p) => p.provider === selectedProvider) ?? null;

  $: availableModels = (() => {
    const merged = new Set<string>([
      ...(selectedProfile?.preset_models ?? []),
      ...discoveredModels,
      ...(modelInput.trim() ? [modelInput.trim()] : []),
    ]);
    return [...merged];
  })();

  function syncDraftFromProfile(prof: BitProviderProfile | null) {
    if (!prof) return;
    baseUrlInput = prof.base_url;
    modelInput = prof.model;
    presetChoice = prof.model;
    apiKeyInput = '';
    showKey = false;
    discoveredModels = [];
    testResult = null;
  }

  function selectProvider(kind: BitProviderKind) {
    selectedProvider = kind;
    notice = '';
    const prof = config?.profiles.find((p) => p.provider === kind) ?? null;
    syncDraftFromProfile(prof);
  }

  async function loadConfig() {
    loading = true;
    notice = '';
    try {
      const res = await bitConfigGet();
      config = res;
      selectedProvider = res.active_provider;
      syncDraftFromProfile(
        res.profiles.find((p) => p.provider === res.active_provider) ?? res.profiles[0] ?? null,
      );
    } catch (e) {
      notice = `Could not load Bit AI settings: ${errorMessage(e)}`;
    } finally {
      loading = false;
    }
  }

  async function saveProfile(makeActive: boolean) {
    if (!config || !selectedProfile) return;
    saving = true;
    notice = '';
    try {
      const next: BitConfig = {
        ...config,
        active_provider: makeActive ? selectedProvider : config.active_provider,
        profiles: config.profiles.map((p) =>
          p.provider === selectedProvider
            ? {
                ...p,
                base_url: baseUrlInput.trim(),
                model: modelInput.trim() || p.model,
                preset_models: availableModels.slice(0, 24),
              }
            : p,
        ),
      };
      config = await bitConfigSet(next);
      const updated = config.profiles.find((p) => p.provider === selectedProvider) ?? null;
      if (updated) {
        baseUrlInput = updated.base_url;
        modelInput = updated.model;
        presetChoice = updated.model;
      }
      notice = makeActive
        ? `${updated?.label ?? selectedProvider} is saved, and Bit uses it now.`
        : `Saved ${updated?.label ?? selectedProvider}.`;
    } catch (e) {
      notice = `Save failed: ${errorMessage(e)}`;
    } finally {
      saving = false;
    }
  }

  async function saveKey() {
    if (!apiKeyInput.trim()) return;
    saving = true;
    notice = '';
    try {
      config = await bitSetApiKey(selectedProvider, apiKeyInput.trim());
      apiKeyInput = '';
      await detectModels();
      notice = `Key saved in this computer’s password store. ${notice}`;
    } catch (e) {
      notice = `Could not save the key: ${errorMessage(e)}`;
    } finally {
      saving = false;
    }
  }

  async function removeKey() {
    saving = true;
    notice = '';
    try {
      config = await bitDeleteApiKey(selectedProvider);
      apiKeyInput = '';
      notice = `Key removed.`;
    } catch (e) {
      notice = `Could not remove the key: ${errorMessage(e)}`;
    } finally {
      saving = false;
    }
  }

  async function detectModels() {
    detectingModels = true;
    notice = '';
    try {
      const list = await bitListModels(selectedProvider, baseUrlInput.trim() || null);
      discoveredModels = list;
      const missing = list.length > 0 && !list.includes(modelInput);
      // A local server offers a handful, so any will do. An online list also holds models that cannot chat.
      if (missing && !selectedProfile?.requires_api_key) {
        modelInput = list[0];
        presetChoice = list[0];
      }
      notice = list.length
        ? `Found ${list.length} ${list.length === 1 ? 'model' : 'models'} from ${selectedProfile?.label ?? selectedProvider}.${
            missing && selectedProfile?.requires_api_key ? ` “${modelInput}” is not one of them: choose another.` : ''
          }`
        : `It answered, but listed no models.`;
    } catch (e) {
      notice = `Could not get the list of models: ${errorMessage(e)}`;
    } finally {
      detectingModels = false;
    }
  }

  $: agreedHost = (() => {
    try {
      const host = new URL(selectedProfile?.base_url ?? '').hostname;
      return config?.agreed_hosts.includes(host) ? host : '';
    } catch {
      return '';
    }
  })();

  async function askAgain() {
    try {
      config = await bitOnlineAllow(agreedHost, false);
      notice = 'Bit will ask before it sends anything there again.';
    } catch (e) {
      notice = `Could not save that: ${errorMessage(e)}`;
    }
  }

  async function runConnectionTest() {
    testing = true;
    testResult = null;
    notice = '';
    try {
      testResult = await bitTestConnection(
        selectedProvider,
        baseUrlInput.trim() || null,
        modelInput.trim() || null,
      );
    } catch (e) {
      testResult = {
        ok: false,
        provider: selectedProvider,
        model: modelInput,
        latency_ms: 0,
        detail: errorMessage(e),
      };
    } finally {
      testing = false;
    }
  }

  onMount(loadConfig);
</script>

<div class="bit-settings">
  <div class="bs-head">
    <div>
      <h2>Bit</h2>
      <p class="bs-sub">
        Choose what answers when you ask Bit (<kbd>Cmd+J</kbd> or <kbd>Ctrl+J</kbd>).
        If an online service cannot be reached, Bit answers on this computer instead.
      </p>
    </div>
  </div>

  {#if loading && !config}
    <p class="bs-loading">Loading…</p>
  {:else if config}
    <section class="bs-grid" aria-label="What answers">
      {#each config.profiles as prof (prof.provider)}
        {@const isActive = config.active_provider === prof.provider}
        {@const isSelected = selectedProvider === prof.provider}
        <button
          type="button"
          class="bs-provider-card"
          class:selected={isSelected}
          class:active={isActive}
          on:click={() => selectProvider(prof.provider)}
        >
          <div class="bs-card-top">
            <span class="bs-card-title">{prof.label}</span>
            {#if isActive}
              <Badge tone="accent" size="sm">Active</Badge>
            {:else if prof.requires_api_key && prof.has_api_key}
              <Badge tone="info" size="sm">Key saved</Badge>
            {:else if !prof.requires_api_key}
              <Badge tone="neutral" size="sm">{prof.provider === 'offline' ? 'Built-in' : 'Local'}</Badge>
            {:else}
              <Badge tone="warn" size="sm">Key needed</Badge>
            {/if}
          </div>
          <p class="bs-card-hint">{PROVIDER_HINTS[prof.provider]}</p>
          <div class="bs-card-meta">
            <span class="mono">{prof.model}</span>
          </div>
        </button>
      {/each}
    </section>

    {#if selectedProfile}
      <section class="bs-panel" aria-label="Settings for the chosen service">
        <div class="bs-panel-head">
          <div>
            <h3>{selectedProfile.label}</h3>
            <p class="bs-panel-sub">{PROVIDER_HINTS[selectedProfile.provider]}</p>
          </div>
          <div class="bs-panel-actions">
            {#if config.active_provider !== selectedProvider}
              <Button variant="primary" size="sm" disabled={saving} on:click={() => saveProfile(true)}>
                <Icon name="sparkle" size={14} /> Use with Bit
              </Button>
            {:else}
              <Badge tone="accent" size="md">Currently active</Badge>
            {/if}
          </div>
        </div>

        {#if selectedProvider !== 'offline'}
          <div class="bs-fields">
            <label class="bs-field">
              <span>Address</span>
              <Input
                type="url"
                size="md"
                placeholder="https://api.openai.com/v1"
                bind:value={baseUrlInput}
              />
            </label>

            <div class="bs-model-row">
              <label class="bs-field">
                <span>Preset / discovered model</span>
                <Select
                  size="md"
                  value={presetChoice}
                  on:change={(e) => {
                    const val = e.currentTarget.value;
                    presetChoice = val;
                    if (val) modelInput = val;
                  }}
                >
                  {#each availableModels as m}
                    <option value={m}>{m}</option>
                  {/each}
                </Select>
              </label>

              <label class="bs-field">
                <span>Custom model ID</span>
                <div class="bs-inline">
                  <Input
                    type="text"
                    size="md"
                    placeholder="e.g. llama3.2"
                    bind:value={modelInput}
                  />
                  <Button
                    variant="secondary"
                    size="sm"
                    disabled={detectingModels}
                    on:click={detectModels}
                  >
                    <Icon name="arrow-clockwise" size={14} />
                    {detectingModels ? 'Detecting...' : 'Detect models'}
                  </Button>
                </div>
              </label>
            </div>

            {#if agreedHost}
              <div class="bs-inline" data-testid="bit-agreed">
                <span>You let Bit send messages to {agreedHost}.</span>
                <Button variant="ghost" size="xs" on:click={askAgain}>Ask me again</Button>
              </div>
            {/if}

            <div class="bs-keychain-box">
              <div class="bs-keychain-head">
                <div>
                  <strong>
                    {selectedProfile.requires_api_key ? 'Your key' : 'Key (only if your server asks for one)'}
                  </strong>
                  <p>
                    Kept in this computer’s password store, never in Tau Omega’s own files. {selectedProfile.has_api_key ? 'A key is saved.' : 'No key is saved yet.'}
                  </p>
                </div>
                {#if selectedProfile.has_api_key}
                  <Button variant="ghost" size="xs" disabled={saving} on:click={removeKey}>
                    <Icon name="trash" size={13} /> Remove key
                  </Button>
                {/if}
              </div>

              <div class="bs-inline">
                <input
                  class="bs-secret-input"
                  type={showKey ? 'text' : 'password'}
                  autocomplete="off"
                  placeholder={selectedProfile.has_api_key ? 'Enter new key to replace saved key' : 'Paste API key...'}
                  bind:value={apiKeyInput}
                />
                <Button variant="ghost" size="sm" on:click={() => (showKey = !showKey)}>
                  {showKey ? 'Hide' : 'Show'}
                </Button>
                <Button
                  variant="secondary"
                  size="sm"
                  disabled={saving || !apiKeyInput.trim()}
                  on:click={saveKey}
                >
                  Save key
                </Button>
              </div>
            </div>
          </div>
        {/if}

        <div class="bs-footer">
          <div class="bs-footer-left">
            <Button variant="secondary" size="sm" disabled={testing} on:click={runConnectionTest}>
              {testing ? 'Testing…' : 'Test connection'}
            </Button>
            {#if selectedProvider !== 'offline'}
              <Button variant="primary" size="sm" disabled={saving} on:click={() => saveProfile(false)}>
                Save settings
              </Button>
            {/if}
          </div>
          {#if testResult}
            <div class="bs-test-pill" class:ok={testResult.ok} class:err={!testResult.ok}>
              <Icon name={testResult.ok ? 'check' : 'warning'} size={14} />
              <span>{testResult.detail}</span>
              {#if testResult.ok && testResult.latency_ms > 0}
                <span class="mono">{testResult.latency_ms}ms</span>
              {/if}
            </div>
          {/if}
        </div>
      </section>
    {/if}

    {#if notice}
      <p class="bs-notice" role="status">{notice}</p>
    {/if}
  {/if}
</div>

<style>
  .bit-settings { display: grid; gap: 16px; }
  .bs-head h2 { margin: 0 0 4px; font-size: 16px; }
  .bs-sub { margin: 0; font-size: 12.5px; color: var(--text-muted); line-height: 1.5; max-width: 72ch; }
  .bs-sub kbd {
    background: var(--bg-input); border: 1px solid var(--border); border-radius: 5px;
    padding: 1px 5px; font-size: 11px; color: var(--text-secondary);
  }
  .bs-loading { color: var(--text-muted); font-size: 13px; }
  .bs-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(225px, 1fr)); gap: 10px; }
  .bs-provider-card {
    text-align: left; display: flex; flex-direction: column; gap: 6px; padding: 12px 13px;
    border-radius: 12px; border: 1px solid var(--border); background: var(--bg-card);
    color: var(--text); cursor: pointer; transition: border-color 0.14s ease, background 0.14s ease;
  }
  .bs-provider-card:hover { border-color: var(--accent); }
  .bs-provider-card.selected { border-color: var(--accent); background: var(--accent-soft-bg); }
  .bs-card-top { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .bs-card-title { font-weight: 600; font-size: 13.5px; }
  .bs-card-hint { margin: 0; font-size: 12px; color: var(--text-secondary); line-height: 1.4; }
  .bs-card-meta { margin-top: auto; padding-top: 4px; font-size: 11.5px; color: var(--text-muted); }
  .bs-panel {
    display: grid; gap: 14px; padding: 16px; border-radius: 12px;
    border: 1px solid var(--border); background: var(--bg-card);
  }
  .bs-panel-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; }
  .bs-panel-head h3 { margin: 0 0 3px; font-size: 14.5px; }
  .bs-panel-sub { margin: 0; font-size: 12.5px; color: var(--text-muted); }
  .bs-fields { display: grid; gap: 12px; }
  .bs-model-row { display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: 12px; }
  .bs-field { display: grid; gap: 5px; font-size: 12px; color: var(--text-secondary); }
  .bs-inline { display: flex; align-items: center; gap: 8px; }
  .bs-inline > :first-child { flex: 1; min-width: 0; }
  .bs-keychain-box {
    display: grid; gap: 8px; padding: 12px; border-radius: 10px;
    background: var(--bg-elevated, var(--bg-input)); border: 1px solid var(--border);
  }
  .bs-keychain-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 10px; }
  .bs-keychain-head strong { font-size: 12.5px; }
  .bs-keychain-head p { margin: 2px 0 0; font-size: 11.5px; color: var(--text-muted); }
  .bs-secret-input {
    height: 32px; padding: 0 10px; border-radius: 8px;
    border: 1px solid var(--border); background: var(--bg-input); color: var(--text);
    font-size: 12.5px; font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  }
  .bs-secret-input:focus { outline: 2px solid var(--accent); outline-offset: 1px; }
  .bs-footer { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 10px; }
  .bs-footer-left { display: flex; align-items: center; gap: 8px; }
  .bs-test-pill {
    display: inline-flex; align-items: center; gap: 6px; padding: 6px 10px; border-radius: 8px;
    font-size: 12px; border: 1px solid var(--border);
  }
  .bs-test-pill.ok { color: var(--accent-soft-text); background: var(--accent-soft-bg); border-color: var(--accent-soft-border); }
  .bs-test-pill.err { color: var(--danger-text); }
  .bs-notice { margin: 0; font-size: 12.5px; color: var(--accent-soft-text); }
  .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }
</style>
