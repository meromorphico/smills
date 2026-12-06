<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte';
  import { fly, slide, fade } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { currentView } from '../stores/config';
  import { engine, models, loadedCtx, refreshLibrary } from '../stores/engine';
  import { fetchHardwareInfo } from '../stores/hardware';
  import {
    openaiStatus,
    openaiConfig,
    openaiLogs,
    openaiError,
    loadOpenAiConfig,
    saveOpenAiConfig,
    regenerateApiKey,
    refreshOpenAiStatus,
    startOpenAiServer,
    stopOpenAiServer,
    testOpenAiServer,
    clearOpenAiLogs,
    initOpenAiLogs,
    fmtStamp,
    type OpenAiConfig,
    type PingResult,
  } from '../stores/openai';
  import Icon from './Icon.svelte';
  import type { VramEstimate } from '../types';

  let busy = $state(false);
  let testing = $state(false);
  let pingBadge = $state<PingResult | null>(null);
  let pingTimer: ReturnType<typeof setTimeout> | null = null;

  let configOpen = $state(false);
  let revealKey = $state(false);
  let portInput = $state('1234');
  let restartHint = $state(false);

  let midTab = $state<'endpoints' | 'connect'>('endpoints');
  let connectClient = $state<'claude' | 'codex' | 'cursor' | 'python' | 'node' | 'curl'>('claude');

  let logFilter = $state<'all' | 'requests' | 'errors'>('all');
  let expandedLogKeys = $state<Record<number, boolean>>({});

  let copiedKey = $state<string | null>(null);
  let copyTimer: ReturnType<typeof setTimeout> | null = null;
  let poll: ReturnType<typeof setInterval> | null = null;
  let logsEl = $state<HTMLDivElement>();

  const running = $derived($openaiStatus.running);
  const activePort = $derived($openaiStatus.port ?? $openaiConfig.port ?? 1234);
  const runningModel = $derived($engine.running_model ?? $openaiStatus.loaded_model);
  const runningFile = $derived($models.find(m => m.file_name === runningModel) ?? null);

  const displayHost = $derived(
    $openaiConfig.bind_lan && $openaiStatus.lan_ip ? $openaiStatus.lan_ip : 'localhost',
  );
  const baseUrl = $derived(`http://${displayHost}:${activePort}/v1`);
  const baseRoot = $derived(`http://${displayHost}:${activePort}`);

  let vramMb = $state<number | null>(null);
  const estCache = new Map<string, number>();

  $effect(() => {
    const file = runningModel;
    const ctx = $loadedCtx;
    if (!file) {
      vramMb = null;
      return;
    }
    const ck = `${file}:${ctx}`;
    const hit = estCache.get(ck);
    if (hit != null) {
      vramMb = hit;
      return;
    }
    vramMb = null;
    import('@tauri-apps/api/core')
      .then(({ invoke }) =>
        invoke<VramEstimate>('estimate_vram', { fileName: file, ctx, batch: 256 }),
      )
      .then(est => {
        estCache.set(ck, est.total_mb);
        if (runningModel === file) vramMb = est.total_mb;
      })
      .catch(() => {});
  });

  function fmtMb(mb: number): string {
    return mb >= 1024 ? `${(mb / 1024).toFixed(1)} GB` : `${Math.round(mb)} MB`;
  }

  function fmtDur(ms: number): string {
    return ms < 1000 ? `${ms} ms` : `${(ms / 1000).toFixed(ms < 10000 ? 2 : 1)} s`;
  }

  function fmtTokens(n: number): string {
    return n >= 1000 ? `${(n / 1000).toFixed(1)}k` : `${n}`;
  }

  const memValue = $derived(
    runningModel
      ? vramMb != null
        ? fmtMb(vramMb)
        : runningFile
          ? `${fmtMb(runningFile.size_mb)}`
          : '—'
      : '—',
  );

  const endpoints = $derived([
    { group: 'OpenAI', method: 'GET', path: '/v1/models', url: `${baseRoot}/v1/models`, tag: '' },
    { group: 'OpenAI', method: 'POST', path: '/v1/chat/completions', url: `${baseRoot}/v1/chat/completions`, tag: 'Chat & Agents' },
    { group: 'OpenAI', method: 'POST', path: '/v1/responses', url: `${baseRoot}/v1/responses`, tag: 'Codex CLI' },
    { group: 'OpenAI', method: 'POST', path: '/v1/completions', url: `${baseRoot}/v1/completions`, tag: 'FIM / Legacy' },
    { group: 'OpenAI', method: 'POST', path: '/v1/embeddings', url: `${baseRoot}/v1/embeddings`, tag: 'RAG' },
    { group: 'Anthropic', method: 'POST', path: '/v1/messages', url: `${baseRoot}/v1/messages`, tag: 'Claude Code' },
    { group: 'System', method: 'GET', path: '/health', url: `${baseRoot}/health`, tag: 'Status' },
  ]);

  const snippetModel = $derived(runningModel || 'local-model');
  const snippetKey = $derived(
    $openaiConfig.require_auth && $openaiConfig.api_key ? $openaiConfig.api_key : 'smills-local',
  );

  const quickSnippet = $derived.by(() => {
    const model = snippetModel;
    const key = snippetKey;
    const root = baseRoot;
    const v1 = baseUrl;

    switch (connectClient) {
      case 'claude':
        return {
          hint: 'Recommended: enable Model Alias Fallback and load a model with 64K+ context.',
          code: `# macOS / Linux\nANTHROPIC_BASE_URL="${root}" ANTHROPIC_AUTH_TOKEN="${key}" CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 claude --model "${model}"\n\n# Windows PowerShell\n$env:ANTHROPIC_BASE_URL="${root}"; $env:ANTHROPIC_AUTH_TOKEN="${key}"; $env:CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1"; claude --model "${model}"`,
        };
      case 'codex':
        return {
          hint: 'Recommended: enable Model Alias Fallback and load a model with 64K+ context.',
          code: `# ~/.codex/config.toml\n[model_providers.smills]\nname = "Smills"\nbase_url = "${v1}"\nwire_api = "responses"\n\n[profiles.smills]\nmodel = "${model}"\nmodel_provider = "smills"\n\n# Launch\ncodex -p smills`,
        };
      case 'cursor':
        return {
          hint: 'Paste into Cursor, Cline, Continue.dev or OpenCode custom OpenAI provider',
          code: `Base URL : ${v1}\nAPI Key  : ${key}\nModel ID : ${model}`,
        };
      case 'python':
        return {
          hint: 'Official OpenAI Python SDK with streaming enabled',
          code: `from openai import OpenAI\n\nclient = OpenAI(base_url="${v1}", api_key="${key}")\nresp = client.chat.completions.create(\n    model="${model}",\n    messages=[{"role": "user", "content": "Hello from Smills!"}],\n    stream=True,\n)\nfor chunk in resp:\n    print(chunk.choices[0].delta.content or "", end="", flush=True)`,
        };
      case 'node':
        return {
          hint: 'Node.js / TypeScript OpenAI SDK',
          code: `import OpenAI from "openai";\n\nconst client = new OpenAI({ baseURL: "${v1}", apiKey: "${key}" });\nconst res = await client.chat.completions.create({\n  model: "${model}",\n  messages: [{ role: "user", content: "Hello from Smills!" }],\n});\nconsole.log(res.choices[0].message.content);`,
        };
      case 'curl':
        return {
          hint: 'Quick terminal smoke test',
          code: `curl ${v1}/chat/completions \\\n  -H "Content-Type: application/json" \\\n  -H "Authorization: Bearer ${key}" \\\n  -d '{"model":"${model}","messages":[{"role":"user","content":"Say hi in 5 words"}]}'`,
        };
    }
  });

  const filteredLogs = $derived.by(() => {
    if (logFilter === 'all') return $openaiLogs;
    if (logFilter === 'requests') return $openaiLogs.filter(l => l.kind === 'request');
    return $openaiLogs.filter(l => l.level === 'error' || (l.status != null && l.status >= 400));
  });

  const hasCustomSecurity = $derived($openaiConfig.bind_lan || $openaiConfig.require_auth);

  onMount(async () => {
    initOpenAiLogs();
    const cfg = await loadOpenAiConfig();
    portInput = String(cfg.port || 1234);
    refreshOpenAiStatus();
    refreshLibrary();
    fetchHardwareInfo();
    poll = setInterval(() => {
      refreshOpenAiStatus();
      refreshLibrary();
    }, 2500);
  });

  onDestroy(() => {
    if (poll) clearInterval(poll);
    if (copyTimer) clearTimeout(copyTimer);
    if (pingTimer) clearTimeout(pingTimer);
  });

  async function toggleServer() {
    if (busy) return;
    busy = true;
    restartHint = false;
    try {
      if (running) {
        await stopOpenAiServer();
      } else {
        const parsedPort = parseInt(portInput, 10);
        const validPort = !isNaN(parsedPort) && parsedPort >= 1024 && parsedPort <= 65535 ? parsedPort : $openaiConfig.port;
        if (validPort !== $openaiConfig.port) {
          await saveOpenAiConfig({ ...$openaiConfig, port: validPort });
        }
        await startOpenAiServer(validPort);
      }
    } finally {
      busy = false;
    }
  }

  async function restartServer() {
    if (busy) return;
    busy = true;
    restartHint = false;
    try {
      if (running) await stopOpenAiServer();
      await startOpenAiServer($openaiConfig.port);
    } finally {
      busy = false;
    }
  }

  async function updateConfigPatch(patch: Partial<OpenAiConfig>, needsRestart = false) {
    const next: OpenAiConfig = { ...$openaiConfig, ...patch };
    const saved = await saveOpenAiConfig(next);
    if (saved) {
      portInput = String(saved.port);
      if (needsRestart && running) {
        restartHint = true;
      }
    }
  }

  async function commitPort() {
    const n = parseInt(portInput.trim(), 10);
    if (isNaN(n) || n < 1024 || n > 65535) {
      portInput = String($openaiConfig.port);
      return;
    }
    if (n !== $openaiConfig.port) {
      await updateConfigPatch({ port: n }, true);
    }
  }

  async function handleTestPing() {
    if (testing || !running) return;
    testing = true;
    try {
      const res = await testOpenAiServer();
      if (res) {
        pingBadge = res;
        if (pingTimer) clearTimeout(pingTimer);
        pingTimer = setTimeout(() => (pingBadge = null), 4200);
      }
    } finally {
      testing = false;
    }
  }

  async function copy(text: string, key: string) {
    try {
      await navigator.clipboard.writeText(text);
      copiedKey = key;
      if (copyTimer) clearTimeout(copyTimer);
      copyTimer = setTimeout(() => (copiedKey = null), 1300);
    } catch {}
  }

  function toggleInspect(logKey: number) {
    expandedLogKeys[logKey] = !expandedLogKeys[logKey];
  }

  function statusClass(code: number | null): string {
    if (code == null) return '';
    if (code >= 500) return 'st-err';
    if (code >= 400) return 'st-warn';
    return 'st-ok';
  }

  let stick = $state(true);

  function onLogScroll() {
    const el = logsEl;
    if (!el) return;
    stick = el.scrollHeight - el.scrollTop - el.clientHeight < 64;
  }

  $effect(() => {
    void filteredLogs.length;
    tick().then(() => {
      const el = logsEl;
      if (el && stick) el.scrollTop = el.scrollHeight;
    });
  });

  function splitUrls(msg: string): { url: boolean; text: string }[] {
    const out: { url: boolean; text: string }[] = [];
    let last = 0;
    for (const m of msg.matchAll(/https?:\/\/\S+/g)) {
      const i = m.index ?? 0;
      if (i > last) out.push({ url: false, text: msg.slice(last, i) });
      out.push({ url: true, text: m[0] });
      last = i + m[0].length;
    }
    if (last < msg.length) out.push({ url: false, text: msg.slice(last) });
    return out;
  }
