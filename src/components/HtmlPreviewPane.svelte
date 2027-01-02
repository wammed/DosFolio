<script lang="ts">
  import { onMount } from "svelte";

  const AUTO_UPDATE_LIMIT_BYTES = 1024 * 1024; // 1 MB (D19 / D37)
  const DEBOUNCE_MS = 100; // D37 / D44

  interface Props {
    source: string;
    targetPath: string | null;
    targetTitle: string | null;
    targetClosed: boolean;
    follow: boolean;
    paired?: boolean;
    bytes: number;
    connected: boolean;
    onToggleFollow: () => void;
  }

  let {
    source,
    targetPath,
    targetTitle,
    targetClosed,
    follow,
    paired = false,
    bytes,
    connected,
    onToggleFollow,
  }: Props = $props();

  let iframeEl: HTMLIFrameElement | undefined = $state();
  let debounceTimer: number | null = null;
  let renderSeq = 0;
  let lastRenderedTargetKey = "";
  let lastRenderedSource: string | null = null;
  let savedScrollY = 0;
  let pendingScrollRestore = false;

  let renderedHtml = $state("");
  let renderError = $state<string | null>(null);
  let rendering = $state(false);
  let needsManualRefresh = $state(false);

  const overAutoLimit = $derived(bytes > AUTO_UPDATE_LIMIT_BYTES);

  function readScrollY(): number {
    try {
      return iframeEl?.contentWindow?.scrollY ?? 0;
    } catch {
      return 0;
    }
  }

  function handleFrameLoad() {
    if (!pendingScrollRestore) return;
    pendingScrollRestore = false;
    try {
      iframeEl?.contentWindow?.scrollTo(0, savedScrollY);
    } catch {
      // Ignore transient frame access errors
    }
  }

  async function renderNow(htmlSource: string, resetScroll: boolean) {
    const bridge = window.dosfolio;
    if (!bridge || !connected) return;
    const seq = ++renderSeq;
    rendering = true;
    renderError = null;
    try {
      const res = await bridge.renderHtml(htmlSource);
      if (seq !== renderSeq) return;
      savedScrollY = resetScroll ? 0 : readScrollY();
      lastRenderedSource = htmlSource;
      needsManualRefresh = false;
      if (res.html !== renderedHtml) {
        pendingScrollRestore = true;
        renderedHtml = res.html;
      } else if (resetScroll) {
        try {
          iframeEl?.contentWindow?.scrollTo(0, 0);
        } catch {
          // Ignore transient frame access errors
        }
      }
    } catch (err) {
      if (seq === renderSeq) {
        renderError = (err as Error).message;
      }
    } finally {
      if (seq === renderSeq) {
        rendering = false;
      }
    }
  }

  function scheduleRender(htmlSource: string, targetKey: string) {
    if (debounceTimer !== null) {
      window.clearTimeout(debounceTimer);
      debounceTimer = null;
    }
    const switchedTarget = targetKey !== lastRenderedTargetKey;
    if (switchedTarget) {
      lastRenderedTargetKey = targetKey;
    }
    if (overAutoLimit && !switchedTarget) {
      needsManualRefresh = htmlSource !== lastRenderedSource;
      return;
    }
    debounceTimer = window.setTimeout(() => {
      debounceTimer = null;
      void renderNow(htmlSource, switchedTarget);
    }, DEBOUNCE_MS);
  }

  $effect(() => {
    const htmlSource = source;
    const docPath = targetPath;
    const title = targetTitle ?? "";
    const closed = targetClosed;
    const isConnected = connected;
    if (!isConnected) return;
    if (closed) {
      // Keep last rendered content intact when fixed target closes.
      return;
    }
    if (!docPath && !title && htmlSource.length === 0) {
      return;
    }
    const key = `${docPath ?? ""}|${title}`;
    if (htmlSource === lastRenderedSource && key === lastRenderedTargetKey) {
      return;
    }
    scheduleRender(htmlSource, key);
  });

  onMount(() => {
    return () => {
      if (debounceTimer !== null) {
        window.clearTimeout(debounceTimer);
      }
    };
  });
</script>

