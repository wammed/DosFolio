// Theme application helpers: CSS custom properties + CodeMirror 6 theme & HighlightStyle (D35).
// No OS appearance auto-following is used; `color-scheme` strictly follows the active theme mode.

import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import type { Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { tags as t } from "@lezer/highlight";

export function applyThemeCssVars(theme: ResolvedTheme): void {
  const root = document.documentElement;
  root.dataset.themeId = theme.id;
  root.dataset.themeMode = theme.mode;
  root.style.colorScheme = theme.mode === "light" ? "light" : "dark";

  for (const [key, value] of Object.entries(theme.colors)) {
    root.style.setProperty(`--df-color-${key}`, value);
  }
  for (const [key, value] of Object.entries(theme.syntax)) {
    root.style.setProperty(`--df-syntax-${key}`, value);
  }
  for (const [key, value] of Object.entries(theme.status)) {
    root.style.setProperty(`--df-status-${key}`, value);
  }

  // Derived states (not required in user themes.toml)
  root.style.setProperty(
    "--df-hover",
    theme.mode === "light" ? "rgba(0, 0, 0, 0.06)" : "rgba(255, 255, 255, 0.07)",
  );
  root.style.setProperty(
    "--df-border-subtle",
    theme.mode === "light" ? "rgba(0, 0, 0, 0.08)" : "rgba(255, 255, 255, 0.08)",
  );
  root.style.setProperty(
    "--df-accent-soft",
    `color-mix(in srgb, ${theme.colors.accent ?? "#60A5FA"} 20%, transparent)`,
  );
  root.style.setProperty(
    "--df-warning-soft",
    `color-mix(in srgb, ${theme.status.warning ?? "#FACC15"} 18%, transparent)`,
  );
  root.style.setProperty(
    "--df-error-soft",
    `color-mix(in srgb, ${theme.status.error ?? "#F87171"} 18%, transparent)`,
  );
  root.style.setProperty(
    "--df-success-soft",
    `color-mix(in srgb, ${theme.status.success ?? "#4ADE80"} 18%, transparent)`,
  );
}

// Static base theme referencing CSS variables so switching themes never churns StyleModules.
export const editorThemeCssVars: Extension = EditorView.theme({
  "&": {
    backgroundColor: "var(--df-color-background)",
    color: "var(--df-color-main_text)",
  },
  ".cm-content": {
    caretColor: "var(--df-color-cursor)",
  },
  ".cm-cursor, .cm-dropCursor": {
    borderLeftColor: "var(--df-color-cursor)",
  },
  "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection":
    {
      backgroundColor: "var(--df-color-selection_background) !important",
    },
  ".cm-panels": {
    backgroundColor: "var(--df-color-surface)",
    color: "var(--df-color-main_text)",
  },
  ".cm-panels.cm-panels-top": {
    borderBottom: "1px solid var(--df-color-border)",
  },
  ".cm-panels.cm-panels-bottom": {
    borderTop: "1px solid var(--df-color-border)",
  },
  ".cm-searchMatch": {
    backgroundColor: "var(--df-color-search_highlight)",
  },
  ".cm-activeLine": {
    backgroundColor: "var(--df-color-current_line)",
  },
  ".cm-selectionMatch": {
    backgroundColor: "var(--df-color-search_highlight)",
  },
  ".cm-gutters": {
    backgroundColor: "var(--df-color-surface)",
    color: "var(--df-color-line_number)",
    borderRight: "1px solid var(--df-color-border)",
  },
  ".cm-activeLineGutter": {
    backgroundColor: "var(--df-color-current_line)",
    color: "var(--df-color-line_number_active)",
  },
  ".cm-tooltip": {
    backgroundColor: "var(--df-color-surface_raised)",
    color: "var(--df-color-main_text)",
    border: "1px solid var(--df-color-border)",
  },
  ".cm-foldPlaceholder": {
    backgroundColor: "var(--df-color-surface_raised)",
    color: "var(--df-color-sub_text)",
    border: "1px solid var(--df-color-border)",
  },
});

export function buildCodeMirrorThemeExtension(theme: ResolvedTheme): Extension {
  const s = theme.syntax;
  const highlight = HighlightStyle.define([
    { tag: [t.comment, t.lineComment, t.blockComment, t.docComment], color: s.comment },
    { tag: [t.keyword, t.controlKeyword, t.operatorKeyword, t.definitionKeyword], color: s.keyword },
    { tag: [t.string, t.special(t.string), t.regexp], color: s.string },
    { tag: [t.number, t.integer, t.float], color: s.number },
    { tag: [t.bool, t.null, t.atom, t.constant(t.name)], color: s.constant },
    { tag: [t.function(t.variableName), t.function(t.propertyName)], color: s.function },
    { tag: [t.typeName, t.className, t.namespace], color: s.type },
    { tag: [t.variableName], color: s.variable },
    { tag: [t.propertyName], color: s.property },
    { tag: [t.operator], color: s.operator },
    { tag: [t.punctuation, t.separator, t.bracket], color: s.punctuation },
    { tag: [t.tagName], color: s.tag },
    { tag: [t.attributeName], color: s.attribute },
    { tag: [t.invalid], color: s.error },
    { tag: [t.heading], color: theme.colors.accent, fontWeight: "bold" },
    { tag: [t.link, t.url], color: theme.colors.link, textDecoration: "underline" },
  ]);

  return [
    EditorView.theme({}, { dark: theme.mode === "dark" }),
    syntaxHighlighting(highlight, { fallback: true }),
  ];
}
