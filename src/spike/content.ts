// [Step 0.2 spike] Test content generators for CodeMirror 6 evaluation.

export const NORMAL_DOC = [
  "# DosFolio Phase 0 Step 0.2 — CodeMirror 6 Evaluation",
  "",
  "これは Electron + Svelte 5 + CodeMirror 6 + Rust サイドカーの検証用エディタです。",
  "等幅フォント桁ずれ確認（日英混在）:",
  "0123456789012345678901234567890123456789",
  "あいうえおかきくけこさしすせそたちつてと",
  "ASCII mix: abcdefg 日本語 test 12345 !@#$%",
  "全角記号：（）「」『』、。・！？　半角: ()[]{}.,!? ",
  "選択範囲テスト: ここを選択して編集・移設テストを行えます。",
].join("\n");

export function generate100kLines(): string {
  const lines = new Array<string>(100_000);
  for (let i = 0; i < 100_000; i++) {
    const num = String(i + 1).padStart(6, "0");
    if (i % 5 === 0) {
      lines[i] = `line ${num}: 日本語と English が混在するテスト行です。let x = ${i};`;
    } else {
      lines[i] = `line ${num}: const value_${i} = "sample text for scrolling performance";`;
    }
  }
  return lines.join("\n");
}

export function generateLongLineDoc(): string {
  const chunk = "0123456789abcdef_日本語テスト_";
  const repeat = Math.ceil(10_000 / chunk.length);
  const longLine = chunk.repeat(repeat).slice(0, 10_000);
  return [
    "# 1行1万文字の長行テスト",
    `次行の文字数: ${longLine.length}`,
    longLine,
    "",
    "長行の直後の通常行です。ここで編集・スクロール・折り返しON/OFFを比較します。",
  ].join("\n");
}

export function generateMixedDoc(): string {
  const chunk = "abcdefghij_漢字かな交じり_";
  const longLine = chunk.repeat(Math.ceil(10_000 / chunk.length)).slice(0, 10_000);
  const lines = new Array<string>(100_000);
  for (let i = 0; i < 100_000; i++) {
    const num = String(i + 1).padStart(6, "0");
    if (i === 50 || i === 50_000 || i === 99_950) {
      lines[i] = `LONG-${num}: ${longLine}`;
    } else {
      lines[i] = `line ${num}: DosFolio mixed workload 日本語 English ${i * 3}`;
    }
  }
  return lines.join("\n");
}
