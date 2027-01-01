<script lang="ts">
  import { flushSync, onMount } from "svelte";
  import { Compartment } from "@codemirror/state";
  import { basicSetup, EditorView } from "codemirror";
  import WorkspaceShell from "./components/WorkspaceShell.svelte";
  import {
    NORMAL_DOC,
    generate100kLines,
    generateLongLineDoc,
    generateMixedDoc,
  } from "./spike/content";
  import { computeStats, formatStats } from "./spike/latency";
  import { createEditorRelocator, type RelocateResult } from "./spike/relocate";
  import {
    BROKEN_MARKDOWN_FIXTURE,
    SANITIZE_CSP_FIXTURE,
    generateControlFixture,
    generateMainFixture,
    measureFixtureStats,
  } from "./spike/previewFixtures";
  import {
    PreviewRenderer,
    computeDistStats,
    formatDist,
    inspectSourcepos,
  } from "./spike/preview";

  // [Step 1.1] Product UI is default; Step 0.2-0.4 harness stays co-located and switchable.
  let viewMode = $state<"product" | "harness">("product");

  // [Step 0.2 spike] UI and measurements for CodeMirror 6 evaluation.
  const wrapCompartment = new Compartment();

  let hostA: HTMLElement;
  let hostB: HTMLElement;
  let previewEl: HTMLElement | undefined = $state();
  let view: EditorView | null = null;
  let previewRenderer: PreviewRenderer | null = null;

  let connected = $state(false);
  let coreVersion = $state<string | null>(null);
  let statusDetail = $state<string | null>("Starting...");

  let activeContent = $state("通常");
  let docMeta = $state("");
  let lineWrap = $state(true);
  let cliFile = $state<SpikeFile | null>(null);

  let hostTarget = $state<"A" | "B">("A");
  let moveCountdown = $state<number | null>(null);
  let moveLog = $state("未実施");

  let manualSamples: number[] = [];
  let autoSamples: number[] = [];
  let manualText = $state("n=0");
  let autoText = $state("n=0");
  let autoRunning = $state(false);

  let pendingKeyTime: number | null = null;
  let pendingKeyRaf = false;
  let countdownTimer: number | null = null;

  // [Step 0.3 spike] Preview performance & diff state
  const DEBOUNCE_MS = 100;
  let showPreview = $state(true);
  let previewMeta = $state("未計測");
  let previewTiming = $state("未計測");
  let previewIdentity = $state("未計測");
  let previewExtra = $state("");
  let previewDebounceTimer: number | null = null;
  let lastEditStoppedAt: number | null = null;
  let suppressAutoPreview = false;
  let warmRunning = $state(false);

  let rpcSamples: number[] = [];
  let convertSamples: number[] = [];
  let diffSamples: number[] = [];
  let mmSamples: number[] = [];
  let totalSamples: number[] = [];
  let debounceSamples: number[] = [];

  // [Step 0.2 spike] Save/restore DOM relocator with IME composition deferral
  const relocator = createEditorRelocator(() => view);

  function updateDocMeta(v: EditorView) {
    docMeta = `${v.state.doc.lines.toLocaleString()}行 / ${v.state.doc.length.toLocaleString()}文字`;
  }

  function recordManualSample(ms: number) {
    manualSamples.push(ms);
    const stats = computeStats(manualSamples);
    manualText = formatStats(stats);
    if (stats.count % 20 === 0) {
      console.log(`[spike:manual] ${manualText}`);
    }
  }

  function recordAutoSample(ms: number) {
    autoSamples.push(ms);
    autoText = formatStats(computeStats(autoSamples));
  }

  function resetMetrics() {
    manualSamples = [];
    autoSamples = [];
    manualText = "n=0";
    autoText = "n=0";
    rpcSamples = [];
    convertSamples = [];
    diffSamples = [];
    mmSamples = [];
    totalSamples = [];
    debounceSamples = [];
    previewTiming = "未計測";
    previewIdentity = "未計測";
    previewExtra = "";
    console.log("[spike] metrics reset");
  }

  function resetPreviewSamples() {
    rpcSamples = [];
    convertSamples = [];
    diffSamples = [];
    mmSamples = [];
    totalSamples = [];
    debounceSamples = [];
  }

  function waitNextRaf(): Promise<void> {
    return new Promise((resolve) => requestAnimationFrame(() => resolve()));
  }

  async function renderPreviewNow(kind: "cold" | "warm", debounceActualMs = 0) {
    const bridge = window.dosfolio;
    if (!view || !bridge || !showPreview) return;
    if (!previewEl) return;
    if (!previewRenderer) {
      previewRenderer = new PreviewRenderer(previewEl);
    }

    const md = view.state.doc.toString();
    if (kind === "cold") {
      previewRenderer.clear();
    }

    const tStart = performance.now();
    let res: RenderMarkdownResult;
    try {
      res = await bridge.renderMarkdown(md);
    } catch (err) {
      previewTiming = `RPCエラー: ${(err as Error).message}`;
      return;
    }
    const rpcMs = performance.now() - tStart;

    const diffRes = await previewRenderer.apply(res.html);
    await waitNextRaf();
    const totalMs = performance.now() - tStart;

    if (debounceActualMs > 0) debounceSamples.push(debounceActualMs);
    rpcSamples.push(rpcMs);
    convertSamples.push(res.convertMs);
    diffSamples.push(diffRes.diffMs);
    mmSamples.push(diffRes.mathMermaidMs);
    totalSamples.push(totalMs);

    const debLabel =
      debounceSamples.length > 0 ? formatDist(computeDistStats(debounceSamples)) : `${DEBOUNCE_MS}ms`;
    previewTiming =
      `[${kind}] (a)deb=${debLabel} | (b)rpc=${formatDist(computeDistStats(rpcSamples))} (comrak=${res.convertMs.toFixed(1)}ms) | (c)diff=${formatDist(computeDistStats(diffSamples))} | (d)katex+mmd=${formatDist(computeDistStats(mmSamples))} | (e)total=${formatDist(computeDistStats(totalSamples))}`;
    previewIdentity =
      `blocks: ${diffRes.reusedBlocks}/${diffRes.totalBlocks} reused (${diffRes.updatedBlocks} upd) | math kept: ${diffRes.mathKept}/${diffRes.mathTotal} | mermaid kept: ${diffRes.mermaidKept}/${diffRes.mermaidTotal} (err=${diffRes.mermaidErrors})`;

    console.log(
      `[step0.3:${kind}] rpc=${rpcMs.toFixed(1)}ms (convert=${res.convertMs.toFixed(1)}ms) diff=${diffRes.diffMs.toFixed(1)}ms math+mmd=${diffRes.mathMermaidMs.toFixed(1)}ms total=${totalMs.toFixed(1)}ms | ${previewIdentity}`,
    );
  }

  function schedulePreviewRender() {
    if (!showPreview || suppressAutoPreview) return;
    lastEditStoppedAt = performance.now();
    if (previewDebounceTimer !== null) {
      window.clearTimeout(previewDebounceTimer);
    }
    previewDebounceTimer = window.setTimeout(() => {
      previewDebounceTimer = null;
      const debounced =
        lastEditStoppedAt !== null ? performance.now() - lastEditStoppedAt : DEBOUNCE_MS;
      void renderPreviewNow("warm", debounced);
    }, DEBOUNCE_MS);
  }

  function loadContent(label: string, text: string, coldPreview = false) {
    if (!view) return;
    if (previewDebounceTimer !== null) {
      window.clearTimeout(previewDebounceTimer);
      previewDebounceTimer = null;
    }
    suppressAutoPreview = true;
    const t0 = performance.now();
    view.dispatch({
      changes: { from: 0, to: view.state.doc.length, insert: text },
      selection: { anchor: 0 },
      scrollIntoView: true,
    });
    suppressAutoPreview = false;
    const elapsed = performance.now() - t0;
    activeContent = label;
    updateDocMeta(view);
    console.log(`[spike] loaded "${label}" (${view.state.doc.lines} lines, ${elapsed.toFixed(1)}ms)`);

    if (coldPreview) {
      const fStats = measureFixtureStats(text);
      previewMeta = `${label}: ${fStats.bytes.toLocaleString()}B / ${fStats.lines}行 / h=${fStats.headings} tbl=${fStats.tables} code=${fStats.codeBlocks} alert=${fStats.alerts} fn=${fStats.footnotes} math=$${fStats.inlineMath}/$$${fStats.displayMath} mmd=${fStats.mermaidBlocks}`;
      resetPreviewSamples();
      void renderPreviewNow("cold");
    }
    view.focus();
  }

  async function runWarmBench(iterations = 10) {
    if (!view || warmRunning || !showPreview) return;
    warmRunning = true;
    resetPreviewSamples();
    try {
      // Ensure a cold render exists before warm iterations
      await renderPreviewNow("cold");
      resetPreviewSamples();

      const docText = view.state.doc.toString();
      const markerIdx = docText.indexOf("の本文です。");
      const editPos = markerIdx >= 0 ? markerIdx : Math.min(200, view.state.doc.length);

      for (let i = 0; i < iterations; i++) {
        suppressAutoPreview = true;
        const insert = i % 2 === 0 ? "A" : "";
        const delLen = i % 2 === 0 ? 0 : 1;
        view.dispatch({
          changes: { from: editPos, to: editPos + delLen, insert },
        });
        suppressAutoPreview = false;
        await renderPreviewNow("warm");
      }
      console.log(`[step0.3:warm-bench] DONE ${previewTiming} | ${previewIdentity}`);
    } finally {
      suppressAutoPreview = false;
      warmRunning = false;
    }
  }

  function runSourceposCheck() {
    if (!previewEl) return;
    const s = inspectSourcepos(previewEl);
    previewExtra = `sourcepos: total=${s.total} missing(alert=${s.missingAlerts}, math=${s.missingMath}, mmd=${s.missingMermaid}, fn=${s.missingFootnotes})`;
    console.log("[step0.3:sourcepos]", s);
  }

  function toggleWrap() {
    if (!view) return;
    lineWrap = !lineWrap;
    view.dispatch({
      effects: wrapCompartment.reconfigure(lineWrap ? EditorView.lineWrapping : []),
    });
    view.focus();
  }

  function jumpToTop() {
    if (!view) return;
    view.dispatch({
      selection: { anchor: 0 },
      effects: EditorView.scrollIntoView(0, { y: "start" }),
    });
    view.focus();
  }

  function jumpToBottom() {
    if (!view) return;
    const end = view.state.doc.length;
    view.dispatch({
      selection: { anchor: end },
      effects: EditorView.scrollIntoView(end, { y: "end" }),
    });
    view.focus();
  }

  function formatRelocateLog(next: "A" | "B", res: RelocateResult): string {
    const tags: string[] = [];
    if (res.deferred) tags.push("IME確定後実行");
    if (res.restoredSelection) tags.push("選択再適用");
    if (res.reappliedScrollOnRaf) tags.push("rAF後scroll再適用");
    const suffix = tags.length > 0 ? ` [${tags.join(", ")}]` : "";
    return `→Host ${next} | scroll: ${Math.round(res.before.scrollTop)}→${Math.round(res.afterScrollTop)} | sel: ${res.before.selFrom}-${res.before.selTo}→${res.afterSelFrom}-${res.afterSelTo} | focus: ${res.before.hadFocus}→${res.afterFocus}${suffix}`;
  }

  function moveEditorDom() {
    if (!view) return;
    const next = hostTarget === "A" ? "B" : "A";
    const targetEl = next === "A" ? hostA : hostB;

    const deferred = relocator.relocate(
      targetEl,
      (res) => {
        moveLog = formatRelocateLog(next, res);
        console.log(`[spike:dom-move] ${moveLog}`);
      },
      () => {
        // 移設先コンテナを同期的に表示状態にしてから appendChild・scrollTop/focus 復元を行う
        flushSync(() => {
          hostTarget = next;
        });
      },
    );

    if (deferred) {
      moveLog = `IME未確定中のため確定後に Host ${next} へ移設予定`;
      console.log(`[spike:dom-move] ${moveLog}`);
    }
  }

  function scheduleMoveDom() {
    if (countdownTimer !== null) return;
    moveCountdown = 3;
    countdownTimer = window.setInterval(() => {
      if (moveCountdown === null) return;
      moveCountdown -= 1;
      if (moveCountdown <= 0) {
        window.clearInterval(countdownTimer!);
        countdownTimer = null;
        moveCountdown = null;
        moveEditorDom();
      }
    }, 1000);
  }

  function runAutoInject(total = 200) {
    if (!view || autoRunning) return;
    autoRunning = true;
    autoSamples = [];
    autoText = "計測中...";
    const chars = "abcdefghijklmnopqrstuvwxyz0123456789あいうえお";
    let step = 0;

    const tick = () => {
      if (!view || step >= total) {
        autoRunning = false;
        const stats = computeStats(autoSamples);
        autoText = formatStats(stats);
        console.log(`[spike:auto] ${autoText}`);
        return;
      }
      const ch = chars[step % chars.length];
      const pos = view.state.selection.main.head;
      const t0 = performance.now();
      view.dispatch({
        changes: { from: pos, insert: ch },
        selection: { anchor: pos + ch.length },
      });
      step += 1;
      requestAnimationFrame(() => {
        recordAutoSample(performance.now() - t0);
        requestAnimationFrame(tick);
      });
    };

    requestAnimationFrame(tick);
  }

  onMount(() => {
    const cm = new EditorView({
      doc: NORMAL_DOC,
      extensions: [
        basicSetup,
        wrapCompartment.of(EditorView.lineWrapping),
        EditorView.domEventHandlers({
          keydown(event) {
            if (event.metaKey || event.ctrlKey || event.altKey) return false;
            pendingKeyTime = performance.now();
            return false;
          },
          compositionstart() {
            relocator.onCompositionStart();
            return false;
          },
          compositionupdate() {
            pendingKeyTime = performance.now();
            return false;
          },
          compositionend() {
            relocator.onCompositionEnd();
            return false;
          },
        }),
        EditorView.updateListener.of((update) => {
          if (update.docChanged) {
            updateDocMeta(update.view);
            schedulePreviewRender();
            if (pendingKeyTime !== null && !pendingKeyRaf) {
              const t0 = pendingKeyTime;
              pendingKeyTime = null;
              pendingKeyRaf = true;
              requestAnimationFrame(() => {
                pendingKeyRaf = false;
                recordManualSample(performance.now() - t0);
              });
            }
          }
        }),
        EditorView.theme({
          "&": {
            height: "100%",
            fontSize: "15px",
          },
          ".cm-scroller": {
            fontFamily:
              'ui-monospace, SFMono-Regular, Menlo, Consolas, "Hiragino Kaku Gothic ProN", "Noto Sans Mono CJK JP", "Noto Sans CJK JP", monospace',
            lineHeight: "1.6",
          },
          ".cm-content": {
            padding: "12px 16px",
          },
        }),
      ],
      parent: hostA,
    });

    view = cm;
    updateDocMeta(cm);
    if (viewMode === "harness") {
      cm.focus();
    }

    let unsubscribe: (() => void) | undefined;
    const bridge = window.dosfolio;
    if (bridge) {
      const applyStatus = (status: {
        connected: boolean;
        version: string | null;
        detail: string | null;
      }) => {
        const becameConnected = !connected && status.connected;
        connected = status.connected;
        coreVersion = status.version;
        statusDetail = status.detail;
        if (becameConnected) {
          requestAnimationFrame(() => {
            void bridge.markEditorReady?.();
          });
          if (showPreview) {
            void renderPreviewNow("cold");
          }
        }
      };

      bridge.getSidecarStatus().then(applyStatus).catch(() => {
        connected = false;
        statusDetail = "Failed to get status";
      });
      unsubscribe = bridge.onSidecarStatus(applyStatus);

      bridge.getSpikeFile?.().then((file) => {
        if (file && !file.error) {
          cliFile = file;
          const label = file.path.split(/[\\/]/).pop() || file.path;
          loadContent(`file:${label}`, file.content, true);
        }
      });
    } else {
      connected = false;
      statusDetail = "preload bridge not connected";
    }

    return () => {
      if (countdownTimer !== null) {
        window.clearInterval(countdownTimer);
      }
      if (previewDebounceTimer !== null) {
        window.clearTimeout(previewDebounceTimer);
      }
      unsubscribe?.();
      cm.destroy();
      view = null;
      previewRenderer = null;
    };
  });
