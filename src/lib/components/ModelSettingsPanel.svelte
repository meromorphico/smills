<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import { slide } from 'svelte/transition';
  import { get } from 'svelte/store';
  import { appearance } from '../stores/appearance';
  import { webSearchConfig, cloudModel } from '../stores/config';
  import { engine, loadedCtx } from '../stores/engine';
  import { openrouterStore } from '../stores/openrouterStore.svelte';
  import { chatStore, activeChatProjectId } from '../stores/chat';
  import { showNotchNotice } from '../stores/statusNotch';
  import {
    modelSettings,
    oneShotWebSearch,
    CHAT_TOOLS_META,
    SAMPLING_FIELDS_META,
    getSamplingSupportMap,
    isToolEffectivelyEnabled,
    isToolArmedByOneShotOnly,
    getEffectiveChatTools,
    setSystemPrompt,
    setSamplingParam,
    resetSamplingParam,
    resetSampling,
    resetAllModelSettings,
    hasCustomSampling,
    hasAnyCustomSettings,
    toggleMasterTools,
    toggleSingleTool,
    type ChatToolId,
    modelPresets,
    savedPrompts,
    activePresetId,
    activePromptId,
    saveCurrentAsPreset,
    applyModelPreset,
    deleteModelPreset,
    createSystemPromptTemplate,
    renameActiveSystemPrompt,
    selectSavedPrompt,
    selectOtherChatPrompt,
    deleteSavedPrompt,
    copyCurrentSettingsToChat,
    getRecentChatPromptsList,
    derivePromptTitle,
  } from '../stores/modelSettings';
  import { sliderPct } from '../fx/sliderAnim';
  import Icon, { type IconName } from './Icon.svelte';

  let {
    open = false,
  }: {
    open?: boolean;
  } = $props();

  let sysOpen = $state(true);
  let samplingOpen = $state(true);
  let toolsOpen = $state(true);

  let scrollEl = $state<HTMLDivElement | null>(null);
  let canScrollTop = $state(false);
  let canScrollBottom = $state(false);

  let tipData = $state<{ text: string; tip?: string; top: number; right: number } | null>(null);
  let tipHideTimer: ReturnType<typeof setTimeout> | null = null;

  function showInfoTip(e: MouseEvent, text: string, tip?: string) {
    if (tipHideTimer) {
      clearTimeout(tipHideTimer);
      tipHideTimer = null;
    }
    const target = e.currentTarget as HTMLElement;
    const rect = target.getBoundingClientRect();
    const panelRightOffset = window.innerWidth - rect.left + 12;
    const clampedTop = Math.max(44, Math.min(rect.top + rect.height / 2, window.innerHeight - 64));
    tipData = {
      text,
      tip,
      top: clampedTop,
      right: Math.max(272, panelRightOffset),
    };
  }

  function hideInfoTip() {
    if (tipHideTimer) clearTimeout(tipHideTimer);
    tipHideTimer = setTimeout(() => {
      tipData = null;
      tipHideTimer = null;
    }, 90);
  }

  function checkScrollFades() {
    if (!scrollEl) return;
    const { scrollTop, scrollHeight, clientHeight } = scrollEl;
    canScrollTop = scrollTop > 4;
    canScrollBottom = scrollHeight - scrollTop - clientHeight > 4;
  }

  $effect(() => {
    open;
    sysOpen;
    samplingOpen;
    toolsOpen;
    requestAnimationFrame(() => checkScrollFades());
  });

  $effect(() => {
    if (!open) tipData = null;
  });

  onDestroy(() => {
    if (tipHideTimer) clearTimeout(tipHideTimer);
    if (promptTokTimer) clearTimeout(promptTokTimer);
  });

  const wsGlobalEnabled = $derived($webSearchConfig.enabled);
  const oneShot = $derived($oneShotWebSearch);
  const settings = $derived($modelSettings);

  const effectiveTools = $derived(getEffectiveChatTools(settings, wsGlobalEnabled, oneShot));
  const masterActive = $derived(effectiveTools.length > 0);
  const samplingModified = $derived(hasCustomSampling(settings.sampling));
  const anyModified = $derived(hasAnyCustomSettings(settings));

  const samplingSupport = $derived.by(() => {
    const cm = $cloudModel;
    if (!cm) return getSamplingSupportMap(null, null);
    if (cm.startsWith('groq:') || cm.startsWith('gemini:')) {
      return getSamplingSupportMap(cm, null);
    }
    const orId = cm.startsWith('openrouter:') ? cm.slice('openrouter:'.length) : cm;
    const activeOrModel = openrouterStore.models.find(m => m.id === orId);
    return getSamplingSupportMap(cm, activeOrModel?.supported_parameters ?? null);
  });

  const maxTokensLimit = $derived.by(() => {
    const base = $cloudModel ? 16384 : Math.min(16384, Math.max(2048, $loadedCtx || 8192));
    return Math.ceil(base / 256) * 256;
  });

  const maxTokensSliderVal = $derived(
    settings.sampling.max_tokens === null
      ? maxTokensLimit
      : Math.min(maxTokensLimit, Math.max(256, settings.sampling.max_tokens)),
  );

  let promptTokCount = $state<number | null>(null);
  let promptTokExact = $state(false);
  let promptTokSeq = 0;
  let promptTokTimer: ReturnType<typeof setTimeout> | null = null;

  $effect(() => {
    const text = settings.systemPrompt;
    const running = $engine.running;
    const runningModel = $engine.running_model;
    const cloud = $cloudModel;

    if (promptTokTimer) {
      clearTimeout(promptTokTimer);
      promptTokTimer = null;
    }

    if (text.trim().length === 0) {
      promptTokSeq++;
      promptTokCount = 0;
      promptTokExact = true;
      return;
    }

    if (!running && !cloud) {
      promptTokSeq++;
      promptTokCount = null;
      promptTokExact = false;
      return;
    }

    const seq = ++promptTokSeq;
    promptTokTimer = setTimeout(() => {
      promptTokTimer = null;
      void (async () => {
        try {
          const { invoke } = await import('@tauri-apps/api/core');
          const res = await invoke<{ tokens: number | null; exact: boolean }>('count_prompt_tokens', {
            text,
            cloudModel: cloud || null,
            cloud_model: cloud || null,
          });
          if (seq !== promptTokSeq) return;
          promptTokCount = res.tokens;
          promptTokExact = res.exact;
        } catch {
          if (seq !== promptTokSeq) return;
          promptTokCount = null;
          promptTokExact = false;
        }
      })();
    }, 260);

    void runningModel;
  });

  function formatSamplingVal(
    val: number,
    decimals: number,
    offValue?: number,
  ): string {
    if (offValue !== undefined && Math.abs(val - offValue) < 0.001) {
      return 'Off';
    }
    if (decimals === 0) return String(Math.round(val));
    return Number(val.toFixed(decimals)).toString();
  }

  function formatMaxTokens(v: number | null): string {
    if (v === null) return 'Max';
    if (v >= 1000) return `${(v / 1000).toFixed(v % 1000 === 0 ? 0 : 1)}K`;
    return String(v);
  }

  function handleMaxTokensInput(e: Event) {
    const raw = Number((e.currentTarget as HTMLInputElement).value);
    if (raw >= maxTokensLimit) {
      setSamplingParam('max_tokens', null);
    } else {
      setSamplingParam('max_tokens', Math.max(256, Math.round(raw / 256) * 256));
    }
  }

  function toolIcon(id: ChatToolId): IconName {
    switch (id) {
      case 'calculator':
        return 'calculator';
      case 'web_search':
        return 'search';
      case 'web_search_multi':
        return 'globe';
      case 'web_fetch':
        return 'external';
    }
  }

  let presetMenuOpen = $state(false);
  let creatingPreset = $state(false);
  let presetNameDraft = $state('');
  let presetInputEl = $state<HTMLInputElement | null>(null);
  let presetBarEl = $state<HTMLDivElement | null>(null);

  let promptMenuOpen = $state(false);
  let namingPrompt = $state(false);
  let namingPromptMode = $state<'create' | 'rename'>('create');
  let promptTitleDraft = $state('');
  let promptTitleInputEl = $state<HTMLInputElement | null>(null);
  let promptBarEl = $state<HTMLDivElement | null>(null);

  const presets = $derived($modelPresets);
  const promptsList = $derived($savedPrompts);
  const activePresetObj = $derived($activePresetId ? presets.find(p => p.id === $activePresetId) ?? null : null);
  const activePromptObj = $derived($activePromptId ? promptsList.find(p => p.id === $activePromptId) ?? null : null);
  const recentChatPrompts = $derived.by(() => {
    settings.systemPrompt;
    promptsList;
    return getRecentChatPromptsList();
  });

  $effect(() => {
    if (!open) {
      presetMenuOpen = false;
      promptMenuOpen = false;
      creatingPreset = false;
      namingPrompt = false;
    }
  });

  $effect(() => {
    presetMenuOpen;
    promptMenuOpen;
    const t = setTimeout(() => checkScrollFades(), 260);
    return () => clearTimeout(t);
  });

  function handleWindowPointerDown(e: PointerEvent) {
    const target = e.target as Node | null;
    if (presetMenuOpen && presetBarEl && target && !presetBarEl.contains(target)) {
      presetMenuOpen = false;
    }
    if (promptMenuOpen && promptBarEl && target && !promptBarEl.contains(target)) {
      promptMenuOpen = false;
    }
  }

  function handleWindowKeyDown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      if (presetMenuOpen) presetMenuOpen = false;
      if (promptMenuOpen) promptMenuOpen = false;
    }
  }

  function openCreatePreset() {
    presetMenuOpen = false;
    creatingPreset = true;
    presetNameDraft = activePresetObj?.name ?? '';
    void tick().then(() => { presetInputEl?.focus(); presetInputEl?.select(); });
  }

  function commitPresetName() {
    if (!creatingPreset) return;
    const clean = presetNameDraft.trim();
    creatingPreset = false;
    if (clean) saveCurrentAsPreset(clean);
  }

  function openNamePrompt(mode: 'create' | 'rename') {
    promptMenuOpen = false;
    namingPromptMode = mode;
    namingPrompt = true;
    promptTitleDraft =
      mode === 'rename' && activePromptObj
        ? activePromptObj.title
        : settings.systemPrompt.trim()
          ? derivePromptTitle(settings.systemPrompt)
          : '';
    void tick().then(() => { promptTitleInputEl?.focus(); promptTitleInputEl?.select(); });
  }

  function commitPromptName() {
    if (!namingPrompt) return;
    const clean = promptTitleDraft.trim();
    const mode = namingPromptMode;
    namingPrompt = false;
    if (!clean) return;
    if (mode === 'rename' && activePromptObj) {
      renameActiveSystemPrompt(clean);
    } else {
      createSystemPromptTemplate(clean, settings.systemPrompt);
    }
  }

  function cloneToNewChat() {
    presetMenuOpen = false;
    const snap = {
      systemPrompt: settings.systemPrompt,
      sampling: { ...settings.sampling },
      toolsEnabled: settings.toolsEnabled,
      tools: { ...settings.tools },
    };
    chatStore.newConversation(get(activeChatProjectId));
    const newId = get(chatStore).activeConversationId;
    if (newId) {
      copyCurrentSettingsToChat(newId, snap);
      showNotchNotice('New chat with current settings', 'Copied prompt, sampling, and tools.', {
        kind: 'success',
        tag: 'clone-settings',
        durationMs: 2600,
      });
    }
  }
