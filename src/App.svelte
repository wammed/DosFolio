<script lang="ts">
  import { onMount } from "svelte";
  import { basicSetup, EditorView } from "codemirror";

  const initialDoc = [
    "# DosFolio Phase 0 Step 0.1 — IME Verification",
    "",
    "これは Tauri 2 + Svelte 5 + CodeMirror 6 の最小殻です。",
    "日本語と English が混在するテキストの入力・変換・確定を確認します。",
    "選択範囲の置換テスト: ここを選択して日本語を入力してください。",
    "折り返し確認用の長めの行です。The quick brown fox jumps over the lazy dog. 今日は良い天気ですね。明日も晴れるとよいのですが、まずは WebView 上での日本語 IME 挙動を丁寧に検証します。",
  ].join("\n");

  let editorHost: HTMLElement;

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

    return () => {
      view.destroy();
    };
  });
</script>

<div class="split">
  <section class="pane">
    <div class="label">CodeMirror 6</div>
    <main class="editor-shell" bind:this={editorHost}></main>
  </section>
  <section class="pane textarea-pane">
    <div class="label">Plain textarea</div>
    <textarea class="plain-textarea" rows="6" placeholder="ここに日本語を入力して比較"></textarea>
  </section>
</div>

<style>
  .split {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
  }

  .pane {
    display: flex;
    flex-direction: column;
    min-height: 0;
    flex: 1;
  }

  .textarea-pane {
    flex: 0 0 180px;
    border-top: 1px solid #8884;
  }

  .label {
    padding: 4px 12px;
    font-size: 12px;
    opacity: 0.7;
    border-bottom: 1px solid #8882;
  }

  .editor-shell {
    flex: 1;
    min-height: 0;
    width: 100%;
  }

  .plain-textarea {
    flex: 1;
    width: 100%;
    box-sizing: border-box;
    border: 0;
    padding: 12px 16px;
    font-size: 15px;
    line-height: 1.6;
    font-family: inherit;
    resize: none;
    outline: none;
  }
</style>
