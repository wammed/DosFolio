// Command ID abstraction (D3 seam for future keybindings.toml and vi preset).

export type CommandId =
  | "workspace.openFolder"
  | "workspace.refresh"
  | "search.quickOpen"
  | "file.open"
  | "file.save";

export function matchCommandFromKeyEvent(event: KeyboardEvent): CommandId | null {
  // Never intercept keys while IME composition is active (spec §4.5).
  if (event.isComposing) return null;

  const isMac = /mac/i.test(navigator.platform);
  const mod = isMac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (!mod || event.altKey || event.shiftKey) return null;

  const key = event.key.toLowerCase();
  if (key === "p") return "search.quickOpen";
  if (key === "o") return "file.open";
  if (key === "s") return "file.save";
  return null;
}