</script>

<div class="api-view">

  <header class="api-top panel liquid" style="animation-delay: 40ms">
    <div class="api-launch">
      <button
        class="api-switch"
        class:on={running}
        onclick={toggleServer}
        disabled={busy}
        aria-label={running ? 'Stop API server' : 'Start API server'}
      >
        <span class="sw-ind"></span>
        <span class="sw-opt" class:active={running}>START<span class="sw-dot"></span></span>
        <span class="sw-opt" class:active={!running}>STOP</span>
      </button>

      <div class="api-state">
        <span class="api-state-title">
          {running ? ($openaiStatus.bind_lan ? 'Listening · LAN' : 'Listening') : 'Offline'}
        </span>
        <span class="api-state-sub">
          {#if running}
            :{activePort}{$openaiStatus.target_port ? ` → engine :${$openaiStatus.target_port}` : ' · no model'}
          {:else}
            smills api · :{$openaiConfig.port}
          {/if}
        </span>
      </div>
    </div>

    <div class="api-mid">
      {#if runningModel}
        <button class="api-chip clickable" onclick={() => currentView.set('hub')} title="Manage model in Model Hub">
          <span class="api-chip-label">model</span>
          <span class="api-chip-value">{runningModel}</span>
        </button>
        <div class="api-chip">
          <span class="api-chip-label">memory</span>
          <span class="api-chip-value" class:dim={memValue === '—'}>{memValue}</span>
        </div>
        {#if $loadedCtx}
          <div class="api-chip compact">
            <span class="api-chip-label">ctx</span>
            <span class="api-chip-value">{fmtTokens($loadedCtx)}</span>
          </div>
        {/if}
      {:else}
        <button class="api-load-btn" onclick={() => currentView.set('hub')}>
          <Icon name="models" size={14} />
          Load Models
        </button>
      {/if}
    </div>

    <div class="api-actions">
      <div class="api-url">
        <code>{baseUrl}</code>
        <button
          class="api-copy"
          class:done={copiedKey === 'base'}
          onclick={() => copy(baseUrl, 'base')}
          aria-label="Copy base URL"
          title="Copy base URL"
        >
          <Icon name={copiedKey === 'base' ? 'check' : 'copy'} size={14} />
        </button>
      </div>

      <button
        class="api-pill-btn"
        class:ok={pingBadge?.ok}
        onclick={handleTestPing}
        disabled={!running || testing}
        title="Send health check ping to local server"
      >
        {#if testing}
          <span class="mini-spin"></span>
        {:else if pingBadge}
          <span class="ping-ok-dot" class:err={!pingBadge.ok}></span>
          <span>{pingBadge.latency_ms}ms</span>
        {:else}
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <polyline points="22 12 18 12 15 21 9 3 6 12 2 12" />
          </svg>
          <span>Test</span>
        {/if}
      </button>

      <button
        class="api-icon-btn"
        class:active={configOpen}
        class:has-badge={hasCustomSecurity}
        onclick={() => (configOpen = !configOpen)}
        aria-label="Server configuration"
        title="Server configuration"
      >
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <circle cx="12" cy="12" r="3" />
          <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.85 1 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" />
        </svg>
      </button>
    </div>
  </header>

  {#if configOpen}
    <section class="api-config panel liquid" transition:slide={{ duration: 260, easing: cubicOut }}>
      <div class="cfg-grid">

        <div class="cfg-field">
          <span class="cfg-label">Port</span>
          <div class="cfg-port-wrap">
            <input
              class="cfg-input port"
              type="text"
              inputmode="numeric"
              bind:value={portInput}
              onblur={commitPort}
              onkeydown={e => { if (e.key === 'Enter') commitPort(); }}
              aria-label="Server port"
            />
            <span class="cfg-hint">1024–65535</span>
          </div>
        </div>

        <div class="cfg-field">
          <span class="cfg-label">Network Binding</span>
          <div class="cfg-seg">
            <button
              class="cfg-seg-btn"
              class:active={!$openaiConfig.bind_lan}
              onclick={() => updateConfigPatch({ bind_lan: false }, true)}
            >
              Localhost
            </button>
            <button
              class="cfg-seg-btn"
              class:active={$openaiConfig.bind_lan}
              onclick={() => updateConfigPatch({ bind_lan: true }, true)}
            >
              LAN (0.0.0.0)
            </button>
          </div>
          {#if $openaiConfig.bind_lan}
            <span class="cfg-sub-note" class:warn={!$openaiConfig.require_auth}>
              {$openaiStatus.lan_ip ? `LAN IP: ${$openaiStatus.lan_ip}` : 'Listening on all interfaces'}
              {!$openaiConfig.require_auth ? ' · Recommend enabling API Key' : ''}
            </span>
          {/if}
        </div>

        <div class="cfg-field wide">
          <div class="cfg-label-row">
            <span class="cfg-label">API Key Authentication</span>
            <button
              class="cfg-toggle"
              class:on={$openaiConfig.require_auth}
              onclick={() => updateConfigPatch({ require_auth: !$openaiConfig.require_auth })}
              role="switch"
              aria-checked={$openaiConfig.require_auth}
              aria-label="Require API Key"
            >
              <span class="cfg-knob"></span>
            </button>
          </div>
          {#if $openaiConfig.require_auth}
            <div class="cfg-key-row" transition:slide={{ duration: 180, easing: cubicOut }}>
              <code class="cfg-key-val">
                {revealKey
                  ? ($openaiConfig.api_key || 'generating...')
                  : ($openaiConfig.api_key ? `${$openaiConfig.api_key.slice(0, 14)}••••••••••••` : '—')}
              </code>
              <button class="cfg-mini-btn" onclick={() => (revealKey = !revealKey)}>
                {revealKey ? 'Hide' : 'Show'}
              </button>
              <button class="cfg-mini-btn" onclick={() => regenerateApiKey()}>
                Rotate
              </button>
              <button
                class="api-copy sm"
                class:done={copiedKey === 'apikey'}
                onclick={() => copy($openaiConfig.api_key, 'apikey')}
                aria-label="Copy API key"
              >
                <Icon name={copiedKey === 'apikey' ? 'check' : 'copy'} size={13} />
              </button>
            </div>
          {:else}
            <span class="cfg-sub-note">Accepts Bearer & x-api-key headers without verification</span>
          {/if}
        </div>
      </div>

      <div class="cfg-switches">
        <label class="cfg-pill-toggle" class:on={$openaiConfig.cors}>
          <input
            type="checkbox"
            checked={$openaiConfig.cors}
            onchange={() => updateConfigPatch({ cors: !$openaiConfig.cors })}
          />
          <span class="pill-dot"></span>
          <span>CORS</span>
        </label>

        <label class="cfg-pill-toggle" class:on={$openaiConfig.alias_fallback} title="Automatically map unknown model names (e.g. claude-sonnet, gpt-5) to the loaded model">
          <input
            type="checkbox"
            checked={$openaiConfig.alias_fallback}
            onchange={() => updateConfigPatch({ alias_fallback: !$openaiConfig.alias_fallback })}
          />
          <span class="pill-dot"></span>
          <span>Model Alias Fallback</span>
        </label>

        <label class="cfg-pill-toggle" class:on={$openaiConfig.auto_start}>
          <input
            type="checkbox"
            checked={$openaiConfig.auto_start}
            onchange={() => updateConfigPatch({ auto_start: !$openaiConfig.auto_start })}
          />
          <span class="pill-dot"></span>
          <span>Auto-Start</span>
        </label>

        <label class="cfg-pill-toggle" class:on={$openaiConfig.log_bodies}>
          <input
            type="checkbox"
            checked={$openaiConfig.log_bodies}
            onchange={() => updateConfigPatch({ log_bodies: !$openaiConfig.log_bodies })}
          />
          <span class="pill-dot"></span>
          <span>Inspect Bodies</span>
        </label>

        {#if restartHint && running}
          <button class="cfg-restart-btn" onclick={restartServer} transition:fade={{ duration: 150 }}>
            Apply & Restart Server
          </button>
        {/if}
      </div>
    </section>
  {/if}

  {#if $openaiError}
    <div class="api-error" role="alert" transition:slide={{ duration: 180 }}>
      <Icon name="alert" size={14} />
      <span>{$openaiError}</span>
    </div>
  {/if}

  <section class="api-eps panel liquid" style="animation-delay: 85ms">
    <div class="api-eps-head">
      <div class="api-tabs">
        <button
          class="api-tab"
          class:active={midTab === 'endpoints'}
          onclick={() => (midTab = 'endpoints')}
        >
          Endpoints
        </button>
        <button
          class="api-tab"
          class:active={midTab === 'connect'}
          onclick={() => (midTab = 'connect')}
        >
          Quick Connect
        </button>
      </div>
      <span class="api-eps-hint">
        {midTab === 'endpoints'
          ? 'OpenAI · Anthropic Messages (Claude Code) · Codex Responses'
          : quickSnippet.hint}
      </span>
    </div>

    {#if midTab === 'endpoints'}
      <div class="api-eps-grid" in:fade={{ duration: 160 }}>
        {#each endpoints as ep (ep.path)}
          <div class="api-ep-row">
            <span class="api-method" class:post={ep.method === 'POST'}>{ep.method}</span>
            <code class="api-ep-url">{ep.url}</code>
            {#if ep.tag}
              <span class="api-ep-tag" class:accent={ep.group === 'Anthropic'}>{ep.tag}</span>
            {/if}
            <button
              class="api-copy sm"
              class:done={copiedKey === ep.path}
              onclick={() => copy(ep.url, ep.path)}
              aria-label="Copy {ep.path}"
            >
              <Icon name={copiedKey === ep.path ? 'check' : 'copy'} size={13} />
            </button>
          </div>
        {/each}
      </div>
    {:else}
      <div class="connect-box" in:fade={{ duration: 160 }}>
        <div class="connect-pills">
          {#each [
            { id: 'claude', label: 'Claude Code' },
            { id: 'codex', label: 'Codex CLI' },
            { id: 'cursor', label: 'Cursor / Cline' },
            { id: 'python', label: 'Python' },
            { id: 'node', label: 'Node.js' },
            { id: 'curl', label: 'cURL' },
          ] as item (item.id)}
            <button
              class="connect-pill"
              class:active={connectClient === item.id}
              onclick={() => (connectClient = item.id as typeof connectClient)}
            >
              {item.label}
            </button>
          {/each}

          <button
            class="connect-copy-btn"
            class:done={copiedKey === 'snippet'}
            onclick={() => copy(quickSnippet.code, 'snippet')}
          >
            <Icon name={copiedKey === 'snippet' ? 'check' : 'copy'} size={13} />
            <span>{copiedKey === 'snippet' ? 'Copied' : 'Copy'}</span>
          </button>
        </div>

        <pre class="connect-code"><code>{quickSnippet.code}</code></pre>
      </div>
    {/if}
  </section>

  <section class="api-console panel liquid" style="animation-delay: 130ms">
    <div class="api-console-head">
      <div class="api-console-left">
        <div class="api-console-title">
          <span class="api-live-dot" class:on={running}></span>
          <span>Server Logs</span>
        </div>

        <div class="api-telemetry">
          <span class="tel-chip">{$openaiStatus.total_requests} req</span>
          {#if $openaiStatus.active_requests > 0}
            <span class="tel-chip active">{$openaiStatus.active_requests} active</span>
          {/if}
          {#if $openaiStatus.avg_tok_per_sec > 0}
            <span class="tel-chip">{$openaiStatus.avg_tok_per_sec.toFixed(1)} t/s avg</span>
          {/if}
          {#if $openaiStatus.total_completion_tokens > 0}
            <span class="tel-chip">{fmtTokens($openaiStatus.total_prompt_tokens)} → {fmtTokens($openaiStatus.total_completion_tokens)} tok</span>
          {/if}
          {#if $openaiStatus.error_requests > 0}
            <span class="tel-chip err">{$openaiStatus.error_requests} err</span>
          {/if}
        </div>
      </div>

      <div class="api-console-right">
        <div class="log-filters">
          <button class="log-filter" class:active={logFilter === 'all'} onclick={() => (logFilter = 'all')}>All</button>
          <button class="log-filter" class:active={logFilter === 'requests'} onclick={() => (logFilter = 'requests')}>Requests</button>
          <button class="log-filter" class:active={logFilter === 'errors'} onclick={() => (logFilter = 'errors')}>Errors</button>
        </div>

        <button class="api-clear" onclick={clearOpenAiLogs} disabled={$openaiLogs.length === 0}>
          Clear
        </button>
      </div>
    </div>

    <div class="api-console-body" bind:this={logsEl} onscroll={onLogScroll}>
      {#if filteredLogs.length === 0}
        <div class="api-console-empty">
          {$openaiLogs.length === 0 ? 'Waiting for server activity...' : 'No logs matching filter.'}
        </div>
      {:else}
        {#each filteredLogs as log (log.key)}
          {@const canInspect = log.kind === 'request' && (log.req_preview || log.resp_preview || log.msg || log.aliased_from)}
          {@const isOpen = !!expandedLogKeys[log.key]}
          <div class="api-log-wrap" in:fly={{ y: 8, duration: 260, easing: cubicOut }}>
            {#if log.kind === 'server'}
              <div class="api-log-row" class:err={log.level === 'error'}>
                <span class="api-ts">{fmtStamp(log.ts)}</span>
                <span class="api-tag" class:err={log.level === 'error'}>
                  [{log.level === 'error' ? 'ERROR' : 'INFO'}]
                </span>
                <span class="api-src">[Smills Server]</span>
                <span class="api-msg">
                  {#each splitUrls(log.msg) as part}
                    {#if part.url}<span class="api-msg-url">{part.text}</span>{:else}{part.text}{/if}
                  {/each}
                </span>
              </div>
            {:else}
              <button
                type="button"
                class="api-log-row req"
                class:err={log.level === 'error' || (log.status != null && log.status >= 400)}
                class:inspectable={canInspect}
                class:open={isOpen}
                onclick={() => canInspect && toggleInspect(log.key)}
              >
                <span class="api-ts">{fmtStamp(log.ts)}</span>

                {#if log.status != null}
                  <span class="api-status-pill {statusClass(log.status)}">{log.status}</span>
                {:else}
                  <span class="api-status-pill st-pending">···</span>
                {/if}

                <span class="api-method xs" class:post={log.method === 'POST'}>{log.method}</span>
                <span class="api-msg path">{log.path}</span>

                {#if log.aliased_from}
                  <span class="api-alias-pill" title="Mapped {log.aliased_from} → {log.model}">
                    {log.aliased_from} → {log.model}
                  </span>
                {/if}

                <span class="api-log-right">
                  {#if log.prompt_tokens != null || log.completion_tokens != null}
                    <span class="api-tok-meta">
                      {log.prompt_tokens != null ? fmtTokens(log.prompt_tokens) : '0'} → {log.completion_tokens != null ? fmtTokens(log.completion_tokens) : '0'} tok
                    </span>
                  {/if}
                  {#if log.tok_per_sec != null}
                    <span class="api-tps-meta">{log.tok_per_sec.toFixed(1)} t/s</span>
                  {/if}
                  {#if log.ms != null}
                    <span class="api-dur">{fmtDur(log.ms)}</span>
                  {:else}
                    <span class="api-pending"></span>
                  {/if}
                </span>
              </button>

              {#if isOpen && canInspect}
                <div class="inspector-card" transition:slide={{ duration: 200, easing: cubicOut }}>
                  <div class="inspector-meta">
                    {#if log.model}<span>Model: <b>{log.model}</b></span>{/if}
                    {#if log.aliased_from}<span>Aliased from: <b>{log.aliased_from}</b></span>{/if}
                    {#if log.ttft_ms != null}<span>TTFT: <b>{fmtDur(log.ttft_ms)}</b></span>{/if}
                    {#if log.ms != null}<span>Total: <b>{fmtDur(log.ms)}</b></span>{/if}
                    {#if log.msg}<span class="insp-err">{log.msg}</span>{/if}
                  </div>
                  {#if log.req_preview}
                    <div class="inspector-block">
                      <span class="inspector-label">Request Payload</span>
                      <pre class="inspector-pre">{log.req_preview}</pre>
                    </div>
                  {/if}
                  {#if log.resp_preview}
                    <div class="inspector-block">
                      <span class="inspector-label">Response Preview</span>
                      <pre class="inspector-pre">{log.resp_preview}</pre>
                    </div>
                  {/if}
                </div>
              {/if}
            {/if}
          </div>
        {/each}
      {/if}
    </div>
  </section>
</div>

<style>
  .api-view {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 44px 22px 16px;
    overflow: hidden;
    animation: tab-blur-in 780ms cubic-bezier(0.16, 1, 0.3, 1) 100ms both;
  }

  :global(.view-layer.is-leaving) .api-view {
    animation: tab-blur-out 320ms cubic-bezier(0.4, 0, 0.2, 1) both !important;
  }

  .panel {
    background: #131313;
    border-radius: 26px;
    animation: settings-card-in 0.5s var(--ease) both;
  }

  :global(.light-theme) .panel {
    background: rgba(245, 245, 245, 0.88);
  }

  .api-top {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 16px;
    flex-shrink: 0;
  }

  .api-launch {
    display: flex;
    align-items: center;
    gap: 13px;
    flex-shrink: 0;
  }

  .api-switch {
    position: relative;
    display: grid;
    grid-template-columns: 1fr 1fr;
    width: 164px;
    height: 38px;
    padding: 4px;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.05);
    cursor: pointer;
    transition: border-color var(--t-fast), opacity var(--t-fast);
  }

  .api-switch:hover:not(:disabled) { border-color: var(--line-strong); }
  .api-switch:disabled { opacity: 0.55; cursor: default; }

  .sw-ind {
    position: absolute;
    top: 3px;
    right: 3px;
    width: calc(50% - 3px);
    height: calc(100% - 6px);
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.09);
    transform: translateX(0);
    transition: transform 0.4s var(--ease), background 0.4s var(--ease);
  }

  .api-switch.on .sw-ind {
    transform: translateX(-100%);
    background: #fff;
    box-shadow: 0 0 14px rgba(255, 255, 255, 0.25);
  }

  .sw-opt {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 800;
    letter-spacing: 1.2px;
    color: var(--text-faint);
    transition: color 0.35s var(--ease);
  }

  .sw-opt.active { color: var(--text-dim); }
  .api-switch.on .sw-opt.active { color: #000; }

  .sw-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: currentColor;
    opacity: 0;
    transform: scale(0.4);
    transition: opacity 0.3s var(--ease), transform 0.3s var(--ease);
  }

  .api-switch.on .sw-opt.active .sw-dot {
    opacity: 1;
    transform: scale(1);
    animation: sw-pulse 1.6s ease-in-out infinite;
  }

  @keyframes sw-pulse {
    0%, 100% { opacity: 0.5; }
    50% { opacity: 1; }
  }

  .api-state {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .api-state-title {
    font-size: 13px;
    font-weight: 700;
    letter-spacing: -0.2px;
    color: var(--text);
    white-space: nowrap;
  }

  .api-state-sub {
    font-family: var(--font-mono);
    font-size: 10.5px;
    color: var(--text-faint);
    white-space: nowrap;
  }

  .api-mid {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .api-chip {
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 6px 13px;
    border-radius: 15px;
    background: rgba(255, 255, 255, 0.05);
    border: 1px solid transparent;
    min-width: 0;
    max-width: 220px;
    text-align: left;
  }

  .api-chip.compact { max-width: 90px; }

  .api-chip.clickable {
    cursor: pointer;
    transition: background var(--t-fast), border-color var(--t-fast);
  }

  .api-chip.clickable:hover {
    background: rgba(255, 255, 255, 0.085);
    border-color: var(--line);
  }

  .api-chip-label {
    font-size: 9px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.8px;
    color: var(--text-faint);
  }

  .api-chip-value {
    font-family: var(--font-mono);
    font-size: 12px;
    font-weight: 600;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .api-chip-value.dim { color: var(--text-faint); }

  .api-load-btn {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 36px;
    padding: 0 18px;
    border: none;
    border-radius: 999px;
    background: #fff;
    color: #000;
    font-family: var(--font-sans);
    font-size: 12.5px;
    font-weight: 800;
    letter-spacing: 0.2px;
    cursor: pointer;
    transition: all var(--t-fast);
    box-shadow: 0 2px 10px rgba(255, 255, 255, 0.1);
  }

  .api-load-btn:hover {
    transform: translateY(-1px);
    box-shadow: 0 4px 18px rgba(255, 255, 255, 0.25);
  }

  .api-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .api-url {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 4px 5px 4px 12px;
    border-radius: 14px;
    background: rgba(255, 255, 255, 0.05);
  }

  .api-url code {
    font-family: var(--font-mono);
    font-size: 11.5px;
    color: var(--text);
    white-space: nowrap;
  }

  .api-pill-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 34px;
    padding: 0 12px;
    border-radius: 12px;
    border: 1px solid var(--line);
    background: rgba(255, 255, 255, 0.04);
    color: var(--text-dim);
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 700;
    cursor: pointer;
    transition: all var(--t-fast);
  }

  .api-pill-btn:hover:not(:disabled) {
    color: var(--text);
    background: rgba(255, 255, 255, 0.09);
    border-color: var(--line-strong);
  }

  .api-pill-btn:disabled { opacity: 0.35; cursor: default; }
  .api-pill-btn.ok { border-color: rgba(74, 222, 128, 0.35); color: #86efac; }

  .ping-ok-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #4ade80;
  }
  .ping-ok-dot.err { background: var(--danger); }

  .mini-spin {
    width: 11px;
    height: 11px;
    border-radius: 50%;
    border: 1.5px solid rgba(255, 255, 255, 0.25);
    border-top-color: #fff;
    animation: spin 0.7s linear infinite;
  }

  @keyframes spin { to { transform: rotate(360deg); } }

  .api-icon-btn {
    position: relative;
    width: 34px;
    height: 34px;
    border-radius: 12px;
    border: 1px solid var(--line);
    background: rgba(255, 255, 255, 0.04);
    color: var(--text-dim);
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: all var(--t-fast);
  }

  .api-icon-btn:hover { color: var(--text); background: rgba(255, 255, 255, 0.09); border-color: var(--line-strong); }
  .api-icon-btn.active { background: #fff; color: #000; border-color: #fff; }
  .api-icon-btn.has-badge::after {
    content: '';
    position: absolute;
    top: 5px;
    right: 5px;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: #4ade80;
  }

  .api-copy {
    width: 28px;
    height: 28px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: none;
    border-radius: 9px;
    background: none;
    color: var(--text-faint);
    cursor: pointer;
    transition: all var(--t-fast);
    flex-shrink: 0;
  }

  .api-copy:hover { background: rgba(255, 255, 255, 0.1); color: #fff; }
  .api-copy.done { color: #4ade80; }
  .api-copy.sm { width: 25px; height: 25px; }

  .api-config {
    padding: 14px 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    flex-shrink: 0;
    border: 1px solid var(--line);
  }

  .cfg-grid {
    display: grid;
    grid-template-columns: 150px 230px 1fr;
    gap: 16px;
    align-items: start;
  }

  .cfg-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .cfg-label-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .cfg-label {
    font-size: 10px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.9px;
    color: var(--text-faint);
  }

  .cfg-port-wrap {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .cfg-input.port {
    width: 82px;
    height: 32px;
    padding: 0 10px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: rgba(255, 255, 255, 0.05);
    color: var(--text);
    font-family: var(--font-mono);
    font-size: 12.5px;
    font-weight: 600;
    outline: none;
    transition: border-color var(--t-fast);
  }

  .cfg-input.port:focus { border-color: rgba(255, 255, 255, 0.45); }

  .cfg-hint, .cfg-sub-note {
    font-size: 10.5px;
    color: var(--text-faint);
  }

  .cfg-sub-note.warn { color: #fbbf24; }

  .cfg-seg {
    display: grid;
    grid-template-columns: 1fr 1fr;
    padding: 3px;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.05);
    border: 1px solid var(--line);
    gap: 3px;
  }

  .cfg-seg-btn {
    height: 26px;
    border: none;
    border-radius: 9px;
    background: transparent;
    color: var(--text-faint);
    font-family: var(--font-sans);
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
    transition: all var(--t-fast);
  }

  .cfg-seg-btn.active {
    background: #fff;
    color: #000;
    font-weight: 700;
  }

  .cfg-toggle {
    width: 34px;
    height: 19px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: rgba(255, 255, 255, 0.08);
    padding: 2px;
    cursor: pointer;
    display: flex;
    align-items: center;
    transition: background var(--t-fast), border-color var(--t-fast);
  }

  .cfg-toggle.on {
    background: #fff;
    border-color: #fff;
  }

  .cfg-knob {
    width: 13px;
    height: 13px;
    border-radius: 50%;
    background: var(--text-dim);
    transform: translateX(0);
    transition: transform 0.24s var(--ease), background 0.24s var(--ease);
  }

  .cfg-toggle.on .cfg-knob {
    transform: translateX(15px);
    background: #000;
  }

  .cfg-key-row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 6px 4px 10px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.05);
    border: 1px solid var(--line);
  }

  .cfg-key-val {
    flex: 1;
    min-width: 0;
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cfg-mini-btn {
    border: none;
    background: rgba(255, 255, 255, 0.08);
    color: var(--text-dim);
    font-family: var(--font-sans);
    font-size: 10.5px;
    font-weight: 600;
    padding: 3px 8px;
    border-radius: 7px;
    cursor: pointer;
    transition: all var(--t-fast);
  }

  .cfg-mini-btn:hover { background: rgba(255, 255, 255, 0.16); color: #fff; }

  .cfg-switches {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
  }

  .cfg-pill-toggle {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 5px 12px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: rgba(255, 255, 255, 0.03);
    color: var(--text-faint);
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
    user-select: none;
    transition: all var(--t-fast);
  }

  .cfg-pill-toggle input { display: none; }

  .pill-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.2);
    transition: background var(--t-fast), box-shadow var(--t-fast);
  }

  .cfg-pill-toggle.on {
    color: var(--text);
    background: rgba(255, 255, 255, 0.09);
    border-color: var(--line-strong);
  }

  .cfg-pill-toggle.on .pill-dot {
    background: #fff;
    box-shadow: 0 0 8px rgba(255, 255, 255, 0.65);
  }

  .cfg-restart-btn {
    margin-left: auto;
    height: 28px;
    padding: 0 14px;
    border-radius: 999px;
    border: none;
    background: #fff;
    color: #000;
    font-family: var(--font-sans);
    font-size: 11.5px;
    font-weight: 800;
    cursor: pointer;
    transition: transform var(--t-fast);
  }

  .cfg-restart-btn:hover { transform: translateY(-1px); }

  .api-error {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 9px 16px;
    border-radius: 18px;
    font-size: 12.5px;
    flex-shrink: 0;
    background: var(--danger-dim);
    border: 1px solid rgba(255, 85, 102, 0.25);
    color: var(--danger);
  }

  .api-eps {
    padding: 12px 12px 11px;
    flex-shrink: 0;
  }

  .api-eps-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 0 8px 9px;
  }

  .api-tabs {
    display: inline-flex;
    gap: 4px;
    padding: 3px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.05);
  }

  .api-tab {
    border: none;
    background: transparent;
    color: var(--text-faint);
    font-family: var(--font-sans);
    font-size: 11.5px;
    font-weight: 700;
    padding: 4px 12px;
    border-radius: 999px;
    cursor: pointer;
    transition: all var(--t-fast);
  }

  .api-tab:hover { color: var(--text-dim); }
  .api-tab.active { background: #fff; color: #000; }

  .api-eps-hint {
    font-size: 11px;
    color: var(--text-faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .api-eps-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 3px 10px;
  }

  .api-ep-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 5px 10px;
    border-radius: 13px;
    transition: background var(--t-fast);
    min-width: 0;
  }

  .api-ep-row:hover { background: rgba(255, 255, 255, 0.05); }
  .api-ep-row:hover .api-copy { color: var(--text-dim); }

  .api-ep-url {
    flex: 1;
    min-width: 0;
    font-family: var(--font-mono);
    font-size: 11.5px;
    color: var(--text-dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .api-ep-row:hover .api-ep-url { color: var(--text); }

  .api-ep-tag {
    font-size: 10px;
    font-weight: 600;
    padding: 1px 7px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.06);
    color: var(--text-faint);
    white-space: nowrap;
    flex-shrink: 0;
  }

  .api-ep-tag.accent {
    background: rgba(255, 255, 255, 0.14);
    color: #fff;
  }

  .connect-box {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 0 4px;
  }

  .connect-pills {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
  }

  .connect-pill {
    border: 1px solid var(--line);
    background: rgba(255, 255, 255, 0.03);
    color: var(--text-faint);
    font-family: var(--font-sans);
    font-size: 11px;
    font-weight: 700;
    padding: 4px 11px;
    border-radius: 999px;
    cursor: pointer;
    transition: all var(--t-fast);
  }

  .connect-pill:hover { color: var(--text); border-color: var(--line-strong); }
  .connect-pill.active { background: rgba(255, 255, 255, 0.14); color: #fff; border-color: rgba(255, 255, 255, 0.3); }

  .connect-copy-btn {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    border: none;
    background: #fff;
    color: #000;
    font-family: var(--font-sans);
    font-size: 11px;
    font-weight: 800;
    padding: 4px 12px;
    border-radius: 999px;
    cursor: pointer;
    transition: opacity var(--t-fast);
  }

  .connect-copy-btn.done { background: #4ade80; color: #000; }

  .connect-code {
    margin: 0;
    padding: 10px 14px;
    border-radius: 14px;
    background: #0c0c0c;
    border: 1px solid var(--line);
    font-family: var(--font-mono);
    font-size: 11.5px;
    line-height: 1.55;
    color: rgba(255, 255, 255, 0.9);
    overflow-x: auto;
    max-height: 132px;
    user-select: text;
  }

  .api-method {
    font-family: var(--font-mono);
    font-size: 9.5px;
    font-weight: 800;
    letter-spacing: 0.5px;
    padding: 2px 9px;
    border-radius: 999px;
    border: 1px solid var(--line-strong);
    color: var(--text-dim);
    flex-shrink: 0;
    min-width: 42px;
    text-align: center;
  }

  .api-method.post { background: #fff; color: #000; border-color: #fff; }
  .api-method.xs { font-size: 9px; padding: 1px 8px; min-width: 38px; }

  .api-status-pill {
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 800;
    padding: 1px 7px;
    border-radius: 7px;
    min-width: 34px;
    text-align: center;
    flex-shrink: 0;
  }

  .api-status-pill.st-ok { background: rgba(74, 222, 128, 0.14); color: #4ade80; }
  .api-status-pill.st-warn { background: rgba(251, 191, 36, 0.14); color: #fbbf24; }
  .api-status-pill.st-err { background: rgba(248, 113, 113, 0.16); color: #f87171; }
  .api-status-pill.st-pending { background: rgba(255, 255, 255, 0.08); color: var(--text-faint); }

  .api-console {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding: 13px 10px 10px;
  }

  .api-console-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 0 12px 10px;
    border-bottom: 1px solid var(--line);
    flex-shrink: 0;
  }

  .api-console-left,
  .api-console-right {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .api-console-title {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    font-weight: 800;
    letter-spacing: -0.2px;
    white-space: nowrap;
  }

  .api-live-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.2);
    transition: background var(--t-fast);
  }

  .api-live-dot.on {
    background: #fff;
    box-shadow: 0 0 8px rgba(255, 255, 255, 0.8);
    animation: sw-pulse 1.6s ease-in-out infinite;
  }

  .api-telemetry {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .tel-chip {
    font-family: var(--font-mono);
    font-size: 10.5px;
    color: var(--text-faint);
    padding: 2px 8px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.04);
    white-space: nowrap;
  }

  .tel-chip.active { color: #fff; background: rgba(255, 255, 255, 0.13); }
  .tel-chip.err { color: #f87171; background: rgba(248, 113, 113, 0.12); }

  .log-filters {
    display: inline-flex;
    gap: 2px;
    padding: 2px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.04);
  }

  .log-filter {
    border: none;
    background: transparent;
    color: var(--text-faint);
    font-family: var(--font-sans);
    font-size: 11px;
    font-weight: 700;
    padding: 3px 9px;
    border-radius: 999px;
    cursor: pointer;
    transition: all var(--t-fast);
  }

  .log-filter:hover { color: var(--text-dim); }
  .log-filter.active { background: rgba(255, 255, 255, 0.12); color: #fff; }

  .api-clear {
    border: none;
    background: none;
    color: var(--text-faint);
    font-family: var(--font-sans);
    font-size: 12px;
    font-weight: 700;
    cursor: pointer;
    padding: 3px 10px;
    border-radius: 999px;
    transition: all var(--t-fast);
  }

  .api-clear:hover:not(:disabled) { color: #fff; background: rgba(255, 255, 255, 0.07); }
  .api-clear:disabled { opacity: 0.4; cursor: default; }

  .api-console-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    scrollbar-gutter: stable;
    padding: 8px 4px 4px;
    font-family: var(--font-mono);
    font-size: 11.5px;
    line-height: 1.7;
  }

  .api-console-empty {
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    font-family: var(--font-sans);
    font-size: 13px;
    color: var(--text-faint);
  }

  .api-log-wrap {
    display: flex;
    flex-direction: column;
  }

  .api-log-row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 3px 10px;
    border-radius: 9px;
    border: none;
    background: transparent;
    text-align: left;
    font-family: inherit;
    font-size: inherit;
    transition: background var(--t-fast);
  }

  .api-log-row.inspectable { cursor: pointer; }
  .api-log-row:hover, .api-log-row.open { background: rgba(255, 255, 255, 0.045); }

  .api-ts {
    font-size: 10.5px;
    color: var(--text-faint);
    flex-shrink: 0;
    user-select: text;
  }

  .api-tag {
    font-size: 10px;
    font-weight: 800;
    letter-spacing: 0.5px;
    color: rgba(255, 255, 255, 0.42);
    flex-shrink: 0;
    min-width: 46px;
  }

  .api-tag.err { color: var(--danger); }
  .api-src { color: rgba(255, 255, 255, 0.36); flex-shrink: 0; }

  .api-msg {
    color: rgba(255, 255, 255, 0.86);
    white-space: pre-wrap;
    word-break: break-word;
    min-width: 0;
    user-select: text;
  }

  .api-msg-url { color: #fff; font-weight: 600; }

  .api-msg.path {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--text);
  }

  .api-alias-pill {
    font-size: 10px;
    color: var(--text-faint);
    background: rgba(255, 255, 255, 0.05);
    padding: 1px 7px;
    border-radius: 6px;
    max-width: 240px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .api-log-right {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 10px;
    flex-shrink: 0;
  }

  .api-tok-meta { font-size: 10.5px; color: var(--text-faint); }
  .api-tps-meta { font-size: 10.5px; font-weight: 700; color: rgba(255, 255, 255, 0.78); }
  .api-dur { font-size: 10.5px; color: var(--text-faint); min-width: 46px; text-align: right; }

  .api-pending {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #fff;
    animation: sw-pulse 1s ease-in-out infinite;
  }

  .api-log-row.err .api-msg { color: var(--danger); }

  .inspector-card {
    margin: 2px 10px 8px 24px;
    padding: 10px 12px;
    border-radius: 14px;
    background: #0b0b0b;
    border: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .inspector-meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 14px;
    font-size: 11px;
    color: var(--text-faint);
  }

  .inspector-meta b { color: var(--text); font-weight: 600; }
  .insp-err { color: var(--danger); }

  .inspector-block {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .inspector-label {
    font-size: 9.5px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.8px;
    color: var(--text-faint);
  }

  .inspector-pre {
    margin: 0;
    padding: 8px 10px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.03);
    color: rgba(255, 255, 255, 0.82);
    font-family: var(--font-mono);
    font-size: 11px;
    line-height: 1.5;
    white-space: pre-wrap;
    word-break: break-word;
    max-height: 170px;
    overflow-y: auto;
    user-select: text;
  }

  @media (max-width: 1080px) {
    .api-eps-grid { grid-template-columns: 1fr; }
    .cfg-grid { grid-template-columns: 1fr; }
  }

  @media (max-width: 980px) {
    .api-view { overflow-y: auto; }
    .api-top { flex-wrap: wrap; }
    .api-mid { order: 3; flex-basis: 100%; margin-left: 0; justify-content: flex-start; }
    .api-actions { margin-left: auto; }
  }
</style>