<div class="preview-shell">
  <div class="preview-toolbar">
    <div class="preview-meta">
      <button
        class={["mode-badge", follow ? "follow" : paired ? "paired" : "pinned"]}
        onclick={onToggleFollow}
        title={follow
          ? "Follow mode (click to pin)"
          : paired
            ? "Paired mode (click to switch to Follow)"
            : "Pinned mode (click to switch to Follow)"}
      >
        {follow ? "Follow" : paired ? "Paired" : "Pinned"}
      </button>
      {#if targetTitle}
        <span class="target-name" title={targetPath ?? targetTitle}>
          {targetTitle}
        </span>
      {:else}
        <span class="target-name muted">No HTML tab selected</span>
      {/if}
      {#if targetClosed}
        <span class="closed-badge">Target closed</span>
      {/if}
      {#if overAutoLimit}
        <span class="limit-badge">Over 1 MB: auto-update paused</span>
      {/if}
    </div>
    <div class="preview-actions">
      {#if overAutoLimit || needsManualRefresh}
        <button
          class="refresh-btn"
          onclick={() => void renderNow(source, false)}
          disabled={targetClosed || rendering}
        >
          Refresh
        </button>
      {/if}
    </div>
  </div>

  {#if renderError}
    <div class="preview-error-banner" role="alert">
      Preview render error: {renderError}
    </div>
  {/if}

  <div class="html-frame-host">
    {#if targetTitle || targetClosed}
      <iframe
        bind:this={iframeEl}
        class="html-preview-frame"
        sandbox="allow-same-origin"
        referrerpolicy="no-referrer"
        title="HTML preview"
        srcdoc={renderedHtml}
        onload={handleFrameLoad}
      ></iframe>
    {:else}
      <div class="preview-empty">
        Open an HTML file in the opposite pane to preview it here.
      </div>
    {/if}
  </div>
</div>

<style>
  .preview-shell {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    background: var(--df-color-background);
    color: var(--df-color-main_text);
  }

  .preview-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 4px 10px;
    font-size: 11px;
    background: var(--df-color-surface);
    border-bottom: 1px solid var(--df-color-border);
    flex-shrink: 0;
  }

  .preview-meta {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .preview-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .mode-badge {
    font-size: 10px;
    font-weight: 600;
    padding: 1px 6px;
    border-radius: 3px;
    cursor: pointer;
    border: 1px solid var(--df-color-border);
    background: var(--df-color-surface_raised);
    color: var(--df-color-main_text);
  }

  .mode-badge.follow {
    border-color: var(--df-color-accent);
    color: var(--df-color-accent);
    background: var(--df-accent-soft);
  }

  .mode-badge.pinned {
    border-color: var(--df-status-warning);
    color: var(--df-status-warning);
    background: var(--df-warning-soft);
  }

  .mode-badge.paired {
    border-color: var(--df-status-success);
    color: var(--df-status-success);
    background: var(--df-success-soft);
  }

  .target-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--df-color-main_text);
  }

  .target-name.muted {
    color: var(--df-color-sub_text_2);
  }

  .closed-badge,
  .limit-badge {
    font-size: 10px;
    padding: 1px 5px;
    border-radius: 3px;
    background: var(--df-warning-soft);
    color: var(--df-status-warning);
    white-space: nowrap;
  }

  .refresh-btn {
    font-size: 10px;
    padding: 2px 8px;
    cursor: pointer;
    background: var(--df-color-accent);
    color: var(--df-color-accent_text);
    border: 0;
    border-radius: 3px;
  }

  .refresh-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .preview-error-banner {
    padding: 6px 12px;
    font-size: 12px;
    background: var(--df-error-soft);
    color: var(--df-status-error);
    border-bottom: 1px solid var(--df-status-error);
  }

  .html-frame-host {
    position: relative;
    flex: 1;
    min-height: 0;
    background: #ffffff;
  }

  .html-preview-frame {
    display: block;
    width: 100%;
    height: 100%;
    border: 0;
    background: #ffffff;
  }

  .preview-empty {
    padding: 24px;
    font-size: 13px;
    color: var(--df-color-sub_text_2);
    background: var(--df-color-background);
    height: 100%;
    box-sizing: border-box;
  }
</style>
