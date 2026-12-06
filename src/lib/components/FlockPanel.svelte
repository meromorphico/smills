<script lang="ts">
  import { tick } from 'svelte';
  import { fade, slide } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import FlockGlyph from './FlockGlyph.svelte';
  import Markdown from './Markdown.svelte';
  import { flockStore, postUserFlockMessage, stopFlock, type FlockBoardPost, type FlockMember } from '../stores/flock';
  import { smoothReveal } from '../utils/transitions';
  import { openFileTab, openSubagentTab, sessionFiles } from '../stores/canvas';

  let searchOpen = $state(false);
  let searchQuery = $state('');
  let missionExpanded = $state(false);
  let composerText = $state('');
  let sending = $state(false);
  let highlightedSeq = $state<number | null>(null);
  let hoveredMember = $state<FlockMember | null>(null);
  let selectedEdgePost = $state<FlockBoardPost | null>(null);
  let feedEl = $state<HTMLDivElement | null>(null);
  let composerEl = $state<HTMLTextAreaElement | null>(null);

  const snap = $derived($flockStore);
  const isLive = $derived(Boolean(snap?.active));
  const members = $derived(snap?.members ?? []);
  const posts = $derived(snap?.posts ?? []);
  const plan = $derived(snap?.plan ?? null);

  const workingCount = $derived(members.filter(m => m.state === 'working').length);
  const doneTaskCount = $derived(plan ? plan.tasks.filter(t => t.done).length : 0);
  const totalTaskCount = $derived(plan ? plan.tasks.length : 0);
  const knownFiles = $derived(Object.keys($sessionFiles));

  const filteredPosts = $derived.by(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return posts;
    return posts.filter(
      p =>
        p.text.toLowerCase().includes(q) ||
        p.from.toLowerCase().includes(q) ||
        p.mentions.some(m => m.toLowerCase().includes(q)) ||
        `#${p.seq}` === q,
    );
  });

  const mentionMatch = $derived.by(() => {
    const match = composerText.match(/@([a-z0-9_-]*)$/i);
    if (!match) return null;
    const prefix = match[1].toLowerCase();
    const candidates = ['all', 'coordinator', ...members.filter(m => m.state !== 'killed').map(m => m.name)];
    const unique = Array.from(new Set(candidates));
    return unique.filter(c => c.startsWith(prefix));
  });

  function formatTime(ms: number): string {
    const d = new Date(ms);
    const hh = String(d.getHours()).padStart(2, '0');
    const mm = String(d.getMinutes()).padStart(2, '0');
    return `${hh}:${mm}`;
  }

  function insertMention(name: string) {
    composerText = composerText.replace(/@([a-z0-9_-]*)$/i, `@${name} `);
    composerEl?.focus();
  }

  async function handleSend() {
    const txt = composerText.trim();
    if (!txt || sending) return;
    sending = true;
    try {
      await postUserFlockMessage(txt);
      composerText = '';
      await tick();
      if (feedEl) {
        feedEl.scrollTo({ top: feedEl.scrollHeight, behavior: 'smooth' });
      }
    } finally {
      sending = false;
    }
  }

  function handleComposerKeydown(e: KeyboardEvent) {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      handleSend();
    }
  }

  function scrollToSeq(seq: number) {
    if (viewMode !== 'feed') {
      viewMode = 'feed';
    }
    tick().then(() => {
      const el = feedEl?.querySelector(`[data-seq="${seq}"]`) as HTMLElement | null;
      if (el) {
        el.scrollIntoView({ behavior: 'smooth', block: 'center' });
        highlightedSeq = seq;
        setTimeout(() => {
          if (highlightedSeq === seq) highlightedSeq = null;
        }, 1200);
      }
    });
  }

  function handleFeedClick(e: MouseEvent) {
    const target = e.target as HTMLElement | null;
    const seqBtn = target?.closest('[data-seq-ref]') as HTMLElement | null;
    if (seqBtn) {
      const n = Number(seqBtn.dataset.seqRef);
      if (!Number.isNaN(n)) {
        e.preventDefault();
        scrollToSeq(n);
      }
    }
  }

  function linkifySeqRefs(text: string): string {
    return text.replace(/(^|\s)#(\d+)\b/g, '$1[#$2](#seq-$2)');
  }

  const mapNodes = $derived.by(() => {
    const all = [
      { id: 'coordinator', label: '@coordinator', state: isLive ? 'working' : 'completed', subagentId: null as string | null },
      ...members.map(m => ({
        id: m.name,
        label: `@${m.name}`,
        state: m.state,
        subagentId: m.subagent_id,
      })),
    ];
    const cx = 180;
    const cy = 125;
    const rx = 125;
    const ry = 82;
    return all.map((node, i) => {
      const angle = -Math.PI / 2 + (i * 2 * Math.PI) / Math.max(all.length, 1);
      return {
        ...node,
        x: cx + rx * Math.cos(angle),
        y: cy + ry * Math.sin(angle),
      };
    });
  });

  const mapEdges = $derived.by(() => {
    const nodeMap = new Map(mapNodes.map(n => [n.id, n]));
    const edges: Array<{
      post: FlockBoardPost;
      x1: number;
      y1: number;
      x2: number;
      y2: number;
      mx: number;
      my: number;
    }> = [];
    for (const p of posts.slice(-16)) {
      const fromNode = nodeMap.get(p.from);
      if (!fromNode) continue;
      const targets = p.mentions.length > 0 ? p.mentions : [];
      for (const t of targets) {
        const toNode = nodeMap.get(t);
        if (!toNode || toNode.id === fromNode.id) continue;
        const dx = toNode.x - fromNode.x;
        const dy = toNode.y - fromNode.y;
        const mx = (fromNode.x + toNode.x) / 2 - dy * 0.14;
        const my = (fromNode.y + toNode.y) / 2 + dx * 0.14;
        edges.push({ post: p, x1: fromNode.x, y1: fromNode.y, x2: toNode.x, y2: toNode.y, mx, my });
      }
    }
    return edges;
  });

  $effect(() => {
    const count = posts.length;
    if (count > 0 && viewMode === 'feed' && feedEl) {
      tick().then(() => {
        if (feedEl) {
          feedEl.scrollTop = feedEl.scrollHeight;
        }
      });
    }
  });
</script>

<div class="flock-studio">
  <header class="flock-header">
    <div class="flock-header-left">
      <FlockGlyph live={isLive} size={15} />
      <span class="flock-title">{snap?.title || 'Smills Flock'}</span>
      <span class="flock-status-pill" class:live={isLive}>
        {#if isLive}
          {workingCount > 0 ? `${workingCount} working` : 'Live'}
        {:else}
          Done
        {/if}
      </span>
    </div>

    <div class="flock-header-right">
      <button
        type="button"
        class="icon-btn"
        class:active={searchOpen}
        title="Filter board"
        onclick={() => {
          searchOpen = !searchOpen;
          if (!searchOpen) searchQuery = '';
        }}
      >
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
          <circle cx="11" cy="11" r="7" />
          <path d="M20 20l-3.5-3.5" />
        </svg>
      </button>

      {#if isLive}
        <button
          type="button"
          class="icon-btn stop-btn"
          title="Stop flock"
          onclick={() => stopFlock()}
        >
          <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor">
            <rect x="6" y="6" width="12" height="12" rx="2.5" />
          </svg>
        </button>
      {/if}
    </div>
  </header>

  {#if members.length > 0}
    <div class="flock-dock">
      {#each members as member (member.name)}
        <button
          type="button"
          class="dock-chip"
          class:killed={member.state === 'killed'}
          onmouseenter={() => (hoveredMember = member)}
          onmouseleave={() => {
            if (hoveredMember?.name === member.name) hoveredMember = null;
          }}
          onclick={() => openSubagentTab(member.subagent_id, `@${member.name}`, member.name)}
        >
          <span class="dock-dot" class:working={member.state === 'working'} class:waiting={member.state === 'waiting'} class:completed={member.state === 'completed'}>
            {#if member.state === 'completed'}
              <svg width="9" height="9" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">
                <polyline points="3.5 8.5 6.5 11.5 12.5 5" />
              </svg>
            {/if}
          </span>
          <span class="dock-name">@{member.name}</span>
        </button>
      {/each}
    </div>
  {/if}

  {#if hoveredMember}
    <div class="dock-tooltip" transition:fade={{ duration: 110 }}>
      <span class="tt-access">{hoveredMember.access === 'full' ? 'full' : 'read-only'}</span>
      {#if hoveredMember.owned_paths.length > 0}
        <span class="tt-paths">{hoveredMember.owned_paths.join(', ')}</span>
      {/if}
      {#if hoveredMember.last_post_seq}
        <span class="tt-seq">last #{hoveredMember.last_post_seq}</span>
      {/if}
    </div>
  {/if}

  <div class="feed-view">
      {#if searchOpen}
        <div class="search-bar" transition:smoothReveal={{ duration: 240 }}>
          <input
            type="text"
            class="search-input"
            placeholder="Filter by @member, #seq, or text..."
            bind:value={searchQuery}
          />
        </div>
      {/if}

      {#if plan && plan.tasks.length > 0}
        <div class="mission-wrap">
          <button
            type="button"
            class="mission-bar"
            onclick={() => (missionExpanded = !missionExpanded)}
          >
            <span class="mission-label">Mission</span>
            <span class="mission-sep">·</span>
            <span class="mission-count">{doneTaskCount}/{totalTaskCount} done</span>
            {#if plan.goal}
              <span class="mission-sep">·</span>
              <span class="mission-goal">{plan.goal}</span>
            {/if}
            <svg class="mission-chev" class:open={missionExpanded} width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
              <polyline points="6 9 12 15 18 9" />
            </svg>
          </button>

          {#if missionExpanded}
            <div class="mission-list" transition:smoothReveal={{ duration: 240 }}>
              {#each plan.tasks as task (task.id)}
                <div class="mission-item" class:done={task.done}>
                  <span class="mission-check">{task.done ? '✓' : '○'}</span>
                  <span class="mission-member">@{task.member}</span>
                  <span class="mission-summary">{task.summary}</span>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {/if}

      <div class="board-feed" bind:this={feedEl} onclick={handleFeedClick}>
        {#if filteredPosts.length === 0}
          <div class="feed-empty">No board messages yet.</div>
        {:else}
          {#each filteredPosts as post (post.seq)}
            <article
              class="post-card"
              class:highlighted={highlightedSeq === post.seq}
              data-seq={post.seq}
            >
              <div class="post-meta">
                <span class="post-from">@{post.from}</span>
                {#if post.mentions.length > 0}
                  <span class="post-arrow">→</span>
                  <span class="post-mentions">{post.mentions.map(m => `@${m}`).join(' ')}</span>
                {/if}
                {#if post.tag}
                  <span class="post-tag">{post.tag}</span>
                {/if}
                <span class="post-right">#{post.seq} · {formatTime(post.timestamp_ms)}</span>
              </div>
              <div class="post-body">
                <Markdown
                  source={linkifySeqRefs(post.text)}
                  enableFileChips={true}
                  {knownFiles}
                  onOpenFile={(path, line) => openFileTab(path, { line, mode: 'code' })}
                />
              </div>
            </article>
          {/each}
        {/if}
      </div>

      <div class="composer-wrap">
        {#if mentionMatch && mentionMatch.length > 0}
          <div class="mention-menu" transition:fade={{ duration: 100 }}>
            {#each mentionMatch as candidate}
              <button
                type="button"
                class="mention-opt"
                onclick={() => insertMention(candidate)}
              >
                @{candidate}
              </button>
            {/each}
          </div>
        {/if}

        <div class="composer-pill">
          <textarea
            bind:this={composerEl}
            bind:value={composerText}
            onkeydown={handleComposerKeydown}
            rows={1}
            class="composer-input"
            placeholder="Post to flock (@name to wake, @all for everyone)..."
          ></textarea>
          <div class="composer-footer">
            <span class="composer-handle">
              <FlockGlyph live={false} size={12} />
              <span>flock-board</span>
            </span>
            <button
              type="button"
              class="send-btn"
              disabled={!composerText.trim() || sending}
              onclick={handleSend}
              title="Post to board"
            >
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">
                <path d="M12 19V5" />
                <path d="M5 12l7-7 7 7" />
              </svg>
            </button>
          </div>
        </div>
      </div>
    </div>
</div>

<style>
  .flock-studio {
    display: flex;
    flex-direction: column;
    height: 100%;
    position: relative;
    color: rgba(255, 255, 255, 0.9);
    background: transparent;
  }

  :global(.light-theme) .flock-studio {
    color: rgba(18, 18, 20, 0.9);
  }

  .flock-header {
    height: 40px;
    padding: 0 12px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-shrink: 0;
  }

  .flock-header-left {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .flock-title {
    font-size: 12.5px;
    font-weight: 600;
    letter-spacing: -0.01em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .flock-status-pill {
    font-size: 10.5px;
    padding: 2px 7px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.06);
    color: rgba(255, 255, 255, 0.65);
    white-space: nowrap;
  }

  .flock-status-pill.live {
    background: rgba(255, 255, 255, 0.11);
    color: rgba(255, 255, 255, 0.92);
  }

  :global(.light-theme) .flock-status-pill {
    background: rgba(0, 0, 0, 0.06);
    color: rgba(0, 0, 0, 0.65);
  }

  .flock-header-right {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .view-toggle {
    position: relative;
    display: inline-flex;
    align-items: center;
    padding: 2px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.05);
  }

  :global(.light-theme) .view-toggle {
    background: rgba(0, 0, 0, 0.05);
  }

  .view-pill-bg {
    position: absolute;
    top: 2px;
    left: 2px;
    width: calc(50% - 2px);
    height: calc(100% - 4px);
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.14);
    transition: transform 220ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .view-pill-bg.map-active {
    transform: translateX(100%);
  }

  :global(.light-theme) .view-pill-bg {
    background: rgba(0, 0, 0, 0.1);
  }

  .view-btn {
    position: relative;
    z-index: 1;
    border: none;
    background: transparent;
    color: rgba(255, 255, 255, 0.58);
    font-size: 11px;
    font-weight: 500;
    padding: 3px 10px;
    cursor: pointer;
    transition: color 160ms ease;
  }

  .view-btn.active {
    color: rgba(255, 255, 255, 0.96);
  }

  :global(.light-theme) .view-btn {
    color: rgba(0, 0, 0, 0.55);
  }

  :global(.light-theme) .view-btn.active {
    color: rgba(0, 0, 0, 0.92);
  }

  .icon-btn {
    width: 26px;
    height: 26px;
    border-radius: 999px;
    border: none;
    background: rgba(255, 255, 255, 0.05);
    color: rgba(255, 255, 255, 0.72);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background 160ms ease, color 160ms ease;
  }

  .icon-btn:hover,
  .icon-btn.active {
    background: rgba(255, 255, 255, 0.12);
    color: rgba(255, 255, 255, 0.96);
  }

  :global(.light-theme) .icon-btn {
    background: rgba(0, 0, 0, 0.05);
    color: rgba(0, 0, 0, 0.7);
  }

  .flock-dock {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 12px 6px;
    overflow-x: auto;
    flex-shrink: 0;
  }

  .dock-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border-radius: 999px;
    border: none;
    background: rgba(255, 255, 255, 0.05);
    color: rgba(255, 255, 255, 0.86);
    font-size: 11.5px;
    font-weight: 500;
    cursor: pointer;
    white-space: nowrap;
    transition: background 160ms ease, transform 160ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .dock-chip:hover {
    background: rgba(255, 255, 255, 0.11);
    transform: translateY(-1px);
  }

  .dock-chip.killed {
    opacity: 0.45;
    text-decoration: line-through;
  }

  :global(.light-theme) .dock-chip {
    background: rgba(0, 0, 0, 0.05);
    color: rgba(0, 0, 0, 0.85);
  }

  .dock-dot {
    width: 7px;
    height: 7px;
    border-radius: 999px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: rgba(255, 255, 255, 0.35);
  }

  .dock-dot.working {
    background: rgba(255, 255, 255, 0.95);
    animation: fg-pulse 1.5s ease-in-out infinite;
  }

  .dock-dot.waiting {
    background: transparent;
    box-shadow: inset 0 0 0 1.4px rgba(255, 255, 255, 0.55);
  }

  .dock-dot.completed {
    width: 11px;
    height: 11px;
    background: transparent;
    color: rgba(255, 255, 255, 0.78);
  }

  :global(.light-theme) .dock-dot.working {
    background: rgba(18, 18, 20, 0.9);
  }

  :global(.light-theme) .dock-dot.waiting {
    box-shadow: inset 0 0 0 1.4px rgba(18, 18, 20, 0.5);
  }

  .dock-tooltip {
    margin: 0 12px 4px;
    padding: 4px 10px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.06);
    font-size: 11px;
    color: rgba(255, 255, 255, 0.72);
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  :global(.light-theme) .dock-tooltip {
    background: rgba(0, 0, 0, 0.05);
    color: rgba(0, 0, 0, 0.72);
  }

  .tt-access {
    font-weight: 600;
  }

  .feed-view {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    position: relative;
  }

  .search-bar {
    padding: 4px 12px 6px;
  }

  .search-input {
    width: 100%;
    padding: 6px 10px;
    border-radius: 10px;
    border: none;
    background: rgba(255, 255, 255, 0.05);
    color: inherit;
    font-size: 12px;
    outline: none;
  }

  :global(.light-theme) .search-input {
    background: rgba(0, 0, 0, 0.05);
  }

  .mission-wrap {
    padding: 2px 12px 6px;
    flex-shrink: 0;
  }

  .mission-bar {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 10px;
    border-radius: 10px;
    border: none;
    background: rgba(255, 255, 255, 0.04);
    color: rgba(255, 255, 255, 0.78);
    font-size: 11.5px;
    cursor: pointer;
    text-align: left;
  }

  :global(.light-theme) .mission-bar {
    background: rgba(0, 0, 0, 0.04);
    color: rgba(0, 0, 0, 0.78);
  }

  .mission-label {
    font-weight: 600;
  }

  .mission-goal {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    opacity: 0.72;
  }

  .mission-chev {
    transition: transform 180ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .mission-chev.open {
    transform: rotate(180deg);
  }

  .mission-list {
    margin-top: 4px;
    padding: 6px 10px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.03);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .mission-item {
    display: flex;
    align-items: baseline;
    gap: 6px;
    font-size: 11.5px;
    color: rgba(255, 255, 255, 0.78);
  }

  .mission-item.done {
    opacity: 0.55;
  }

  .mission-member {
    font-weight: 600;
  }

  .board-feed {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 8px 12px 92px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    -webkit-mask-image: linear-gradient(to bottom, transparent 0, black 14px, black calc(100% - 24px), transparent 100%);
    mask-image: linear-gradient(to bottom, transparent 0, black 14px, black calc(100% - 24px), transparent 100%);
  }

  .feed-empty {
    margin: auto;
    font-size: 12px;
    opacity: 0.45;
  }

  .post-card {
    background: rgba(255, 255, 255, 0.035);
    border-radius: 14px;
    padding: 8px 11px;
    transition: background 260ms ease, box-shadow 260ms ease;
  }

  .post-card.highlighted {
    background: rgba(255, 255, 255, 0.09);
    box-shadow: 0 0 0 1px rgba(255, 255, 255, 0.28);
  }

  :global(.light-theme) .post-card {
    background: rgba(0, 0, 0, 0.035);
  }

  .post-meta {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    margin-bottom: 4px;
    flex-wrap: wrap;
  }

  .post-from {
    font-weight: 600;
  }

  .post-arrow,
  .post-mentions {
    opacity: 0.68;
  }

  .post-tag {
    padding: 1px 6px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    font-size: 10px;
    font-weight: 500;
  }

  :global(.light-theme) .post-tag {
    background: rgba(0, 0, 0, 0.07);
  }

  .post-right {
    margin-left: auto;
    opacity: 0.48;
    font-size: 10.5px;
  }

  .post-body {
    font-size: 12.5px;
    line-height: 1.45;
  }

  .composer-wrap {
    position: absolute;
    left: 12px;
    right: 12px;
    bottom: 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    pointer-events: none;
  }

  .mention-menu {
    pointer-events: auto;
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 5px 8px;
    border-radius: 12px;
    background: rgba(24, 24, 24, 0.86);
    backdrop-filter: blur(18px);
    -webkit-backdrop-filter: blur(18px);
  }

  :global(.light-theme) .mention-menu {
    background: rgba(245, 245, 245, 0.9);
  }

  .mention-opt {
    border: none;
    background: rgba(255, 255, 255, 0.08);
    color: inherit;
    font-size: 11px;
    padding: 3px 8px;
    border-radius: 999px;
    cursor: pointer;
  }

  .composer-pill {
    pointer-events: auto;
    border-radius: 16px;
    padding: 8px 10px 6px;
    background: rgba(22, 22, 22, 0.72);
    backdrop-filter: blur(18px);
    -webkit-backdrop-filter: blur(18px);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  :global(.light-theme) .composer-pill {
    background: rgba(255, 255, 255, 0.78);
  }

  .composer-input {
    width: 100%;
    border: none;
    background: transparent;
    color: inherit;
    font-size: 12.5px;
    resize: none;
    outline: none;
    line-height: 1.4;
  }

  .composer-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .composer-handle {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    opacity: 0.5;
    user-select: none;
  }

  .send-btn {
    width: 24px;
    height: 24px;
    border-radius: 999px;
    border: none;
    background: rgba(255, 255, 255, 0.9);
    color: #0e0e0e;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: opacity 150ms ease, transform 150ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .send-btn:disabled {
    opacity: 0.3;
    cursor: default;
  }

  :global(.light-theme) .send-btn {
    background: #141414;
    color: #ffffff;
  }

  .map-view {
    flex: 1;
    min-height: 0;
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 12px;
  }

  .map-svg {
    width: 100%;
    height: 100%;
    max-height: 360px;
  }

  .map-edge {
    color: rgba(255, 255, 255, 0.35);
    cursor: pointer;
  }

  .map-edge:hover {
    color: rgba(255, 255, 255, 0.8);
  }

  :global(.light-theme) .map-edge {
    color: rgba(0, 0, 0, 0.35);
  }

  .edge-label {
    font-size: 9px;
    fill: currentColor;
  }

  .map-node {
    cursor: pointer;
  }

  .node-core {
    fill: rgba(255, 255, 255, 0.85);
  }

  .node-pulse {
    fill: rgba(255, 255, 255, 0.14);
    animation: fg-pulse 1.8s ease-in-out infinite;
  }

  .node-label {
    font-size: 10px;
    fill: rgba(255, 255, 255, 0.82);
  }

  :global(.light-theme) .node-core {
    fill: rgba(18, 18, 20, 0.85);
  }

  :global(.light-theme) .node-label {
    fill: rgba(18, 18, 20, 0.82);
  }

  .edge-popover {
    position: absolute;
    left: 16px;
    right: 16px;
    bottom: 16px;
    padding: 10px 12px;
    border-radius: 14px;
    background: rgba(22, 22, 22, 0.88);
    backdrop-filter: blur(18px);
    -webkit-backdrop-filter: blur(18px);
    font-size: 12px;
  }

  :global(.light-theme) .edge-popover {
    background: rgba(250, 250, 250, 0.92);
  }

  .edge-pop-head {
    display: flex;
    justify-content: space-between;
    font-weight: 600;
    margin-bottom: 4px;
  }

  .edge-close {
    border: none;
    background: transparent;
    color: inherit;
    font-size: 14px;
    cursor: pointer;
  }
</style>
