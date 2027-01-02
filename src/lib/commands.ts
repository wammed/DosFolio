// Command ID abstraction (D3 seam for future keybindings.toml and vi preset).

export type CommandId =
  | "workspace.openFolder"
  | "workspace.refresh"
  | "search.quickOpen"
  | "file.open"
  | "file.save"
  | "settings.openConfig"
  | "preview.toggle"
  | "preview.toggleFollow"
  | "preview.pair"
  | "preview.unpair";

function normalizeKey(key: string): string {
  const k = key.toLowerCase();
  if (k === " ") return "space";
  return k;
}

function matchShortcutString(event: KeyboardEvent, shortcut: string, isMac: boolean): boolean {
  const parts = shortcut
    .split("+")
    .map((p) => p.trim().toLowerCase())
    .filter(Boolean);
  if (parts.length === 0) return false;
  let needMod = false;
  let needShift = false;
  let needAlt = false;
  let keyPart = "";
  for (const p of parts) {
    if (p === "mod" || p === "cmdorctrl") needMod = true;
    else if (p === "shift") needShift = true;
    else if (p === "alt" || p === "option") needAlt = true;
    else if (p === "ctrl" || p === "control") {
      if (!event.ctrlKey) return false;
    } else if (p === "meta" || p === "cmd" || p === "super") {
      if (!event.metaKey) return false;
    } else {
      keyPart = p;
    }
  }
  const mod = isMac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (needMod !== mod) return false;
  if (needShift !== event.shiftKey) return false;
  if (needAlt !== event.altKey) return false;
  return keyPart.length > 0 && normalizeKey(event.key) === keyPart;
}

export function matchCommandFromKeyEvent(
  event: KeyboardEvent,
  overrides?: Record<string, string>,
): CommandId | null {
  // Never intercept keys while IME composition is active (spec §4.5).
  if (event.isComposing) return null;

  const isMac = /mac/i.test(navigator.platform);
  if (overrides) {
    for (const [cmdId, shortcut] of Object.entries(overrides)) {
      if (matchShortcutString(event, shortcut, isMac)) {
        return cmdId as CommandId;
      }
    }
  }

  const mod = isMac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (mod && event.shiftKey && !event.altKey) {
    if (event.key.toLowerCase() === "v") return "preview.toggle";
    return null;
  }
  if (!mod || event.altKey || event.shiftKey) return null;

  const key = event.key.toLowerCase();
  if (key === "p") return "search.quickOpen";
  if (key === "o") return "file.open";
  if (key === "s") return "file.save";
  if (key === ",") return "settings.openConfig";
  return null;
}
