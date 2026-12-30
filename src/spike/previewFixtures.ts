// [Step 0.3 spike] Deterministic Markdown fixtures for preview benchmarking and verification.

export interface FixtureStats {
  bytes: number;
  lines: number;
  headings: number;
  tables: number;
  codeBlocks: number;
  alerts: number;
  footnotes: number;
  displayMath: number;
  inlineMath: number;
  mermaidBlocks: number;
}

const MATH_BLOCKS = [
  "$$\nE = mc^2 + \\sum_{i=1}^{n} \\frac{a_i}{1 + x_i^2}\n$$",
  "$$\n\\int_{-\\infty}^{\\infty} e^{-x^2}\\,dx = \\sqrt{\\pi}\n$$",
  "$$\n\\mathbf{A}\\mathbf{x} = \\lambda \\mathbf{x}, \\quad \\det(\\mathbf{A} - \\lambda \\mathbf{I}) = 0\n$$",
  "$$\nf(x) = \\frac{1}{\\sigma\\sqrt{2\\pi}} \\exp\\left(-\\frac{(x-\\mu)^2}{2\\sigma^2}\\right)\n$$",
  "$$\n\\nabla \\cdot \\mathbf{E} = \\frac{\\rho}{\\varepsilon_0}, \\quad \\nabla \\times \\mathbf{B} = \\mu_0 \\mathbf{J}\n$$",
  "$$\n\\mathcal{L}(\\theta) = -\\sum_{k=1}^{K} y_k \\log \\hat{y}_k(\\theta)\n$$",
  "$$\n\\lim_{n \\to \\infty} \\left(1 + \\frac{1}{n}\\right)^n = e\n$$",
  "$$\nS_N = \\sum_{k=1}^{N} \\frac{1}{k^2} \\xrightarrow{N\\to\\infty} \\frac{\\pi^2}{6}\n$$",
];

const MERMAID_BLOCKS = [
  "```mermaid\nflowchart LR\n  A[Editor] --> B[Sidecar]\n  B --> C[comrak]\n  C --> D[ammonia]\n  D --> E[Diff]\n```",
  "```mermaid\nsequenceDiagram\n  participant UI as Renderer\n  participant Main as Electron Main\n  participant Core as dosfolio-core\n  UI->>Main: renderMarkdown\n  Main->>Core: NDJSON-RPC\n  Core-->>Main: html + convertMs\n  Main-->>UI: result\n```",
  "```mermaid\nstateDiagram-v2\n  [*] --> Idle\n  Idle --> Debouncing: edit\n  Debouncing --> Rendering: 100ms\n  Rendering --> Idle: done\n```",
  "```mermaid\nflowchart TD\n  Start[Start] --> Check{Dirty?}\n  Check -- Yes --> Render[Render block]\n  Check -- No --> Keep[Reuse DOM node]\n```",
  "```mermaid\nflowchart LR\n  M1[Markdown] --> M2[AST]\n  M2 --> M3[HTML]\n  M3 --> M4[Sanitized]\n```",
  "```mermaid\nsequenceDiagram\n  User->>CodeMirror: keydown\n  CodeMirror->>Preview: schedule\n  Preview->>KaTeX: render math\n```",
  "```mermaid\nstateDiagram-v2\n  [*] --> Clean\n  Clean --> Modified: input\n  Modified --> Clean: save\n```",
  "```mermaid\nflowchart TD\n  Root[DosFolio] --> Left[CodeMirror 6]\n  Root --> Right[Preview]\n  Root --> Core[Rust Sidecar]\n```",
];

const CODE_SNIPPETS = [
  "```rust\npub fn compute_score(items: &[i32]) -> i64 {\n    items.iter().map(|v| (*v as i64) * 2 + 1).sum()\n}\n```",
  "```typescript\nexport function clamp(value: number, min: number, max: number): number {\n  return Math.min(max, Math.max(min, value));\n}\n```",
  "```bash\ncargo test --workspace --all-targets\nnpm run check && npm run build\n```",
  "```json\n{\n  \"name\": \"dosfolio\",\n  \"protocolVersion\": 1,\n  \"features\": [\"gfm\", \"alerts\", \"footnotes\", \"math\", \"mermaid\"]\n}\n```",
];

function buildSection(index: number, includeHeavy: boolean): string {
  const parts: string[] = [];
  parts.push(`## セクション ${index}: プレビュー検証と差分適用`);
  parts.push(
    includeHeavy
      ? `これはセクション ${index} の本文です。編集時のウォーム再描画では、この段落の 1 文字だけを書き換えても、他の数式 $x_{${index}} + y_{${index}} = z$ や Mermaid 図が再描画されずに残ることを確認します。`
      : `これはセクション ${index} の対照本文です。数式や Mermaid 図を含めない同規模（100KB 級）の Markdown で、comrak 変換・ammonia サニタイズ・差分適用の寄与を切り分けます。`,
  );
  parts.push(
    [
      `- 箇条書き項目 ${index}-1: 日本語と English の混在テスト`,
      `- 箇条書き項目 ${index}-2: パフォーマンス計測ターゲット 300ms`,
      `  - ネスト項目 ${index}-2a: DOM ノード同一性の検証`,
    ].join("\n"),
  );
  if (index % 3 === 0) {
    parts.push(
      [
        "| 項目 | 目標 | 状態 |",
        "| --- | --- | --- |",
        `| デバウンス ${index} | 100ms | 計測中 |`,
        `| 描画完了 ${index} | 300ms | 計測中 |`,
      ].join("\n"),
    );
  }
  if (index % 4 === 0) {
    parts.push(CODE_SNIPPETS[index % CODE_SNIPPETS.length]);
  }
  if (index % 5 === 0) {
    parts.push(
      index % 10 === 0
        ? `> [!WARNING]\n> セクション ${index} の警告 Alert です。sourcepos の精度を確認します。`
        : `> [!NOTE]\n> セクション ${index} の補足 Alert です。脚注[^fn-${index}]も確認します。\n\n[^fn-${index}]: セクション ${index} の脚注本文。`,
    );
  } else if (index % 7 === 0) {
    parts.push(
      `> 引用ブロック ${index}: 小さな編集で未変更ブロックが再描画されないことを保証する。`,
    );
  }

  if (includeHeavy && index <= MATH_BLOCKS.length) {
    parts.push(`### 数式ブロック ${index}`);
    parts.push(MATH_BLOCKS[index - 1]);
  }
  if (includeHeavy && index <= MERMAID_BLOCKS.length) {
    parts.push(`### Mermaid 図 ${index}`);
    parts.push(MERMAID_BLOCKS[index - 1]);
  }

  return parts.join("\n\n");
}

