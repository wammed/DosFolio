<script lang="ts">
  import { flushSync, onMount } from "svelte";
  import { Compartment } from "@codemirror/state";
  import { basicSetup, EditorView } from "codemirror";
  import {
    NORMAL_DOC,
    generate100kLines,
    generateLongLineDoc,
    generateMixedDoc,
  } from "./spike/content";
  import { computeStats, formatStats } from "./spike/latency";
  import { createEditorRelocator, type RelocateResult } from "./spike/relocate";

  // [Step 0.2 spike] UI and measurements for CodeMirror 6 evaluation.
  const wrapCompartment = new Compartment();

  let hostA: HTMLElement;
  let hostB: HTMLElement;
  let view: EditorView | null = null;

  let connected = $state(false);
  let coreVersion = $state<string | null>(null);
  let statusDetail = $state<string | null>("起動中...");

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
    console.log("[spike] metrics reset");
  }

  function loadContent(label: string, text: string) {
    if (!view) return;
    const t0 = performance.now();
    view.dispatch({
      changes: { from: 0, to: view.state.doc.length, insert: text },
      selection: { anchor: 0 },
      scrollIntoView: true,
    });
    const elapsed = performance.now() - t0;
    activeContent = label;
    updateDocMeta(view);
    console.log(`[spike] loaded "${label}" (${view.state.doc.lines} lines, ${elapsed.toFixed(1)}ms)`);
    view.focus();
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
    cm.focus();

    let unsubscribe: (() => void) | undefined;
    const bridge = window.dosfolio;
    if (bridge) {
      const applyStatus = (status: {
        connected: boolean;
        version: string | null;
        detail: string | null;
      }) => {
        connected = status.connected;
        coreVersion = status.version;
        statusDetail = status.detail;
      };

      bridge.getSidecarStatus().then(applyStatus).catch(() => {
        connected = false;
        statusDetail = "状態取得に失敗しました";
      });
      unsubscribe = bridge.onSidecarStatus(applyStatus);

      bridge.getSpikeFile?.().then((file) => {
        if (file && !file.error) {
          cliFile = file;
          const label = file.path.split(/[\\/]/).pop() || file.path;
          loadContent(`file:${label}`, file.content);
        }
      });
    } else {
      connected = false;
      statusDetail = "preload 未接続";
    }

    return () => {
      if (countdownTimer !== null) {
        window.clearInterval(countdownTimer);
      }
      unsubscribe?.();
      cm.destroy();
      view = null;
    };
  });
</script>

<div class="shell">
  <!-- [Step 0.2 spike] Dev toolbar -->
  <header class="spike-bar">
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
            loadContent(`file:${label}`, cliFile.content);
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
      <button
        onmousedown={(e) => e.preventDefault()}
        onclick={moveEditorDom}
      >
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
  </header>

  <div class="hosts">
    <div class={["host", "host-a", hostTarget === "A" && "active"]} bind:this={hostA}></div>
    <div class={["host", "host-b", hostTarget === "B" && "active"]} bind:this={hostB}></div>
  </div>

  <!-- [Step 0.2 spike] Dev metrics bar -->
  <div class="metrics-bar">
    <span><strong>{activeContent}</strong> ({docMeta})</span>
    <span>実打鍵: {manualText}</span>
    <span>自動投入: {autoText}</span>
    <span>移設: {moveLog}</span>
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

  .spike-bar button {
    font-size: 12px;
    padding: 3px 8px;
    cursor: pointer;
  }

  .hosts {
    flex: 1;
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
