<script lang="ts">
  import { onMount } from "svelte";
  import { basicSetup, EditorView } from "codemirror";

  const initialDoc = [
    "# DosFolio Phase 0 Step 0.1E — Electron + Rust Sidecar",
    "",
    "これは Electron + Svelte 5 + CodeMirror 6 + Rust サイドカーの最小殻です。",
    "日本語と English が混在するテキストの入力・変換・確定を確認します。",
    "選択範囲の置換テスト: ここを選択して日本語を入力してください。",
    "折り返し確認用の長めの行です。The quick brown fox jumps over the lazy dog. 今日は良い天気ですね。明日も晴れるとよいのですが、まずは Electron 上での日本語 IME 挙動を丁寧に検証します。",
  ].join("\n");

  let editorHost: HTMLElement;
  let connected = $state(false);
  let coreVersion = $state<string | null>(null);
  let statusDetail = $state<string | null>("起動中...");

  onMount(() => {
    const view = new EditorView({
      doc: initialDoc,
      extensions: [
        basicSetup,
        EditorView.lineWrapping,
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
      parent: editorHost,
    });

    view.focus();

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
    } else {
      connected = false;
      statusDetail = "preload 未接続";
    }

    return () => {
      unsubscribe?.();
      view.destroy();
    };
  });
</script>

<div class="shell">
  <main class="editor-shell" bind:this={editorHost}></main>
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

  .editor-shell {
    flex: 1;
    min-height: 0;
    width: 100%;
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