</script>

<svelte:window onpointerdown={handleWindowPointerDown} onkeydown={handleWindowKeyDown} />

<aside
  class="right-settings-panel"
  class:is-open={open}
  class:is-transparent={$appearance.sidebarTransparent}
  aria-label="Model Settings"
  aria-hidden={!open}
>
  <div class="rsp-inner">
    <header class="rsp-header">
      <span class="rsp-title">Model Settings</span>
      {#if anyModified}
        <button
          type="button"
          class="rsp-reset-all"
          onclick={resetAllModelSettings}
          title="Reset all model settings"
          aria-label="Reset all model settings"
        >
          <Icon name="refresh" size={12} strokeWidth={2} />
        </button>
      {/if}
    </header>

    <div
      class="rsp-scroll"
      class:fade-top={canScrollTop}
      class:fade-bot={canScrollBottom}
      bind:this={scrollEl}
      onscroll={() => {
        tipData = null;
        checkScrollFades();
      }}
    >
      <div class="rsp-preset-bar" bind:this={presetBarEl}>
        {#if creatingPreset}
          <div class="rsp-inline-edit-pill">
            <input
              bind:this={presetInputEl}
              bind:value={presetNameDraft}
              type="text"
              class="rsp-inline-input"
              placeholder="Preset name..."
              maxlength="30"
              onkeydown={e => {
                if (e.key === 'Enter') commitPresetName();
                if (e.key === 'Escape') creatingPreset = false;
              }}
              onblur={commitPresetName}
            />
            <button type="button" class="rsp-inline-btn" onmousedown={e => { e.preventDefault(); commitPresetName(); }} aria-label="Confirm preset name">
              <Icon name="check" size={10.5} strokeWidth={2.3} />
            </button>
          </div>
        {:else}
          <div class="rsp-bar-row">
            <button
              type="button"
              class="rsp-select-pill"
              class:is-open={presetMenuOpen}
              onclick={() => { promptMenuOpen = false; presetMenuOpen = !presetMenuOpen; }}
            >
              <span class="rsp-pill-tag">Preset</span>
              <span class="rsp-pill-val">{activePresetObj ? activePresetObj.name : anyModified ? 'Custom' : 'Default'}</span>
              <span class="rsp-pill-chev" class:open={presetMenuOpen}>
                <Icon name="chevron" size={10} strokeWidth={2.2} />
              </span>
            </button>
            <button type="button" class="rsp-pill-icon-btn" onclick={openCreatePreset} title="Save as preset" aria-label="Save preset">
              <Icon name="plus" size={11} strokeWidth={2.1} />
            </button>
            <button type="button" class="rsp-pill-icon-btn" onclick={cloneToNewChat} title="New chat with these settings" aria-label="New chat with these settings">
              <Icon name="copy" size={11} strokeWidth={1.95} />
            </button>
          </div>
        {/if}

        <div class="rsp-dropdown-acc" class:open={presetMenuOpen}>
          <div class="rsp-acc-clip">
            <div class="rsp-dropdown-list">
              <div class="rsp-drop-item-wrap" class:active={!activePresetObj && !anyModified}>
                <button type="button" class="rsp-drop-item" class:active={!activePresetObj && !anyModified} onclick={() => { applyModelPreset(null); presetMenuOpen = false; }}>
                  <span class="rsp-drop-label">Default</span>
                  {#if !activePresetObj && !anyModified}
                    <span class="rsp-drop-check"><Icon name="check" size={10} strokeWidth={2.4} /></span>
                  {/if}
                </button>
              </div>
              {#each presets as p (p.id)}
                <div class="rsp-drop-item-wrap" class:active={$activePresetId === p.id}>
                  <button type="button" class="rsp-drop-item" class:active={$activePresetId === p.id} onclick={() => { applyModelPreset(p.id); presetMenuOpen = false; }}>
                    <span class="rsp-drop-label">{p.name}</span>
                    {#if $activePresetId === p.id}
                      <span class="rsp-drop-check"><Icon name="check" size={10} strokeWidth={2.4} /></span>
                    {/if}
                  </button>
                  <button type="button" class="rsp-drop-del" onclick={e => { e.stopPropagation(); deleteModelPreset(p.id); }} aria-label="Delete preset">
                    <Icon name="close" size={9.5} strokeWidth={2.2} />
                  </button>
                </div>
              {/each}
              <div class="rsp-drop-sep"></div>
              <div class="rsp-drop-item-wrap">
                <button type="button" class="rsp-drop-item rsp-drop-action" onclick={cloneToNewChat}>
                  <Icon name="plus" size={10} strokeWidth={2.1} />
                  <span class="rsp-drop-label">New chat with these settings</span>
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>

      <div class="rsp-divider"></div>

      <section class="rsp-section">
        <div class="rsp-sec-head-row">
          <button
            type="button"
            class="rsp-sec-head"
            onclick={() => (sysOpen = !sysOpen)}
            aria-expanded={sysOpen}
          >
            <span class="rsp-sec-label">System prompt</span>
            <span
              class="rsp-info-ico"
              role="button"
              tabindex="-1"
              onmouseenter={e =>
                showInfoTip(
                  e,
                  'Extra instructions the model always follows in every chat, such as role, tone, or answer style.',
                  'Leave empty for default behavior, or write short rules like "Answer concisely" or "Act as a senior engineer".',
                )}
              onmouseleave={hideInfoTip}
              onclick={e => e.stopPropagation()}
              onkeydown={e => e.stopPropagation()}
            >
              <Icon name="info" size={11.5} strokeWidth={1.9} />
            </span>
            <span class="rsp-chev" class:open={sysOpen}>
              <Icon name="chevron" size={11} strokeWidth={2.1} />
            </span>
          </button>

          {#if settings.systemPrompt.trim().length > 0}
            <div class="rsp-sec-meta">
              {#if promptTokCount === null}
                <span
                  class="rsp-tok-chip is-help"
                  role="button"
                  tabindex="-1"
                  onmouseenter={e =>
                    showInfoTip(e, 'Load a model to calculate the token count for your system prompt.')}
                  onmouseleave={hideInfoTip}
                >
                  ? tok
                </span>
              {:else if promptTokExact}
                <span
                  class="rsp-tok-chip is-help"
                  role="button"
                  tabindex="-1"
                  onmouseenter={e =>
                    showInfoTip(e, 'Exact token count using the loaded model tokenizer.')}
                  onmouseleave={hideInfoTip}
                >
                  {promptTokCount} tok
                </span>
              {:else}
                <span
                  class="rsp-tok-chip is-help"
                  role="button"
                  tabindex="-1"
                  onmouseenter={e =>
                    showInfoTip(e, 'Approximate token count for the selected cloud model.')}
                  onmouseleave={hideInfoTip}
                >
                  ~{promptTokCount} tok
                </span>
              {/if}
              <button
                type="button"
                class="rsp-mini-link"
                onclick={() => setSystemPrompt('')}
              >
                Clear
              </button>
            </div>
          {/if}
        </div>

        <div class="rsp-acc" class:open={sysOpen}>
          <div class="rsp-acc-clip">
            <div class="rsp-acc-body">
              <div class="rsp-prompt-bar" bind:this={promptBarEl}>
                {#if namingPrompt}
                  <div class="rsp-inline-edit-pill">
                    <input
                      bind:this={promptTitleInputEl}
                      bind:value={promptTitleDraft}
                      type="text"
                      class="rsp-inline-input"
                      placeholder="Instruction title..."
                      maxlength="34"
                      onkeydown={e => {
                        if (e.key === 'Enter') commitPromptName();
                        if (e.key === 'Escape') namingPrompt = false;
                      }}
                      onblur={commitPromptName}
                    />
                    <button type="button" class="rsp-inline-btn" onmousedown={e => { e.preventDefault(); commitPromptName(); }} aria-label="Confirm instruction title">
                      <Icon name="check" size={10.5} strokeWidth={2.3} />
                    </button>
                  </div>
                {:else}
                  <div class="rsp-bar-row">
                    <button
                      type="button"
                      class="rsp-select-pill is-compact"
                      class:is-open={promptMenuOpen}
                      onclick={() => { presetMenuOpen = false; promptMenuOpen = !promptMenuOpen; }}
                    >
                      <span class="rsp-pill-val">
                        {activePromptObj ? activePromptObj.title : settings.systemPrompt.trim() ? derivePromptTitle(settings.systemPrompt) : 'Saved instructions'}
                      </span>
                      <span class="rsp-pill-chev" class:open={promptMenuOpen}>
                        <Icon name="chevron" size={10} strokeWidth={2.2} />
                      </span>
                    </button>
                    {#if activePromptObj}
                      <button type="button" class="rsp-pill-icon-btn is-compact" onclick={() => openNamePrompt('rename')} title="Rename instruction" aria-label="Rename instruction">
                        <Icon name="pencil" size={10.5} strokeWidth={2.0} />
                      </button>
                    {/if}
                    <button type="button" class="rsp-pill-icon-btn is-compact" onclick={() => openNamePrompt('create')} title="Save as new instruction" aria-label="Save as new instruction">
                      <Icon name="plus" size={10.5} strokeWidth={2.1} />
                    </button>
                  </div>
                {/if}

                <div class="rsp-dropdown-acc" class:open={promptMenuOpen}>
                  <div class="rsp-acc-clip">
                    <div class="rsp-dropdown-list">
                      <div class="rsp-drop-item-wrap" class:active={!settings.systemPrompt.trim()}>
                        <button type="button" class="rsp-drop-item" class:active={!settings.systemPrompt.trim()} onclick={() => { selectSavedPrompt(null); promptMenuOpen = false; }}>
                          <span class="rsp-drop-label">Empty</span>
                          {#if !settings.systemPrompt.trim()}
                            <span class="rsp-drop-check"><Icon name="check" size={10} strokeWidth={2.4} /></span>
                          {/if}
                        </button>
                      </div>
                      {#each promptsList as sp (sp.id)}
                        <div class="rsp-drop-item-wrap" class:active={$activePromptId === sp.id}>
                          <button type="button" class="rsp-drop-item" class:active={$activePromptId === sp.id} onclick={() => { selectSavedPrompt(sp.id); promptMenuOpen = false; }}>
                            <span class="rsp-drop-label">{sp.title}</span>
                            {#if $activePromptId === sp.id}
                              <span class="rsp-drop-check"><Icon name="check" size={10} strokeWidth={2.4} /></span>
                            {/if}
                          </button>
                          <button type="button" class="rsp-drop-del" onclick={e => { e.stopPropagation(); deleteSavedPrompt(sp.id); }} aria-label="Delete instruction">
                            <Icon name="close" size={9.5} strokeWidth={2.2} />
                          </button>
                        </div>
                      {/each}
                      {#if recentChatPrompts.length > 0}
                        <div class="rsp-drop-sep"></div>
                        <div class="rsp-drop-group-hdr">From other chats</div>
                        {#each recentChatPrompts as rp (rp.chatId)}
                          <div class="rsp-drop-item-wrap">
                            <button type="button" class="rsp-drop-item" onclick={() => { selectOtherChatPrompt(rp.content); promptMenuOpen = false; }}>
                              <span class="rsp-drop-label">{rp.preview}</span>
                            </button>
                          </div>
                        {/each}
                      {/if}
                    </div>
                  </div>
                </div>
              </div>

              <textarea
                class="rsp-sys-textarea"
                rows="3"
                value={settings.systemPrompt}
                oninput={e => setSystemPrompt((e.currentTarget as HTMLTextAreaElement).value)}
                placeholder="Optional instructions for every chat..."
                spellcheck="false"
              ></textarea>
            </div>
          </div>
        </div>
      </section>

      <div class="rsp-divider"></div>

      <section class="rsp-section">
        <div class="rsp-sec-head-row">
          <button
            type="button"
            class="rsp-sec-head"
            onclick={() => (samplingOpen = !samplingOpen)}
            aria-expanded={samplingOpen}
          >
            <span class="rsp-sec-label">Sampling</span>
            <span class="rsp-chev" class:open={samplingOpen}>
              <Icon name="chevron" size={11} strokeWidth={2.1} />
            </span>
          </button>

          {#if samplingModified}
            <button
              type="button"
              class="rsp-mini-link"
              onclick={resetSampling}
            >
              Reset
            </button>
          {/if}
        </div>

        <div class="rsp-acc" class:open={samplingOpen}>
          <div class="rsp-acc-clip">
            <div class="rsp-acc-body rsp-sliders">
              {#each SAMPLING_FIELDS_META as field (field.key)}
                {@const curVal = Number(settings.sampling[field.key] ?? field.min)}
                {@const sup = samplingSupport[field.key]}
                <div class="rsp-slider-row" class:is-unsupported={!sup.supported}>
                  <div class="rsp-slider-top">
                    <span class="rsp-param-left">
                      <span
                        class="rsp-param-name"
                        role="button"
                        tabindex="-1"
                        title={sup.supported ? 'Double-click to reset' : undefined}
                        ondblclick={() => sup.supported && resetSamplingParam(field.key)}
                      >
                        {field.label}
                      </span>
                      <span
                        class="rsp-info-ico"
                        role="note"
                        onmouseenter={e =>
                          showInfoTip(
                            e,
                            !sup.supported && sup.tooltipReason
                              ? `${field.description} — ${sup.tooltipReason}`
                              : field.description,
                            field.recommendation,
                          )}
                        onmouseleave={hideInfoTip}
                      >
                        <Icon name="info" size={11} strokeWidth={1.9} />
                      </span>
                    </span>
                    <span
                      class="rsp-param-val"
                      role="button"
                      tabindex="-1"
                      title={sup.supported ? 'Double-click to reset' : undefined}
                      ondblclick={() => sup.supported && resetSamplingParam(field.key)}
                    >
                      {formatSamplingVal(curVal, field.decimals, field.offValue)}
                    </span>
                  </div>
                  <input
                    type="range"
                    class="rsp-range"
                    min={field.min}
                    max={field.max}
                    step={field.step}
                    value={curVal}
                    disabled={!sup.supported}
                    style="--pct: {sliderPct(curVal, field.min, field.max)};"
                    oninput={e =>
                      setSamplingParam(
                        field.key,
                        Number((e.currentTarget as HTMLInputElement).value) as never,
                      )}
                    aria-label={field.label}
                  />
                  {#if !sup.supported && sup.reason}
                    <div class="rsp-unsupported-note" transition:slide={{ duration: 200 }}>
                      {sup.reason}
                    </div>
                  {/if}
                </div>
              {/each}

              <div class="rsp-slider-row" class:is-unsupported={!samplingSupport.max_tokens.supported}>
                <div class="rsp-slider-top">
                  <span class="rsp-param-left">
                    <span
                      class="rsp-param-name"
                      role="button"
                      tabindex="-1"
                      title={samplingSupport.max_tokens.supported ? 'Double-click to reset' : undefined}
                      ondblclick={() => samplingSupport.max_tokens.supported && resetSamplingParam('max_tokens')}
                    >
                      Max Tokens
                    </span>
                    <span
                      class="rsp-info-ico"
                      role="note"
                      onmouseenter={e =>
                        showInfoTip(
                          e,
                          !samplingSupport.max_tokens.supported && samplingSupport.max_tokens.tooltipReason
                            ? `Sets the maximum length of a single reply before the model stops. — ${samplingSupport.max_tokens.tooltipReason}`
                            : 'Sets the maximum length of a single reply before the model stops.',
                          'Leave on Max so the model can finish long answers and code blocks naturally. Lower only if you want short replies.',
                        )}
                      onmouseleave={hideInfoTip}
                    >
                      <Icon name="info" size={11} strokeWidth={1.9} />
                    </span>
                  </span>
                  <span
                    class="rsp-param-val"
                    role="button"
                    tabindex="-1"
                    title={samplingSupport.max_tokens.supported ? 'Double-click to reset' : undefined}
                    ondblclick={() => samplingSupport.max_tokens.supported && resetSamplingParam('max_tokens')}
                  >
                    {formatMaxTokens(settings.sampling.max_tokens)}
                  </span>
                </div>
                <input
                  type="range"
                  class="rsp-range"
                  min={256}
                  max={maxTokensLimit}
                  step={256}
                  value={maxTokensSliderVal}
                  disabled={!samplingSupport.max_tokens.supported}
                  style="--pct: {sliderPct(maxTokensSliderVal, 256, maxTokensLimit)};"
                  oninput={handleMaxTokensInput}
                  aria-label="Max Tokens"
                />
                {#if !samplingSupport.max_tokens.supported && samplingSupport.max_tokens.reason}
                  <div class="rsp-unsupported-note" transition:slide={{ duration: 200 }}>
                    {samplingSupport.max_tokens.reason}
                  </div>
                {/if}
              </div>
            </div>
          </div>
        </div>
      </section>

      <div class="rsp-divider"></div>

      <section class="rsp-section">
        <div class="rsp-sec-head-row">
          <button
            type="button"
            class="rsp-sec-head"
            onclick={() => (toolsOpen = !toolsOpen)}
            aria-expanded={toolsOpen}
          >
            <span class="rsp-sec-label">Tools</span>
            <span
              class="rsp-info-ico"
              role="button"
              tabindex="-1"
              onmouseenter={e =>
                showInfoTip(
                  e,
                  'Built-in abilities the model can use in chat. Turning tools off removes them from the prompt and saves tokens.',
                )}
              onmouseleave={hideInfoTip}
              onclick={e => e.stopPropagation()}
              onkeydown={e => e.stopPropagation()}
            >
              <Icon name="info" size={11.5} strokeWidth={1.9} />
            </span>
            <span class="rsp-chev" class:open={toolsOpen}>
              <Icon name="chevron" size={11} strokeWidth={2.1} />
            </span>
          </button>

          <button
            type="button"
            class="rsp-switch"
            class:active={masterActive}
            onclick={e => {
              e.stopPropagation();
              toggleMasterTools(wsGlobalEnabled);
            }}
            role="switch"
            aria-checked={masterActive}
            aria-label="Toggle all tools"
          ></button>
        </div>

        <div class="rsp-acc" class:open={toolsOpen}>
          <div class="rsp-acc-clip">
            <div class="rsp-acc-body rsp-tools-list">
              {#each CHAT_TOOLS_META as tool (tool.id)}
                {@const lockedOff = tool.isWeb && !wsGlobalEnabled}
                {@const isOn = isToolEffectivelyEnabled(tool.id, settings, wsGlobalEnabled, oneShot)}
                {@const isOneShotOnly = isToolArmedByOneShotOnly(tool.id, settings, wsGlobalEnabled, oneShot)}
                <div
                  class="rsp-tool-row"
                  class:is-dim={!isOn || lockedOff}
                  class:is-locked={lockedOff}
                >
                  <span class="rsp-tool-left">
                    <span class="rsp-tool-ico">
                      <Icon name={toolIcon(tool.id)} size={12.5} strokeWidth={1.85} />
                    </span>
                    <span class="rsp-tool-name">{tool.label}</span>
                    {#if isOneShotOnly}
                      <span
                        class="rsp-oneshot-badge"
                        title="Temporarily enabled for this message only"
                      >
                        1×
                      </span>
                    {/if}
                    <span
                      class="rsp-info-ico"
                      role="note"
                      onmouseenter={e =>
                        showInfoTip(
                          e,
                          lockedOff
                            ? `${tool.description} (Web search is turned off in Settings -> General.)`
                            : tool.description,
                        )}
                      onmouseleave={hideInfoTip}
                    >
                      <Icon name="info" size={11} strokeWidth={1.9} />
                    </span>
                  </span>

                  <button
                    type="button"
                    class="rsp-switch rsp-switch-sm"
                    class:active={isOn}
                    class:is-oneshot={isOneShotOnly}
                    disabled={lockedOff}
                    onclick={() => toggleSingleTool(tool.id, wsGlobalEnabled)}
                    role="switch"
                    aria-checked={isOn}
                    aria-label="Toggle {tool.label}"
                  ></button>
                </div>
              {/each}
            </div>
          </div>
        </div>
      </section>
    </div>
  </div>
</aside>

{#if tipData && open}
  <div
    class="rsp-float-tip"
    style="top: {tipData.top}px; right: {tipData.right}px;"
    role="tooltip"
  >
    <div class="rsp-float-tip-main">{tipData.text}</div>
    {#if tipData.tip}
      <div class="rsp-float-tip-div"></div>
      <div class="rsp-float-tip-sub">{tipData.tip}</div>
    {/if}
  </div>
{/if}

<style>
  .right-settings-panel {
    position: relative;
    width: var(--frame-r, 5px);
    min-width: 0;
    flex-shrink: 0;
    height: 100%;
    background: transparent !important;
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    overflow: hidden !important;
    contain: layout style;
    z-index: 100;
    transition: width 280ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .right-settings-panel.is-open {
    width: 264px;
    transition: width 320ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .rsp-inner {
    width: 264px;
    height: 100%;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    contain: layout style;
    opacity: 0;
    visibility: hidden;
    transform: translate3d(8px, 0, 0);
    transition:
      opacity 140ms ease,
      transform 160ms ease,
      visibility 0s linear 160ms;
  }

  .right-settings-panel.is-open .rsp-inner {
    opacity: 1;
    visibility: visible;
    transform: translate3d(0, 0, 0);
    transition:
      opacity 240ms cubic-bezier(0.22, 1, 0.36, 1) 70ms,
      transform 260ms cubic-bezier(0.22, 1, 0.36, 1) 70ms,
      visibility 0s linear 0s;
  }

  .rsp-header {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: calc(var(--island-h, 29px) + 9px) 48px 10px 14px;
    min-height: 28px;
    box-sizing: content-box;
    flex-shrink: 0;
  }

  .rsp-title {
    font-size: 13px;
    font-weight: 700;
    letter-spacing: -0.02em;
    color: var(--shell-text, var(--text));
    line-height: 28px;
    white-space: nowrap;
  }

  .rsp-reset-all {
    width: 20px;
    height: 20px;
    border: none;
    outline: none;
    border-radius: 6px;
    background: transparent;
    color: var(--shell-text-faint, var(--text-faint));
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition:
      background-color 150ms ease,
      color 150ms ease,
      transform 220ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .rsp-reset-all:hover {
    background: var(--shell-hover, rgba(255, 255, 255, 0.1));
    color: var(--shell-text, var(--text));
    transform: rotate(-45deg);
  }

  .rsp-reset-all:active {
    transform: rotate(-90deg) scale(0.92);
  }

  .rsp-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 2px 10px 18px 14px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    --scroll-fade-top: 0px;
    --scroll-fade-bot: 0px;
    -webkit-mask-image: linear-gradient(
      to bottom,
      transparent 0px,
      rgba(0, 0, 0, 0.35) calc(var(--scroll-fade-top) * 0.42),
      #000 var(--scroll-fade-top),
      #000 calc(100% - var(--scroll-fade-bot)),
      rgba(0, 0, 0, 0.35) calc(100% - var(--scroll-fade-bot) * 0.42),
      transparent 100%
    );
    mask-image: linear-gradient(
      to bottom,
      transparent 0px,
      rgba(0, 0, 0, 0.35) calc(var(--scroll-fade-top) * 0.42),
      #000 var(--scroll-fade-top),
      #000 calc(100% - var(--scroll-fade-bot)),
      rgba(0, 0, 0, 0.35) calc(100% - var(--scroll-fade-bot) * 0.42),
      transparent 100%
    );
    transition:
      --scroll-fade-top 280ms cubic-bezier(0.16, 1, 0.3, 1),
      --scroll-fade-bot 280ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .rsp-scroll.fade-top {
    --scroll-fade-top: 28px;
  }

  .rsp-scroll.fade-bot {
    --scroll-fade-bot: 34px;
  }

  .rsp-scroll::-webkit-scrollbar {
    width: 4px;
  }

  .rsp-scroll::-webkit-scrollbar-track {
    background: transparent;
  }

  .rsp-scroll::-webkit-scrollbar-thumb {
    background: rgba(255, 255, 255, 0.14);
    border-radius: 999px;
  }

  .rsp-scroll::-webkit-scrollbar-thumb:hover {
    background: rgba(255, 255, 255, 0.28);
  }

  :global(.light-theme) .rsp-scroll::-webkit-scrollbar-thumb {
    background: rgba(0, 0, 0, 0.16);
  }

  :global(.light-theme) .rsp-scroll::-webkit-scrollbar-thumb:hover {
    background: rgba(0, 0, 0, 0.3);
  }

  .rsp-divider {
    height: 1px;
    background: var(--shell-hover, rgba(255, 255, 255, 0.08));
    margin: 2px 0;
    flex-shrink: 0;
  }

  .rsp-section {
    display: flex;
    flex-direction: column;
    gap: 5px;
    flex-shrink: 0;
  }

  .rsp-sec-head-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    min-height: 22px;
  }

  .rsp-sec-head {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    border: none;
    outline: none;
    background: transparent;
    padding: 2px 0;
    cursor: pointer;
    color: var(--shell-text-faint, var(--text-faint));
    transition: color 160ms ease;
  }

  .rsp-sec-head:hover {
    color: var(--shell-text, var(--text));
  }

  .rsp-sec-label {
    font-size: 11px;
    font-weight: 650;
    letter-spacing: -0.01em;
    color: inherit;
  }

  .rsp-chev {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    opacity: 0.7;
    transform: rotate(-90deg);
    transition: transform 240ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .rsp-chev.open {
    transform: rotate(0deg);
  }

  .rsp-sec-meta {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .rsp-tok-chip {
    font-family: var(--font-mono);
    font-size: 9.5px;
    font-weight: 600;
    color: var(--shell-text-faint, var(--text-faint));
    font-variant-numeric: tabular-nums;
  }

  .rsp-tok-chip.is-help {
    cursor: help;
  }

  .rsp-mini-link {
    border: none;
    outline: none;
    background: transparent;
    padding: 1px 5px;
    border-radius: 6px;
    font-family: var(--font-sans);
    font-size: 10.5px;
    font-weight: 600;
    color: var(--shell-text-faint, var(--text-faint));
    cursor: pointer;
    transition: background-color 140ms ease, color 140ms ease;
  }

  .rsp-mini-link:hover {
    background: var(--shell-hover, rgba(255, 255, 255, 0.1));
    color: var(--shell-text, var(--text));
  }

  .rsp-acc {
    display: grid;
    grid-template-rows: 0fr;
    opacity: 0;
    transition:
      grid-template-rows 300ms cubic-bezier(0.22, 1, 0.36, 1),
      opacity 220ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .rsp-acc.open {
    grid-template-rows: 1fr;
    opacity: 1;
  }

  .rsp-acc-clip {
    overflow: hidden;
    min-height: 0;
  }

  .rsp-acc-body {
    padding: 2px 0 4px;
    transform: translateY(-4px);
    transition: transform 280ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .rsp-acc.open .rsp-acc-body {
    transform: translateY(0);
  }

  .rsp-sys-textarea {
    width: 100%;
    min-height: 66px;
    max-height: 150px;
    padding: 9px 11px;
    border: none;
    outline: none;
    border-radius: 13px;
    background: var(--shell-hover, rgba(255, 255, 255, 0.08));
    color: var(--shell-text, var(--text));
    font-family: var(--font-sans);
    font-size: 11.5px;
    line-height: 1.45;
    resize: vertical;
    box-sizing: border-box;
    user-select: text;
    transition: background-color 180ms ease;
  }

  .rsp-sys-textarea:focus {
    background: var(--shell-active, rgba(255, 255, 255, 0.13));
  }

  .rsp-sys-textarea::placeholder {
    color: var(--shell-text-faint, var(--text-faint));
    opacity: 0.8;
  }

  .rsp-sliders {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .rsp-slider-row {
    display: flex;
    flex-direction: column;
    gap: 5px;
    transition: opacity 220ms ease;
  }

  .rsp-slider-row.is-unsupported {
    opacity: 0.42;
  }

  .rsp-slider-row.is-unsupported .rsp-range {
    cursor: not-allowed;
    opacity: 0.7;
  }

  .rsp-slider-row.is-unsupported .rsp-range::-webkit-slider-thumb {
    cursor: not-allowed;
    box-shadow: none;
    transform: scale(0.9);
  }

  .rsp-unsupported-note {
    font-size: 9.5px;
    font-weight: 550;
    line-height: 1.25;
    color: var(--shell-text-faint, var(--text-faint));
    letter-spacing: -0.01em;
    margin-top: -1px;
  }

  .rsp-slider-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .rsp-param-left {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }

  .rsp-param-name {
    font-size: 11.5px;
    font-weight: 550;
    color: var(--shell-text-dim, var(--text-dim));
    letter-spacing: -0.01em;
    white-space: nowrap;
    cursor: default;
    transition: color 150ms ease;
  }

  .rsp-slider-row:hover .rsp-param-name {
    color: var(--shell-text, var(--text));
  }

  .rsp-param-val {
    font-family: var(--font-mono);
    font-size: 10.5px;
    font-weight: 650;
    font-variant-numeric: tabular-nums;
    color: var(--shell-text, var(--text));
    cursor: default;
    user-select: none;
  }

  .rsp-info-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 15px;
    height: 15px;
    color: var(--shell-text-faint, var(--text-faint));
    opacity: 0.45;
    cursor: help;
    flex-shrink: 0;
    transition: opacity 150ms ease, color 150ms ease, transform 150ms ease;
  }

  .rsp-slider-row:hover .rsp-info-ico,
  .rsp-tool-row:hover .rsp-info-ico,
  .rsp-sec-head:hover .rsp-info-ico,
  .rsp-info-ico:hover {
    opacity: 0.95;
    color: var(--shell-text, var(--text));
  }

  .rsp-info-ico:hover {
    transform: scale(1.1);
  }

  .rsp-range {
    -webkit-appearance: none;
    appearance: none;
    width: 100%;
    height: 3px;
    border-radius: 999px;
    outline: none;
    cursor: pointer;
    background: linear-gradient(
      to right,
      var(--shell-text, #f2f2f2) 0%,
      var(--shell-text, #f2f2f2) var(--pct, 0%),
      var(--shell-hover, rgba(255, 255, 255, 0.14)) var(--pct, 0%),
      var(--shell-hover, rgba(255, 255, 255, 0.14)) 100%
    );
    transition: height 160ms ease;
  }

  .rsp-range::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 11px;
    height: 11px;
    border-radius: 50%;
    background: var(--shell-text, #ffffff);
    border: none;
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.35);
    cursor: pointer;
    transition:
      transform 200ms cubic-bezier(0.34, 1.45, 0.5, 1),
      box-shadow 180ms ease;
  }

  .rsp-range:hover::-webkit-slider-thumb {
    transform: scale(1.18);
  }

  .rsp-range:active::-webkit-slider-thumb {
    transform: scale(1.26);
  }

  .rsp-tools-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .rsp-tool-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    height: 29px;
    padding: 0 6px;
    margin: 0 -6px;
    border-radius: 10px;
    transition:
      background-color 150ms ease,
      opacity 220ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .rsp-tool-row:hover {
    background: var(--shell-hover, rgba(255, 255, 255, 0.08));
  }

  .rsp-tool-row.is-dim {
    opacity: 0.52;
  }

  .rsp-tool-row.is-dim:hover {
    opacity: 0.85;
  }

  .rsp-tool-row.is-locked {
    opacity: 0.38;
  }

  .rsp-tool-left {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .rsp-tool-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 15px;
    height: 15px;
    color: var(--shell-text-dim, var(--text-dim));
    flex-shrink: 0;
  }

  .rsp-tool-name {
    font-size: 11.5px;
    font-weight: 550;
    color: var(--shell-text, var(--text));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .rsp-oneshot-badge {
    font-family: var(--font-mono);
    font-size: 9px;
    font-weight: 700;
    line-height: 1;
    padding: 2px 5px;
    border-radius: 999px;
    background: rgba(96, 165, 250, 0.2);
    color: #60a5fa;
    flex-shrink: 0;
    animation: oneshotPop 240ms cubic-bezier(0.34, 1.45, 0.5, 1) both;
  }

  :global(.light-theme) .rsp-oneshot-badge {
    background: rgba(37, 99, 235, 0.14);
    color: #2563eb;
  }

  @keyframes oneshotPop {
    0% {
      opacity: 0;
      transform: scale(0.75);
    }
    100% {
      opacity: 1;
      transform: scale(1);
    }
  }

  .rsp-switch {
    position: relative;
    width: 28px;
    height: 16px;
    border-radius: 999px;
    border: none;
    outline: none;
    padding: 0;
    background: var(--shell-active, rgba(255, 255, 255, 0.16));
    cursor: pointer;
    flex-shrink: 0;
    transition:
      background-color 220ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 120ms ease;
  }

  .rsp-switch:disabled {
    cursor: not-allowed;
    opacity: 0.45;
  }

  .rsp-switch:active:not(:disabled) {
    transform: scale(0.93);
  }

  .rsp-switch.active {
    background: var(--shell-text, #f5f5f5);
  }

  .rsp-switch.is-oneshot.active {
    background: #60a5fa;
  }

  :global(.light-theme) .rsp-switch.is-oneshot.active {
    background: #2563eb;
  }

  .rsp-switch::after {
    content: '';
    position: absolute;
    top: 2px;
    left: 2px;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--shell-text, #ffffff);
    opacity: 0.72;
    transition:
      transform 260ms cubic-bezier(0.34, 1.4, 0.5, 1),
      background-color 200ms ease,
      opacity 180ms ease;
  }

  .rsp-switch.active::after {
    transform: translateX(12px);
    background: var(--shell-bg, #111111);
    opacity: 1;
  }

  .rsp-switch.is-oneshot.active::after {
    background: #ffffff;
  }

  .rsp-switch-sm {
    width: 26px;
    height: 15px;
  }

  .rsp-switch-sm::after {
    width: 11px;
    height: 11px;
  }

  .rsp-switch-sm.active::after {
    transform: translateX(11px);
  }

  .rsp-float-tip {
    position: fixed;
    transform: translateY(-50%);
    width: 252px;
    padding: 10px 12px;
    border-radius: 14px;
    background: rgba(18, 18, 18, 0.96);
    color: #f0f0f0;
    font-family: var(--font-sans);
    font-size: 11px;
    font-weight: 500;
    line-height: 1.45;
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.65);
    backdrop-filter: blur(20px);
    -webkit-backdrop-filter: blur(20px);
    pointer-events: none;
    z-index: 99999;
    animation: rspTipIn 180ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  .rsp-float-tip-div {
    height: 1px;
    background: rgba(255, 255, 255, 0.09);
    margin: 7px 0;
  }

  .rsp-float-tip-sub {
    opacity: 0.85;
  }

  :global(.light-theme) .rsp-float-tip {
    background: rgba(252, 252, 252, 0.97);
    color: #161616;
    box-shadow: 0 12px 30px rgba(0, 0, 0, 0.16);
  }

  :global(.light-theme) .rsp-float-tip-div {
    background: rgba(0, 0, 0, 0.08);
  }

  @keyframes rspTipIn {
    0% {
      opacity: 0;
      filter: blur(4px);
      transform: translateY(-50%) translateX(5px) scale(0.96);
    }
    100% {
      opacity: 1;
      filter: blur(0px);
      transform: translateY(-50%) translateX(0) scale(1);
    }
  }

  .rsp-preset-bar,
  .rsp-prompt-bar {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-bottom: 4px;
    flex-shrink: 0;
  }

  .rsp-bar-row {
    display: flex;
    align-items: center;
    gap: 4px;
    width: 100%;
  }

  .rsp-select-pill {
    flex: 1;
    min-width: 0;
    height: 26px;
    padding: 0 9px 0 10px;
    border: none;
    outline: none;
    border-radius: 11px;
    background: var(--shell-hover, rgba(255, 255, 255, 0.08));
    color: var(--shell-text, var(--text));
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    font-family: var(--font-sans);
    transition: background-color 180ms ease, transform 160ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .rsp-select-pill.is-compact {
    height: 24px;
    border-radius: 10px;
    padding: 0 8px 0 9px;
  }

  .rsp-select-pill:hover,
  .rsp-select-pill.is-open {
    background: var(--shell-active, rgba(255, 255, 255, 0.14));
  }

  .rsp-select-pill:active {
    transform: scale(0.985);
  }

  .rsp-pill-tag {
    font-size: 10px;
    font-weight: 600;
    color: var(--shell-text-faint, var(--text-faint));
    flex-shrink: 0;
  }

  .rsp-pill-val {
    flex: 1;
    min-width: 0;
    font-size: 11px;
    font-weight: 600;
    color: var(--shell-text, var(--text));
    text-align: left;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .rsp-pill-chev {
    display: inline-flex;
    color: var(--shell-text-faint, var(--text-faint));
    flex-shrink: 0;
    transition: transform 260ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .rsp-pill-chev.open {
    transform: rotate(180deg);
  }

  .rsp-pill-icon-btn {
    width: 26px;
    height: 26px;
    border: none;
    outline: none;
    border-radius: 10px;
    background: var(--shell-hover, rgba(255, 255, 255, 0.08));
    color: var(--shell-text-dim, var(--text-dim));
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
    transition:
      background-color 160ms ease,
      color 160ms ease,
      transform 180ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .rsp-pill-icon-btn.is-compact {
    width: 24px;
    height: 24px;
    border-radius: 9px;
  }

  .rsp-pill-icon-btn:hover {
    background: var(--shell-active, rgba(255, 255, 255, 0.15));
    color: var(--shell-text, var(--text));
    transform: scale(1.05);
  }

  .rsp-pill-icon-btn:active {
    transform: scale(0.92);
  }

  .rsp-inline-edit-pill {
    display: flex;
    align-items: center;
    gap: 4px;
    width: 100%;
    height: 26px;
    padding: 0 4px 0 10px;
    border-radius: 11px;
    background: var(--shell-active, rgba(255, 255, 255, 0.14));
    box-sizing: border-box;
    animation: rspInlinePop 220ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  @keyframes rspInlinePop {
    from {
      opacity: 0;
      filter: blur(2px);
      transform: scale(0.96);
    }
    to {
      opacity: 1;
      filter: blur(0px);
      transform: scale(1);
    }
  }

  .rsp-inline-input {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: none;
    outline: none;
    background: transparent;
    color: var(--shell-text, var(--text));
    font-family: var(--font-sans);
    font-size: 11px;
    font-weight: 550;
  }

  .rsp-inline-input::placeholder {
    color: var(--shell-text-faint, var(--text-faint));
  }

  .rsp-inline-btn {
    width: 19px;
    height: 19px;
    border: none;
    outline: none;
    border-radius: 7px;
    background: var(--shell-text, #ffffff);
    color: var(--shell-bg, #111111);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
    transition: transform 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .rsp-inline-btn:hover {
    transform: scale(1.06);
  }

  .rsp-inline-btn:active {
    transform: scale(0.92);
  }

  .rsp-dropdown-acc {
    display: grid;
    grid-template-rows: 0fr;
    opacity: 0;
    transition:
      grid-template-rows 280ms cubic-bezier(0.22, 1, 0.36, 1),
      opacity 220ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .rsp-dropdown-acc.open {
    grid-template-rows: 1fr;
    opacity: 1;
  }

  .rsp-dropdown-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 5px;
    margin-top: 2px;
    border-radius: 13px;
    background: var(--shell-hover, rgba(255, 255, 255, 0.07));
    max-height: 175px;
    overflow-y: auto;
    scrollbar-width: thin;
    transform: translateY(-4px) scale(0.985);
    filter: blur(2px);
    transition:
      transform 260ms cubic-bezier(0.22, 1, 0.36, 1),
      filter 220ms ease;
  }

  .rsp-dropdown-acc.open .rsp-dropdown-list {
    transform: translateY(0) scale(1);
    filter: blur(0px);
  }

  .rsp-drop-item-wrap {
    display: flex;
    align-items: center;
    border-radius: 9px;
    transition: background-color 150ms ease;
  }

  .rsp-drop-item-wrap:hover,
  .rsp-drop-item-wrap.active {
    background: var(--shell-active, rgba(255, 255, 255, 0.12));
  }

  .rsp-drop-item {
    flex: 1;
    min-width: 0;
    height: 24px;
    padding: 0 8px;
    border: none;
    outline: none;
    border-radius: 9px;
    background: transparent;
    color: var(--shell-text-dim, var(--text-dim));
    font-family: var(--font-sans);
    font-size: 11px;
    font-weight: 550;
    display: flex;
    align-items: center;
    gap: 5px;
    text-align: left;
    cursor: pointer;
    transition: color 150ms ease;
  }

  .rsp-drop-item:hover,
  .rsp-drop-item.active {
    color: var(--shell-text, var(--text));
  }

  .rsp-drop-action {
    color: var(--shell-text, var(--text));
    font-weight: 600;
  }

  .rsp-drop-label {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .rsp-drop-check {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--shell-text, var(--text));
    opacity: 0.85;
    flex-shrink: 0;
  }

  .rsp-drop-del {
    width: 18px;
    height: 18px;
    margin-right: 3px;
    border: none;
    outline: none;
    border-radius: 6px;
    background: transparent;
    color: var(--shell-text-faint, var(--text-faint));
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    opacity: 0;
    flex-shrink: 0;
    transition:
      opacity 150ms ease,
      background-color 150ms ease,
      color 150ms ease,
      transform 150ms ease;
  }

  .rsp-drop-item-wrap:hover .rsp-drop-del {
    opacity: 1;
  }

  .rsp-drop-del:hover {
    background: rgba(255, 85, 102, 0.18);
    color: #ff5566;
    transform: scale(1.06);
  }

  .rsp-drop-sep {
    height: 1px;
    background: var(--shell-hover, rgba(255, 255, 255, 0.1));
    margin: 2px 4px;
  }

  .rsp-drop-group-hdr {
    font-size: 9.5px;
    font-weight: 650;
    color: var(--shell-text-faint, var(--text-faint));
    padding: 2px 8px 1px;
  }
</style>
