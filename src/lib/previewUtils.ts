// Helpers for product preview: file detection, sourcepos lookup, and link resolution.

const MARKDOWN_EXT_RE = /\.(md|markdown|mkd|mdown|mdx)$/i;
const HTML_EXT_RE = /\.(html|htm)$/i;

export function isMarkdownFile(filePath: string | null, title = ""): boolean {
  if (filePath && MARKDOWN_EXT_RE.test(filePath)) return true;
  if (title && MARKDOWN_EXT_RE.test(title)) return true;
  return false;
}

export function isHtmlFile(filePath: string | null, title = ""): boolean {
  if (filePath && HTML_EXT_RE.test(filePath)) return true;
  if (title && HTML_EXT_RE.test(title)) return true;
  return false;
}

export function isPreviewableFile(filePath: string | null, title = ""): boolean {
  return isMarkdownFile(filePath, title) || isHtmlFile(filePath, title);
}

export interface SourceposRange {
  startLine: number;
  endLine: number;
}

export function parseSourcepos(attr: string | null): SourceposRange | null {
  if (!attr) return null;
  const m = /^(\d+):\d+-(\d+):\d+$/.exec(attr.trim());
  if (!m) return null;
  const startLine = Number(m[1]);
  const endLine = Number(m[2]);
  if (!Number.isFinite(startLine) || !Number.isFinite(endLine)) return null;
  return { startLine, endLine };
}

/**
 * Finds the best matching preview block element for a 1-indexed editor line number.
 * Prefers the tightest enclosing `[data-sourcepos]` range, falling back to the
 * nearest preceding block.
 */
export function findPreviewBlockForLine(container: HTMLElement, line: number): Element | null {
  const candidates = container.querySelectorAll("[data-sourcepos]");
  let bestContaining: { el: Element; span: number } | null = null;
  let bestPreceding: { el: Element; startLine: number } | null = null;

  for (const el of candidates) {
    const range = parseSourcepos(el.getAttribute("data-sourcepos"));
    if (!range) continue;
    if (range.startLine <= line && line <= range.endLine) {
      const span = range.endLine - range.startLine;
      if (!bestContaining || span <= bestContaining.span) {
        bestContaining = { el, span };
      }
    } else if (range.startLine <= line) {
      if (!bestPreceding || range.startLine >= bestPreceding.startLine) {
        bestPreceding = { el, startLine: range.startLine };
      }
    }
  }

  return bestContaining?.el ?? bestPreceding?.el ?? null;
}

export function isRemoteUrl(raw: string): boolean {
  return /^(https?:)?\/\//i.test(raw.trim());
}

/**
 * Resolves a relative link or image href against the base document path.
 * Normalizes `.` and `..` segments cleanly across POSIX/Windows separators.
 */
export function resolveRelativeLinkPath(baseFilePath: string, rawHref: string): string {
  const cleaned = decodeURIComponent(rawHref.split("#")[0].split("?")[0]);
  if (!cleaned) return baseFilePath;
  if (cleaned.startsWith("/")) return cleaned;

  const isWin = baseFilePath.includes("\\") && !baseFilePath.includes("/");
  const sep = isWin ? "\\" : "/";
  const baseParts = baseFilePath.split(/[\\/]/);
  baseParts.pop(); // drop filename

  const relParts = cleaned.split(/[\\/]/);
  for (const part of relParts) {
    if (!part || part === ".") continue;
    if (part === "..") {
      if (baseParts.length > 1 || (baseParts.length === 1 && baseParts[0] !== "")) {
        baseParts.pop();
      }
    } else {
      baseParts.push(part);
    }
  }

  const joined = baseParts.join(sep);
  return isWin ? joined : joined.startsWith("/") ? joined : `/${joined}`;
}