</script>

<div class={["product-container", viewMode !== "product" && "hidden-shell"]}>
  <WorkspaceShell
    {connected}
    {coreVersion}
    {statusDetail}
    onOpenHarness={() => (viewMode = "harness")}
  />
</div>

<div class={["shell", viewMode !== "harness" && "hidden-shell"]}>
  <!-- [Step 0.2 + 0.3 spike] Dev toolbar -->
  <header class="spike-bar">
    <div class="group">
      <button onclick={() => (viewMode = "product")}>← 製品 UI に戻る</button>
    </div>
    <div class="group">
      <button onclick={() => loadContent("通常", NORMAL_DOC)}>通常</button>
      <button onclick={() => loadContent("10万行", generate100kLines())}>10万行</button>
      <button onclick={() => loadContent("1万文字長行", generateLongLineDoc())}>1万文字長行</button>
      <button onclick={() => loadContent("混在", generateMixedDoc())}>混在</button>
      {#if cliFile}
        <button
          onclick={() => {
            if (!cliFile) return;
            const label = cliFile.path.split(/[\\/]/).pop() || cliFile.path;
            loadContent(`file:${label}`, cliFile.content, true);
          }}
        >
          起動ファイル
        </button>
      {/if}
    </div>
    <div class="group">
      <button onclick={toggleWrap}>折り返し: {lineWrap ? "ON" : "OFF"}</button>
      <button onclick={jumpToTop}>先頭</button>
      <button onclick={jumpToBottom}>末尾</button>
      <button onclick={() => runAutoInject(200)} disabled={autoRunning}>
        {autoRunning ? "投入中..." : "自動投入(200回)"}
      </button>
      <button onmousedown={(e) => e.preventDefault()} onclick={moveEditorDom}>
        DOM移設 (現在: {hostTarget})
      </button>
      <button
        onmousedown={(e) => e.preventDefault()}
        onclick={scheduleMoveDom}
        disabled={moveCountdown !== null}
      >
        {moveCountdown !== null ? `${moveCountdown}秒後に移設...` : "3秒後にDOM移設"}
      </button>
      <button onclick={resetMetrics}>計測リセット</button>
    </div>
    <div class="group preview-group">
      <button onclick={() => loadContent("MD主素材", generateMainFixture(), true)}>
        MD主素材(100KB)
      </button>
      <button onclick={() => loadContent("MD対照", generateControlFixture(), true)}>
        MD対照(100KB)
      </button>
      <button onclick={() => loadContent("壊れたMD", BROKEN_MARKDOWN_FIXTURE, true)}>
        壊れたMD
      </button>
      <button onclick={() => loadContent("サニタイズ確認", SANITIZE_CSP_FIXTURE, true)}>
        サニタイズ確認
      </button>
      <button onclick={() => void renderPreviewNow("cold")}>コールド描画</button>
      <button onclick={() => void runWarmBench(10)} disabled={warmRunning}>
        {warmRunning ? "計測中..." : "ウォーム連続(10回)"}
      </button>
      <button onclick={runSourceposCheck}>sourcepos検査</button>
      <button
        onclick={() => {
          showPreview = !showPreview;
          if (!showPreview) previewRenderer = null;
        }}
      >
        プレビュー: {showPreview ? "ON" : "OFF"}
      </button>
    </div>
  </header>

  <div class="panes">
    <div class="hosts">
      <div class={["host", "host-a", hostTarget === "A" && "active"]} bind:this={hostA}></div>
      <div class={["host", "host-b", hostTarget === "B" && "active"]} bind:this={hostB}></div>
    </div>
    {#if showPreview}
      <section class="preview-pane" bind:this={previewEl}></section>
    {/if}
  </div>

  <!-- [Step 0.2 spike] Dev metrics bar -->
  <div class="metrics-bar">
    <span><strong>{activeContent}</strong> ({docMeta})</span>
    <span>実打鍵: {manualText}</span>
    <span>自動投入: {autoText}</span>
    <span>移設: {moveLog}</span>
  </div>

  <!-- [Step 0.3 spike] Preview metrics bar -->
  <div class="metrics-bar preview-metrics">
    <span>{previewMeta}</span>
    <span>{previewTiming}</span>
    <span>{previewIdentity}</span>
    {#if previewExtra}<span>{previewExtra}</span>{/if}
  </div>

  <footer class={["status-bar", !connected && "disconnected"]}>
    <span class={["dot", connected && "on"]}></span>
    <span>
      {#if connected}
        サイドカー: 接続済み{#if coreVersion}（core v{coreVersion}）{/if}
      {:else}
        サイドカー: 未接続{#if statusDetail}（{statusDetail}）{/if}
      {/if}
    </span>
  </footer>
</div>

<style>
  .shell {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
  }

  .product-container {
    width: 100%;
    height: 100%;
  }

  .hidden-shell {
    display: none !important;
  }

  .spike-bar {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 12px;
    padding: 6px 10px;
    font-size: 12px;
    border-bottom: 1px solid #8884;
  }

  .group {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .preview-group {
    border-left: 1px solid #8884;
    padding-left: 10px;
  }

  .spike-bar button {
    font-size: 12px;
    padding: 3px 8px;
    cursor: pointer;
  }

  .panes {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: row;
  }

  .hosts {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .host {
    display: none;
    flex: 1;
    min-height: 0;
    width: 100%;
  }

  .host.active {
    display: block;
  }

  .host-b.active {
    outline: 2px dashed #3b82f6;
    outline-offset: -2px;
  }

  .preview-pane {
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow: auto;
    padding: 12px 18px;
    border-left: 1px solid #8884;
    line-height: 1.6;
    font-size: 14px;
  }

  .preview-pane :global(table) {
    border-collapse: collapse;
    margin: 8px 0;
  }

  .preview-pane :global(th),
  .preview-pane :global(td) {
    border: 1px solid #8886;
    padding: 4px 10px;
  }

  .preview-pane :global(pre) {
    padding: 8px 12px;
    overflow-x: auto;
    background: #8882;
    border-radius: 4px;
  }

  .preview-pane :global(.markdown-alert) {
    padding: 8px 12px;
    margin: 8px 0;
    border-left: 4px solid #3b82f6;
    background: #3b82f618;
  }

  .preview-pane :global(.markdown-alert-warning) {
    border-left-color: #d97706;
    background: #d9770618;
  }

  .preview-pane :global(.mermaid-block) {
    margin: 12px 0;
    overflow-x: auto;
  }

  .preview-pane :global(.mermaid-error) {
    border: 1px solid #dc2626;
    color: #dc2626;
    white-space: pre-wrap;
  }

  .metrics-bar {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 14px;
    padding: 4px 12px;
    font-size: 11px;
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    border-top: 1px solid #8883;
    opacity: 0.9;
  }

  .preview-metrics {
    background: #8881;
  }

  .status-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 12px;
    font-size: 12px;
    border-top: 1px solid #8884;
    opacity: 0.9;
  }

  .status-bar.disconnected {
    color: #c2410c;
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #dc2626;
    flex-shrink: 0;
  }

  .dot.on {
    background: #16a34a;
  }
</style>
