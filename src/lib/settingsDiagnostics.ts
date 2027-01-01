// Pure helpers for grouping settings diagnostics by source file (§9.1).

export type DiagnosticsByFile = Record<string, SettingsDiagnostic[]>;

export const GLOBAL_CONFIG_FILES = [
  "config.toml",
  "keybindings.toml",
  "snippets.toml",
  "themes.toml",
  "image_allowlist.toml",
] as const;

export function groupDiagnosticsByFile(diags: SettingsDiagnostic[]): DiagnosticsByFile {
  const out: DiagnosticsByFile = {};
  for (const d of diags) {
    const key = d.file || "unknown";
    if (!out[key]) out[key] = [];
    out[key].push(d);
  }
  return out;
}

/**
 * Replaces diagnostic entries only for `checkedFiles`, keeping entries for other files.
 * Files with zero diagnostics are removed so stale warnings never linger.
 */
export function mergeDiagnosticsByFile(
  prev: DiagnosticsByFile,
  incoming: SettingsDiagnostic[],
  checkedFiles: readonly string[],
): DiagnosticsByFile {
  const next: DiagnosticsByFile = { ...prev };
  for (const file of checkedFiles) {
    delete next[file];
  }
  for (const d of incoming) {
    const key = d.file || "unknown";
    if (!next[key]) next[key] = [];
    next[key].push(d);
  }
  // Ensure no empty arrays remain.
  for (const [k, list] of Object.entries(next)) {
    if (list.length === 0) delete next[k];
  }
  return next;
}

export function flattenDiagnostics(byFile: DiagnosticsByFile): SettingsDiagnostic[] {
  const keys = Object.keys(byFile).sort();
  const out: SettingsDiagnostic[] = [];
  for (const k of keys) {
    out.push(...byFile[k]);
  }
  return out;
}

export function resolveConfigFileKey(
  filePath: string | null,
  configPaths: ConfigFilePaths | null,
): string | null {
  if (!filePath) return null;
  const parts = filePath.split(/[\\/]/);
  const base = parts[parts.length - 1] || filePath;
  if (base === ".dosfolio.toml") return ".dosfolio.toml";
  if (configPaths) {
    if (filePath === configPaths.config) return "config.toml";
    if (filePath === configPaths.keybindings) return "keybindings.toml";
    if (filePath === configPaths.snippets) return "snippets.toml";
    if (filePath === configPaths.themes) return "themes.toml";
  }
  if (
    base === "config.toml" ||
    base === "keybindings.toml" ||
    base === "snippets.toml" ||
    base === "themes.toml" ||
    base === "image_allowlist.toml"
  ) {
    return base;
  }
  return null;
}

export function formatDiagnostic(d: SettingsDiagnostic): string {
  const loc = d.line ? `:${d.line}${d.column ? `:${d.column}` : ""}` : "";
  return `${d.file}${loc}: ${d.message}`;
}

export function formatOtherFilesSummary(
  errorsByFile: DiagnosticsByFile,
  warningsByFile: DiagnosticsByFile,
  excludeFile: string,
): string {
  const files = new Set([...Object.keys(errorsByFile), ...Object.keys(warningsByFile)]);
  files.delete(excludeFile);
  const parts: string[] = [];
  for (const f of Array.from(files).sort()) {
    const ec = errorsByFile[f]?.length ?? 0;
    const wc = warningsByFile[f]?.length ?? 0;
    if (ec === 0 && wc === 0) continue;
    const counts: string[] = [];
    if (ec > 0) counts.push(`${ec} error${ec === 1 ? "" : "s"}`);
    if (wc > 0) counts.push(`${wc} warning${wc === 1 ? "" : "s"}`);
    parts.push(`${f} (${counts.join(", ")})`);
  }
  return parts.join("; ");
}
