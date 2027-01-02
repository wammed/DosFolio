<script lang="ts">
  import { onMount } from "svelte";
  import dosfolioIconUrl from "../../images/dosfolio-icon.svg?inline";
  import { PreviewRenderer } from "../spike/preview";
  import {
    findPreviewBlockForLine,
    isRemoteUrl,
    parseSourcepos,
    resolveRelativeLinkPath,
  } from "../lib/previewUtils";

  const AUTO_UPDATE_LIMIT_BYTES = 1024 * 1024; // 1 MB (D19 / D37)
  const DEBOUNCE_MS = 100; // D37

  interface Props {
    markdown: string;
    targetPath: string | null;
    targetTitle: string | null;
    targetInstanceId?: string | null;
    targetClosed: boolean;
    follow: boolean;
    paired?: boolean;
    bytes: number;
    editorLine: number;
    workspaceRoot: string | null;
    connected: boolean;
    onToggleFollow: () => void;
    onOpenRelativeLink: (absPath: string) => void;
    onJumpToLine: (line: number) => void;
  }

  let {
    markdown,
    targetPath,
    targetTitle,
    targetInstanceId = null,
    targetClosed,
    follow,
    paired = false,
    bytes,
    editorLine,
    workspaceRoot,
    connected,
    onToggleFollow,
    onOpenRelativeLink,
    onJumpToLine,
  }: Props = $props();

  let scrollEl: HTMLElement | undefined = $state();
  let contentEl: HTMLElement | undefined = $state();
  let renderer: PreviewRenderer | null = null;
  let debounceTimer: number | null = null;
  let renderSeq = 0;
  let lastSyncedEl: Element | null = null;
  let lastSyncedLine: number | null = null;
  let lastSyncedTargetKey = "";
  let lastRenderedTargetKey = "";
  let lastRenderedMarkdown: string | null = null;

  let renderError = $state<string | null>(null);
  let lastRenderInfo = $state<string | null>(null);
  let rendering = $state(false);
  let needsManualRefresh = $state(false);

  // [Step 1.6 chunk 2 / D28] Image approval state (per-document session only for allow-once & deny).
  interface PendingImageItem {
    key: string; // origin (remote) or dirPath (local)
    kind: "remote" | "local";
    label: string; // origin or dir path
    sampleUrl: string;
    isPrivate: boolean;
    originListed: boolean;
    redirectBlocked: boolean;
    canIncludeSubdomains: boolean;
    subdomainBlockedReason: string | null;
    includeSubdomains: boolean;
  }

  let pendingImages = $state<PendingImageItem[]>([]);
  let policyNotice = $state<string | null>(null);
  const sessionAllowedOriginsByDoc = new Map<string, Set<string>>();
  const sessionAllowPrivateByDoc = new Map<string, Set<string>>();
  const sessionAllowedLocalDirsByDoc = new Map<string, Set<string>>();
  const deniedKeysByDoc = new Map<string, Set<string>>();

  const overAutoLimit = $derived(bytes > AUTO_UPDATE_LIMIT_BYTES);

  function currentDocKey(): string {
    return `${targetInstanceId ?? ""}|${targetPath ?? ""}|${targetTitle ?? ""}`;
  }

  function getOrCreateSet(map: Map<string, Set<string>>, key: string): Set<string> {
    let s = map.get(key);
    if (!s) {
      s = new Set();
      map.set(key, s);
    }
    return s;
  }

  function makePlaceholder(text: string, blockedKey?: string): HTMLSpanElement {
    const el = document.createElement("span");
    el.className = "df-img-placeholder";
    if (blockedKey) el.setAttribute("data-blocked-key", blockedKey);
    el.textContent = text;
    return el;
  }

  async function processImages(container: HTMLElement, docPath: string | null, docKey: string) {
    const imgs = Array.from(container.querySelectorAll("img"));
    const bridge = window.dosfolio;
    const sessionOrigins = Array.from(sessionAllowedOriginsByDoc.get(docKey) ?? []);
    const sessionPrivate = Array.from(sessionAllowPrivateByDoc.get(docKey) ?? []);
    const sessionLocalDirs = sessionAllowedLocalDirsByDoc.get(docKey) ?? new Set<string>();
    const denied = deniedKeysByDoc.get(docKey) ?? new Set<string>();
    const pendingMap = new Map<string, PendingImageItem>();

    for (const img of imgs) {
      if (img.hasAttribute("data-df-img-done")) continue;
      const rawSrc = (img.getAttribute("src") ?? "").trim();
      if (!rawSrc) continue;

      if (rawSrc.startsWith("data:")) {
        img.setAttribute("data-df-img-done", "data");
        continue;
      }

      // Bundled app icon for the built-in Welcome.md page (stays within CSP img-src 'self' data:).
      if (
        !docPath &&
        targetTitle === "Welcome.md" &&
        (rawSrc === "dosfolio-icon.svg" || rawSrc === "./dosfolio-icon.svg")
      ) {
        img.setAttribute("src", dosfolioIconUrl);
        img.classList.add("df-welcome-icon");
        img.setAttribute("data-df-img-done", "bundled");
        continue;
      }

      if (!bridge) {
        img.setAttribute("data-df-img-done", "skip");
        continue;
      }

      if (isRemoteUrl(rawSrc)) {
        const normalizedUrl = rawSrc.startsWith("//") ? `https:${rawSrc}` : rawSrc;
        let check: RemoteImageCheckResult;
        try {
          check = await bridge.checkRemoteImage({
            url: normalizedUrl,
            sessionAllowedOrigins: sessionOrigins,
            sessionAllowPrivateOrigins: sessionPrivate,
          });
        } catch {
          img.replaceWith(makePlaceholder(`[Remote image (check failed): ${rawSrc}]`));
          continue;
        }

        if (!check.allowed) {
          const itemKey = check.origin || normalizedUrl;
          if (!denied.has(itemKey) && check.reason !== "invalid_url" && !check.reason.startsWith("invalid_url:")) {
            if (!pendingMap.has(itemKey)) {
              pendingMap.set(itemKey, {
                key: itemKey,
                kind: "remote",
                label: check.origin || normalizedUrl,
                sampleUrl: normalizedUrl,
                isPrivate: check.isPrivate,
                originListed: check.originListed,
                redirectBlocked: false,
                canIncludeSubdomains: check.canIncludeSubdomains,
                subdomainBlockedReason: check.subdomainBlockedReason,
                includeSubdomains: false,
              });
            }
          }
          const label = check.isPrivate
            ? `[Private/localhost image (blocked): ${normalizedUrl}]`
            : denied.has(itemKey)
              ? `[Remote image (denied): ${normalizedUrl}]`
              : `[Remote image (not allowed): ${normalizedUrl}]`;
          img.replaceWith(makePlaceholder(label, itemKey));
          continue;
        }

        // Approved -> fetch in main process (no cookies/Referer, per-hop redirect re-check)
        const fetched = await bridge.fetchRemoteImage({
          url: normalizedUrl,
          sessionAllowedOrigins: sessionOrigins,
          sessionAllowPrivateOrigins: sessionPrivate,
        });
        if (fetched.ok && fetched.dataUrl) {
          img.setAttribute("src", fetched.dataUrl);
          img.setAttribute("data-df-img-done", "remote");
          continue;
        }
        if (fetched.reason === "redirect_blocked" && fetched.origin) {
          const rKey = fetched.origin;
          if (!denied.has(rKey) && !pendingMap.has(rKey)) {
            pendingMap.set(rKey, {
              key: rKey,
              kind: "remote",
              label: fetched.origin,
              sampleUrl: fetched.redirectUrl || normalizedUrl,
              isPrivate: Boolean(fetched.isPrivate),
              originListed: Boolean(fetched.originListed),
              redirectBlocked: true,
              canIncludeSubdomains: Boolean(fetched.canIncludeSubdomains),
              subdomainBlockedReason: fetched.subdomainBlockedReason ?? null,
              includeSubdomains: false,
            });
          }
          img.replaceWith(
            makePlaceholder(`[Redirect target not allowed (blocked): ${fetched.origin}]`, rKey),
          );
        } else {
          img.replaceWith(
            makePlaceholder(`[Failed to fetch remote image: ${fetched.message || fetched.reason || rawSrc}]`),
          );
        }
        continue;
      }

      // Local image
      let localPath = rawSrc;
      if (rawSrc.startsWith("file://")) {
        try {
          localPath = decodeURIComponent(new URL(rawSrc).pathname);
        } catch {
          localPath = rawSrc.slice("file://".length);
        }
      } else {
        try {
          localPath = decodeURIComponent(rawSrc);
        } catch {
          localPath = rawSrc;
        }
      }

      try {
        const res = await bridge.readLocalImage({
          path: localPath,
          docPath,
          workspaceRoot,
          sessionAllowedDirs: Array.from(sessionLocalDirs),
        });
        img.setAttribute("src", res.dataUrl);
        img.setAttribute("data-df-img-done", "local");
      } catch (err) {
        const msg = (err as Error).message;
        if (msg.includes("outside_allowed_dir:")) {
          const dirHint = msg.slice(msg.indexOf("outside_allowed_dir:") + "outside_allowed_dir:".length).trim();
          const itemKey = dirHint || localPath;
          if (dirHint && !denied.has(itemKey) && !pendingMap.has(itemKey)) {
            pendingMap.set(itemKey, {
              key: itemKey,
              kind: "local",
              label: dirHint,
              sampleUrl: localPath,
              isPrivate: false,
              originListed: false,
              redirectBlocked: false,
              canIncludeSubdomains: false,
              subdomainBlockedReason: null,
              includeSubdomains: false,
            });
          }
          const label = denied.has(itemKey)
            ? `[Local image (denied): ${rawSrc}]`
            : `[Local image (outside allowed directories): ${rawSrc}]`;
          img.replaceWith(makePlaceholder(label, itemKey));
        } else {
          img.replaceWith(makePlaceholder(`[Cannot read image: ${rawSrc}]`));
        }
      }
    }

    pendingImages = Array.from(pendingMap.values());
  }

  async function handleApproveOnce(item: PendingImageItem) {
    const docKey = currentDocKey();
    policyNotice = null;
    if (item.kind === "remote") {
      if (item.isPrivate) {
        getOrCreateSet(sessionAllowPrivateByDoc, docKey).add(item.key);
      } else {
        getOrCreateSet(sessionAllowedOriginsByDoc, docKey).add(item.key);
      }
    } else {
      getOrCreateSet(sessionAllowedLocalDirsByDoc, docKey).add(item.key);
    }
    await renderNow(markdown, targetPath, true);
  }

  async function handleApproveAlways(item: PendingImageItem) {
    const bridge = window.dosfolio;
    if (!bridge) return;
    policyNotice = null;
    try {
      if (item.kind === "remote") {
        const res = await bridge.allowRemoteImage({
          url: item.sampleUrl,
          includeSubdomains: item.includeSubdomains && item.canIncludeSubdomains,
          allowPrivate: item.isPrivate,
        });
        policyNotice = `Added to allowlist: ${item.key} (${res.path})`;
      } else {
        const res = await bridge.allowLocalImageDir({
          dirPath: item.label,
          workspaceRoot,
        });
        policyNotice = `Added local image directory: ${item.label} (${res.path})`;
      }
      await renderNow(markdown, targetPath, true);
    } catch (err) {
      policyNotice = `Could not save allowlist entry: ${(err as Error).message}`;
    }
  }

  function handleDenyImage(item: PendingImageItem) {
    const docKey = currentDocKey();
    getOrCreateSet(deniedKeysByDoc, docKey).add(item.key);
    pendingImages = pendingImages.filter((p) => p.key !== item.key);
    policyNotice = `Denied for this document: ${item.label}`;
  }

  function applyScrollSync(line: number) {
    if (!contentEl) return;
    if (lastSyncedEl) {
      lastSyncedEl.classList.remove("df-sync-active");
      lastSyncedEl = null;
    }
    const target = findPreviewBlockForLine(contentEl, line);
    if (!target) return;
    target.classList.add("df-sync-active");
    lastSyncedEl = target;
    lastSyncedLine = line;
    lastSyncedTargetKey = `${targetPath ?? ""}|${targetTitle ?? ""}`;
    target.scrollIntoView({ block: "nearest", behavior: "auto" });
  }

  async function renderNow(md: string, docPath: string | null, forceClear = false) {
    const bridge = window.dosfolio;
    if (!bridge || !connected || !contentEl) return;
    if (!renderer) {
      renderer = new PreviewRenderer(contentEl);
    }
    const seq = ++renderSeq;
    rendering = true;
    renderError = null;
    const t0 = performance.now();
    try {
      if (forceClear) {
        renderer.clear();
      }
      const res = await bridge.renderMarkdown(md);
      if (seq !== renderSeq || !contentEl || !renderer) return;
      await renderer.apply(res.html);
      if (seq !== renderSeq || !contentEl) return;
      await processImages(contentEl, docPath, currentDocKey());
      lastRenderedMarkdown = md;
      needsManualRefresh = false;
      const totalMs = performance.now() - t0;
      lastRenderInfo = `${totalMs.toFixed(0)}ms (comrak ${res.convertMs.toFixed(1)}ms)`;
      applyScrollSync(editorLine);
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

  function scheduleRender(md: string, docPath: string | null, targetKey: string) {
    if (debounceTimer !== null) {
      window.clearTimeout(debounceTimer);
      debounceTimer = null;
    }
    const switchedTarget = targetKey !== lastRenderedTargetKey;
    if (switchedTarget) {
      lastRenderedTargetKey = targetKey;
    }
    if (overAutoLimit && !switchedTarget) {
      needsManualRefresh = md !== lastRenderedMarkdown;
      return;
    }
    debounceTimer = window.setTimeout(() => {
      debounceTimer = null;
      void renderNow(md, docPath, switchedTarget);
    }, DEBOUNCE_MS);
  }

  // Trigger render when markdown or target changes (preserve last content when fixed target closed).
  $effect(() => {
    const md = markdown;
    const docPath = targetPath;
    const title = targetTitle ?? "";
    const closed = targetClosed;
    const isConnected = connected;
    if (!isConnected || !contentEl) return;
    if (closed) {
      // Keep last rendered content intact when fixed target closes.
      return;
    }
    if (!docPath && !title && md.length === 0) {
      return;
    }
    const key = `${docPath ?? ""}|${title}`;
    if (md === lastRenderedMarkdown && key === lastRenderedTargetKey) {
      return;
    }
    scheduleRender(md, docPath, key);
  });

  // React to editor cursor / scroll line changes (D11 edit -> preview sync).
  $effect(() => {
    const line = editorLine;
    const closed = targetClosed;
    const key = `${targetPath ?? ""}|${targetTitle ?? ""}`;
    if (closed) return;
    if (line === lastSyncedLine && key === lastSyncedTargetKey) return;
    lastSyncedLine = line;
    lastSyncedTargetKey = key;
    applyScrollSync(line);
  });

  function handleContainerClick(event: MouseEvent) {
    const target = event.target as HTMLElement | null;
    if (!target) return;

    // Handle links first (unless Alt+Click jumping to source line)
    const link = target.closest("a") as HTMLAnchorElement | null;
    if (link && !event.altKey) {
      const rawHref = (link.getAttribute("href") ?? "").trim();
      if (!rawHref) return;
      event.preventDefault();
      if (rawHref.startsWith("#")) {
        const id = rawHref.slice(1);
        const dest = contentEl?.querySelector(`[id="${CSS.escape(id)}"]`);
        dest?.scrollIntoView({ behavior: "smooth", block: "start" });
        return;
      }
      if (/^https?:\/\//i.test(rawHref)) {
        void window.dosfolio?.openExternalUrl(rawHref);
        return;
      }
      if (targetPath) {
        onOpenRelativeLink(resolveRelativeLinkPath(targetPath, rawHref));
      }
      return;
    }

    // Reverse sync: Alt+Click jumps editor to matching source line (D11)
    if (event.altKey) {
      const block = target.closest("[data-sourcepos]");
      const range = parseSourcepos(block?.getAttribute("data-sourcepos") ?? null);
      if (range) {
        event.preventDefault();
        onJumpToLine(range.startLine);
      }
    }
  }

  function handleContainerDblClick(event: MouseEvent) {
    const target = event.target as HTMLElement | null;
    if (!target) return;
    const block = target.closest("[data-sourcepos]");
    const range = parseSourcepos(block?.getAttribute("data-sourcepos") ?? null);
    if (range) {
      event.preventDefault();
      onJumpToLine(range.startLine);
    }
  }

  onMount(() => {
    if (contentEl) {
      renderer = new PreviewRenderer(contentEl);
    }
    return () => {
      if (debounceTimer !== null) {
        window.clearTimeout(debounceTimer);
      }
      renderer = null;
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
        <span class="target-name muted">No Markdown tab selected</span>
      {/if}
      {#if targetClosed}
        <span class="closed-badge">Target closed</span>
      {/if}
      {#if overAutoLimit}
        <span class="limit-badge">Over 1 MB: auto-update paused</span>
      {/if}
    </div>
    <div class="preview-actions">
      {#if lastRenderInfo}
        <span class="render-stat">{rendering ? "Rendering..." : lastRenderInfo}</span>
      {/if}
      {#if overAutoLimit || needsManualRefresh}
        <button
          class="refresh-btn"
          onclick={() => void renderNow(markdown, targetPath, false)}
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

  {#if policyNotice}
    <div class="image-policy-notice" role="status">
      <span>{policyNotice}</span>
      <button class="policy-btn" onclick={() => (policyNotice = null)}>Dismiss</button>
    </div>
  {/if}

  {#if pendingImages.length > 0}
    <div class="image-policy-banner" role="region" aria-label="Image load confirmation">
      {#each pendingImages as item (item.key)}
        <div class="policy-row">
          <div class="policy-text">
            <strong>
              {#if item.isPrivate}
                Private IP / localhost image (blocked by default)
              {:else if item.redirectBlocked}
                Redirect target origin not allowed
              {:else if item.kind === "remote"}
                Unapproved remote image
              {:else}
                Local image outside workspace
              {/if}
            </strong>
            <span class="policy-target">{item.label}</span>
            {#if item.kind === "remote" && !item.isPrivate}
              <label class="policy-check" title={item.subdomainBlockedReason ?? ""}>
                <input
                  type="checkbox"
                  bind:checked={item.includeSubdomains}
                  disabled={!item.canIncludeSubdomains}
                />
                Include subdomains
                {#if !item.canIncludeSubdomains && item.subdomainBlockedReason}
                  <span class="policy-warn">
                    ({item.subdomainBlockedReason}. Allowing this exact origin applies to all buckets/sites sharing this host.)
                  </span>
                {/if}
              </label>
            {/if}
          </div>
          <div class="policy-actions">
            <button
              class="policy-btn"
              onmousedown={(e) => e.preventDefault()}
              onclick={() => void handleApproveOnce(item)}
            >
              {item.isPrivate ? "Allow once (private)" : "Allow once"}
            </button>
            <button
              class="policy-btn primary"
              onmousedown={(e) => e.preventDefault()}
              onclick={() => void handleApproveAlways(item)}
            >
              {item.isPrivate ? "Always allow (private)" : "Always allow"}
            </button>
            <button
              class="policy-btn"
              onmousedown={(e) => e.preventDefault()}
              onclick={() => handleDenyImage(item)}
            >
              Deny
            </button>
          </div>
        </div>
      {/each}
    </div>
  {/if}

  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="preview-scroll"
    bind:this={scrollEl}
    onclick={handleContainerClick}
    ondblclick={handleContainerDblClick}
  >
    <div class="preview-body" bind:this={contentEl}></div>
    {#if !targetTitle && !targetClosed}
      <div class="preview-empty">
        Open a Markdown file in the opposite pane to preview it here.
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

  .render-stat {
    color: var(--df-color-sub_text_2);
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: 10px;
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

  .image-policy-notice {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 5px 12px;
    font-size: 11px;
    background: var(--df-accent-soft);
    color: var(--df-color-main_text);
    border-bottom: 1px solid var(--df-color-border);
  }

  .image-policy-banner {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 12px;
    font-size: 11px;
    background: var(--df-warning-soft);
    color: var(--df-color-main_text);
    border-bottom: 1px solid var(--df-status-warning);
    flex-shrink: 0;
  }

  .policy-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 6px 10px;
  }

  .policy-text {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .policy-target {
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    color: var(--df-color-sub_text);
    word-break: break-all;
  }

  .policy-check {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--df-color-sub_text);
  }

  .policy-warn {
    color: var(--df-status-warning);
  }

  .policy-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    flex-shrink: 0;
  }

  .policy-btn {
    font-size: 10px;
    padding: 2px 7px;
    cursor: pointer;
    background: var(--df-color-surface_raised);
    color: var(--df-color-main_text);
    border: 1px solid var(--df-color-border);
    border-radius: 3px;
  }

  .policy-btn.primary {
    background: var(--df-color-accent);
    color: var(--df-color-accent_text);
    border-color: var(--df-color-accent);
  }

  .preview-scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 16px 24px;
    line-height: 1.65;
    font-size: 14px;
  }

  .preview-empty {
    color: var(--df-color-sub_text_2);
    font-size: 13px;
    padding: 24px 0;
  }

  .preview-body :global(h1),
  .preview-body :global(h2),
  .preview-body :global(h3),
  .preview-body :global(h4) {
    color: var(--df-color-main_text);
    border-bottom: 1px solid var(--df-border-subtle);
    padding-bottom: 0.25em;
    margin-top: 1.2em;
  }

  .preview-body :global(a) {
    color: var(--df-color-link);
    text-decoration: underline;
    cursor: pointer;
  }

  .preview-body :global(blockquote) {
    margin: 0.8em 0;
    padding: 0.2em 1em;
    border-left: 3px solid var(--df-color-border);
    color: var(--df-color-sub_text);
  }

  .preview-body :global(code) {
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    background: var(--df-color-surface);
    padding: 0.12em 0.35em;
    border-radius: 3px;
    font-size: 0.92em;
  }

  .preview-body :global(pre) {
    padding: 10px 14px;
    overflow-x: auto;
    background: var(--df-color-surface);
    border: 1px solid var(--df-color-border);
    border-radius: 5px;
  }

  .preview-body :global(pre code) {
    background: transparent;
    padding: 0;
  }

  .preview-body :global(table) {
    border-collapse: collapse;
    margin: 10px 0;
  }

  .preview-body :global(th),
  .preview-body :global(td) {
    border: 1px solid var(--df-color-border);
    padding: 5px 10px;
  }

  .preview-body :global(th) {
    background: var(--df-color-surface);
  }

  .preview-body :global(.task-list-item) {
    list-style: none;
  }

  .preview-body :global(.task-list-item > input[type="checkbox"]) {
    margin: 0 0.45em 0 -1.25em;
    vertical-align: middle;
  }

  .preview-body :global(.markdown-alert) {
    padding: 8px 12px;
    margin: 10px 0;
    border-left: 4px solid var(--df-status-info);
    background: var(--df-accent-soft);
    border-radius: 0 4px 4px 0;
  }

  .preview-body :global(.markdown-alert-tip) {
    border-left-color: var(--df-status-success);
    background: var(--df-success-soft);
  }

  .preview-body :global(.markdown-alert-warning),
  .preview-body :global(.markdown-alert-important) {
    border-left-color: var(--df-status-warning);
    background: var(--df-warning-soft);
  }

  .preview-body :global(.markdown-alert-caution) {
    border-left-color: var(--df-status-error);
    background: var(--df-error-soft);
  }

  .preview-body :global(.mermaid-block) {
    margin: 12px 0;
    padding: 12px;
    overflow-x: auto;
    background: #ffffff;
    color: #181b22;
    border: 1px solid var(--df-color-border);
    border-radius: 6px;
  }

  .preview-body :global(.mermaid-error) {
    border: 1px solid var(--df-status-error);
    color: var(--df-status-error);
    background: var(--df-error-soft);
    white-space: pre-wrap;
    padding: 8px 12px;
    border-radius: 4px;
  }

  .preview-body :global(img) {
    max-width: 100%;
    height: auto;
  }

  .preview-body :global(img.df-welcome-icon) {
    width: 72px;
    height: 72px;
    display: block;
    margin-bottom: 4px;
  }

  .preview-body :global(.df-img-placeholder) {
    display: inline-block;
    padding: 4px 8px;
    margin: 2px 0;
    font-size: 12px;
    color: var(--df-color-sub_text);
    background: var(--df-color-surface);
    border: 1px dashed var(--df-color-border);
    border-radius: 4px;
  }

  .preview-body :global(.df-sync-active) {
    box-shadow: inset 3px 0 0 var(--df-color-accent);
    padding-left: 8px;
    margin-left: -11px;
    transition: box-shadow 120ms ease;
  }
</style>
