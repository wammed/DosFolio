// [Step 0.3 spike] Block-level DOM diffing, KaTeX/Mermaid rendering, and timing helpers.

import katex from "katex";
import mermaid from "mermaid";

let mermaidInitialized = false;
let mermaidSeq = 0;
let previewWarmUpPromise: Promise<number> | null = null;

function ensureMermaid() {
  if (mermaidInitialized) return;
  mermaid.initialize({
    startOnLoad: false,
    securityLevel: "strict",
    theme: "default",
  });
  mermaidInitialized = true;
}

/**
 * Initializes KaTeX and Mermaid ahead of the first preview open (D37).
 * Resolves to the elapsed warm-up duration in milliseconds.
 */
export function warmUpPreviewLibraries(): Promise<number> {
  if (previewWarmUpPromise) return previewWarmUpPromise;
  previewWarmUpPromise = (async () => {
    const t0 = performance.now();
    ensureMermaid();
    try {
      katex.renderToString("x", { displayMode: false, throwOnError: false, strict: false });
    } catch {
      // Ignore warm-up failure; real render reports errors.
    }
    try {
      await mermaid.parse("graph LR\n  A-->B");
    } catch {
      // Ignore parse warm-up failure.
    }
    return performance.now() - t0;
  })();
  return previewWarmUpPromise;
}

export interface DistStats {
  count: number;
  median: number;
  p95: number;
  max: number;
}

export function computeDistStats(samples: number[]): DistStats {
  const count = samples.length;
  if (count === 0) return { count: 0, median: 0, p95: 0, max: 0 };
  const sorted = [...samples].sort((a, b) => a - b);
  const mid = Math.floor(count / 2);
  const median = count % 2 === 0 ? (sorted[mid - 1] + sorted[mid]) / 2 : sorted[mid];
  const p95Idx = Math.min(count - 1, Math.ceil(count * 0.95) - 1);
  return {
    count,
    median,
    p95: sorted[p95Idx],
    max: sorted[count - 1],
  };
}

export function formatDist(stats: DistStats): string {
  if (stats.count === 0) return "n=0";
  return `n=${stats.count} med=${stats.median.toFixed(1)} p95=${stats.p95.toFixed(1)} max=${stats.max.toFixed(1)}ms`;
}

export interface BlockDiffResult {
  diffMs: number;
  mathMermaidMs: number;
  totalBlocks: number;
  reusedBlocks: number;
  updatedBlocks: number;
  mathRendered: number;
  mermaidRendered: number;
  mermaidErrors: number;
  mathKept: number;
  mathTotal: number;
  mermaidKept: number;
  mermaidTotal: number;
}

interface BlockRecord {
  key: string;
  el: Element;
}

function normalizeForKey(el: Element): string {
  const clone = el.cloneNode(true) as Element;
  clone.removeAttribute("data-sourcepos");
  for (const child of clone.querySelectorAll("[data-sourcepos]")) {
    child.removeAttribute("data-sourcepos");
  }
  return clone.outerHTML;
}

function syncSourcepos(liveEl: Element, incomingEl: Element) {
  const nextPos = incomingEl.getAttribute("data-sourcepos");
  if (nextPos !== null) {
    if (liveEl.getAttribute("data-sourcepos") !== nextPos) {
      liveEl.setAttribute("data-sourcepos", nextPos);
    }
  } else {
    liveEl.removeAttribute("data-sourcepos");
  }
  const liveKids = liveEl.querySelectorAll("[data-sourcepos]");
  const nextKids = incomingEl.querySelectorAll("[data-sourcepos]");
  const len = Math.min(liveKids.length, nextKids.length);
  for (let i = 0; i < len; i++) {
    const pos = nextKids[i].getAttribute("data-sourcepos");
    if (pos !== null && liveKids[i].getAttribute("data-sourcepos") !== pos) {
      liveKids[i].setAttribute("data-sourcepos", pos);
    }
  }
}

export class PreviewRenderer {
  private container: HTMLElement;
  private records: BlockRecord[] = [];
  private mathNodeSet = new Set<Element>();
  private mermaidNodeSet = new Set<Element>();

  constructor(container: HTMLElement) {
    this.container = container;
  }

  clear() {
    this.container.innerHTML = "";
    this.records = [];
    this.mathNodeSet.clear();
    this.mermaidNodeSet.clear();
  }