function buildSizedMarkdown(includeHeavy: boolean, targetBytes = 102_400): string {
  const header = includeHeavy
    ? "# DosFolio Step 0.3 主素材（100KB 級・数式／Mermaid 含む）\n\n未許可外部画像の確認（CSP でブロックされること）:\n\n![blocked external image](https://example.invalid/dosfolio-csp-test.png)\n\n"
    : "# DosFolio Step 0.3 対照素材（100KB 級・数式／Mermaid なし）\n\n";

  const chunks: string[] = [header.trimEnd()];
  const encoder = new TextEncoder();
  let bytes = encoder.encode(chunks[0]).length;
  let i = 1;
  while (bytes < targetBytes && i <= 500) {
    const section = buildSection(i, includeHeavy);
    chunks.push(section);
    bytes += encoder.encode(section).length + 2;
    i += 1;
  }
  return chunks.join("\n\n");
}

export function generateMainFixture(): string {
  return buildSizedMarkdown(true, 102_400);
}

export function generateControlFixture(): string {
  return buildSizedMarkdown(false, 102_400);
}

export const BROKEN_MARKDOWN_FIXTURE = [
  "# 壊れた Markdown 劣化表示テスト",
  "",
  "正常な段落です。下のブロックが壊れていても全体は崩れないことを確認します。",
  "",
  "## 壊れた数式",
  "$$",
  "\\frac{1}{2 + \\sqrt{",
  "$$",
  "",
  "## 構文エラーの Mermaid",
  "```mermaid",
  "flowchart LR",
  "  A[Broken --> B[Missing bracket",
  "  %%% invalid syntax !!!",
  "```",
  "",
  "## 未閉じのコードフェンス",
  "```rust",
  "fn unclosed() {",
  "    println!(\"still rendering\");",
].join("\n");

export const SANITIZE_CSP_FIXTURE = [
  "# サニタイズ & CSP 検証（D27）",
  "",
  "危険な要素が除去・無効化され、安全な要素だけ残ることを確認します。",
  "",
  "<script>window.__xss_ran = true; alert('xss')</script>",
  "<iframe src=\"https://example.com\"></iframe>",
  "<form action=\"https://evil.example\"><input name=\"secret\" value=\"123\"><button type=\"submit\">Submit</button></form>",
  "<p onclick=\"window.__xss_click = true\">イベントハンドラ付き段落（onclick が除去されること）</p>",
  "<a href=\"javascript:alert('js')\">javascript: HTMLリンク</a>",
  "[javascript: MDリンク](javascript:alert('js'))",
  "![外部画像テスト](https://example.invalid/blocked.png)",
  "",
  "<div class=\"ok\"><strong>安全な strong タグは残ること</strong></div>",
  "",
  "数式と Mermaid もサニタイズで壊れないこと:",
  "",
  "$$",
  "a^2 + b^2 = c^2",
  "$$",
  "",
  "```mermaid",
  "flowchart LR",
  "  Safe[Sanitized] --> OK[Rendered]",
  "```",
].join("\n");

export function measureFixtureStats(markdown: string): FixtureStats {
  const bytes = new TextEncoder().encode(markdown).length;
  const lines = markdown.split("\n").length;
  const headings = (markdown.match(/^#{1,6}\s/gm) ?? []).length;
  const tables = (markdown.match(/^\| --- \|/gm) ?? []).length;
  const mermaidBlocks = (markdown.match(/^```mermaid\b/gm) ?? []).length;
  const allFences = (markdown.match(/^```[a-zA-Z0-9_-]*\s*$/gm) ?? []).length;
  const codeBlocks = Math.max(0, allFences - mermaidBlocks);
  const alerts = (markdown.match(/^> \[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]/gm) ?? []).length;
  const footnotes = (markdown.match(/^\[\^[^\]]+\]:/gm) ?? []).length;
  const displayMath = Math.floor((markdown.match(/^\$\$\s*$/gm) ?? []).length / 2);
  const inlineMath = (markdown.match(/(?<!\$)\$(?!\$)[^$\n]+\$(?!\$)/g) ?? []).length;

  return {
    bytes,
    lines,
    headings,
    tables,
    codeBlocks,
    alerts,
    footnotes,
    displayMath,
    inlineMath,
    mermaidBlocks,
  };
}