  async apply(sanitizedHtml: string): Promise<BlockDiffResult> {
    ensureMermaid();

    const prevMath = new Set(this.mathNodeSet);
    const prevMermaid = new Set(this.mermaidNodeSet);
    const prevScroll = this.container.scrollTop;

    // (c) HTML parse + keyed block diff
    const tDiff0 = performance.now();
    const tpl = document.createElement("template");
    tpl.innerHTML = sanitizedHtml;
    const incomingEls = Array.from(tpl.content.children);

    // Build pools of existing live nodes by normalized HTML key (without data-sourcepos)
    const pool = new Map<string, BlockRecord[]>();
    for (const rec of this.records) {
      const list = pool.get(rec.key);
      if (list) list.push(rec);
      else pool.set(rec.key, [rec]);
    }

    const nextRecords: BlockRecord[] = [];
    const newEls: Element[] = [];
    let reusedBlocks = 0;
    let updatedBlocks = 0;

    for (const incoming of incomingEls) {
      const key = normalizeForKey(incoming);
      const bucket = pool.get(key);
      const reused = bucket && bucket.length > 0 ? bucket.shift()! : null;
      if (reused) {
        syncSourcepos(reused.el, incoming);
        nextRecords.push({ key, el: reused.el });
        reusedBlocks += 1;
      } else {
        const adopted = document.importNode(incoming, true);
        nextRecords.push({ key, el: adopted });
        newEls.push(adopted);
        updatedBlocks += 1;
      }
    }

    // Reconcile DOM children in place without replacing unchanged nodes
    let cursor: ChildNode | null = this.container.firstChild;
    for (const rec of nextRecords) {
      if (rec.el === cursor) {
        cursor = cursor.nextSibling;
      } else {
        this.container.insertBefore(rec.el, cursor);
      }
    }
    while (cursor) {
      const next = cursor.nextSibling;
      this.container.removeChild(cursor);
      cursor = next;
    }

    this.records = nextRecords;
    const diffMs = performance.now() - tDiff0;

    // (d) Render KaTeX and Mermaid only on newly inserted / modified blocks
    const tMm0 = performance.now();
    let mathRendered = 0;
    let mermaidRendered = 0;
    let mermaidErrors = 0;

    for (const el of newEls) {
      const mathEls = el.querySelectorAll("span[data-math-style], code[data-math-style]");
      const targets: Element[] = [];
      if (el.matches("span[data-math-style], code[data-math-style]")) {
        targets.push(el);
      }
      for (const m of mathEls) targets.push(m);

      for (const m of targets) {
        const style = m.getAttribute("data-math-style");
        const tex = m.textContent ?? "";
        const displayMode = style === "display";
        try {
          katex.render(tex, m as HTMLElement, {
            displayMode,
            throwOnError: false,
            strict: false,
          });
          m.setAttribute("data-math-rendered", "true");
        } catch (err) {
          m.textContent = `[KaTeX error] ${(err as Error).message}`;
        }
        mathRendered += 1;
      }

      const mermaidCodes = el.matches("pre")
        ? el.querySelectorAll(":scope > code.language-mermaid")
        : el.querySelectorAll("pre > code.language-mermaid");
      for (const code of mermaidCodes) {
        const pre = code.parentElement;
        if (!pre) continue;
        const src = code.textContent ?? "";
        const id = `dosfolio-mermaid-${++mermaidSeq}`;
        try {
          const { svg } = await mermaid.render(id, src);
          const wrapper = document.createElement("div");
          wrapper.className = "mermaid-block";
          wrapper.setAttribute("data-mermaid-rendered", "true");
          const pos = pre.getAttribute("data-sourcepos");
          if (pos) wrapper.setAttribute("data-sourcepos", pos);
          wrapper.innerHTML = svg;
          // If the pre itself was the top-level block, update record reference
          if (pre === el) {
            const idx = this.records.findIndex((r) => r.el === pre);
            if (idx >= 0) {
              this.records[idx] = { ...this.records[idx], el: wrapper };
            }
          }
          pre.replaceWith(wrapper);
          mermaidRendered += 1;
        } catch (err) {
          const errEl = document.createElement("pre");
          errEl.className = "mermaid-error";
          errEl.textContent = `[Mermaid error] ${(err as Error).message}\n\n${src}`;
          if (pre === el) {
            const idx = this.records.findIndex((r) => r.el === pre);
            if (idx >= 0) {
              this.records[idx] = { ...this.records[idx], el: errEl };
            }
          }
          pre.replaceWith(errEl);
          mermaidErrors += 1;
        }
      }
    }

    const mathMermaidMs = performance.now() - tMm0;

    // Preserve scroll position against any layout adjustment
    if (Math.abs(this.container.scrollTop - prevScroll) > 1) {
      this.container.scrollTop = prevScroll;
    }

    // Track live rendered nodes and check object identity survival
    const nextMath = new Set(this.container.querySelectorAll("[data-math-rendered='true']"));
    const nextMermaid = new Set(this.container.querySelectorAll("[data-mermaid-rendered='true']"));
    let mathKept = 0;
    for (const node of prevMath) {
      if (nextMath.has(node)) mathKept += 1;
    }
    let mermaidKept = 0;
    for (const node of prevMermaid) {
      if (nextMermaid.has(node)) mermaidKept += 1;
    }
    this.mathNodeSet = nextMath;
    this.mermaidNodeSet = nextMermaid;

    return {
      diffMs,
      mathMermaidMs,
      totalBlocks: incomingEls.length,
      reusedBlocks,
      updatedBlocks,
      mathRendered,
      mermaidRendered,
      mermaidErrors,
      mathKept,
      mathTotal: nextMath.size,
      mermaidKept,
      mermaidTotal: nextMermaid.size,
    };
  }
}

export interface SourceposSummary {
  total: number;
  byTag: Record<string, number>;
  missingAlerts: number;
  missingMath: number;
  missingMermaid: number;
  missingFootnotes: number;
}

export function inspectSourcepos(container: HTMLElement): SourceposSummary {
  const els = container.querySelectorAll("[data-sourcepos]");
  const byTag: Record<string, number> = {};
  for (const el of els) {
    const tag = el.tagName.toLowerCase();
    byTag[tag] = (byTag[tag] ?? 0) + 1;
  }

  const countMissing = (selector: string) => {
    let missing = 0;
    for (const el of container.querySelectorAll(selector)) {
      if (!el.hasAttribute("data-sourcepos") && !el.closest("[data-sourcepos]")) {
        missing += 1;
      }
    }
    return missing;
  };

  return {
    total: els.length,
    byTag,
    missingAlerts: countMissing(".markdown-alert"),
    missingMath: countMissing("[data-math-rendered='true']"),
    missingMermaid: countMissing("[data-mermaid-rendered='true']"),
    missingFootnotes: countMissing(".footnotes, .footnote-ref"),
  };
}
