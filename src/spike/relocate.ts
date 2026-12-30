// [Step 0.2 spike] Save/restore wrapper for relocating a CodeMirror 6 EditorView DOM.
// Designed so it can be carried into production code as-is.

import type { EditorView } from "codemirror";

export interface RelocateSnapshot {
  scrollTop: number;
  selFrom: number;
  selTo: number;
  selAnchor: number;
  selHead: number;
  hadFocus: boolean;
}

export interface RelocateResult {
  deferred: boolean;
  before: RelocateSnapshot;
  afterScrollTop: number;
  afterSelFrom: number;
  afterSelTo: number;
  afterFocus: boolean;
  restoredSelection: boolean;
  reappliedScrollOnRaf: boolean;
}

export interface EditorRelocator {
  relocate: (
    targetHost: HTMLElement,
    onDone?: (result: RelocateResult) => void,
    beforeRelocate?: () => void,
  ) => boolean;
  onCompositionStart: () => void;
  onCompositionEnd: () => void;
  isComposing: () => boolean;
  hasPending: () => boolean;
}

function captureSnapshot(view: EditorView): RelocateSnapshot {
  const main = view.state.selection.main;
  return {
    scrollTop: view.scrollDOM.scrollTop,
    selFrom: main.from,
    selTo: main.to,
    selAnchor: main.anchor,
    selHead: main.head,
    hadFocus: view.hasFocus,
  };
}

export function relocateEditorView(
  view: EditorView,
  targetHost: HTMLElement,
  onDone?: (result: RelocateResult) => void,
  deferred = false,
  beforeRelocate?: () => void,
): RelocateResult {
  // 1. 保存
  const before = captureSnapshot(view);

  // 2. 移設（必要なら移設先コンテナの表示切替などを先に行う）
  beforeRelocate?.();
  targetHost.appendChild(view.dom);

  // 3. 復元
  view.scrollDOM.scrollTop = before.scrollTop;

  if (before.hadFocus) {
    view.focus();
  }

  let restoredSelection = false;
  const currentSel = view.state.selection.main;
  if (
    currentSel.from !== before.selFrom ||
    currentSel.to !== before.selTo ||
    currentSel.anchor !== before.selAnchor ||
    currentSel.head !== before.selHead
  ) {
    view.dispatch({
      selection: { anchor: before.selAnchor, head: before.selHead },
    });
    restoredSelection = true;
  }

  const syncResult: RelocateResult = {
    deferred,
    before,
    afterScrollTop: view.scrollDOM.scrollTop,
    afterSelFrom: view.state.selection.main.from,
    afterSelTo: view.state.selection.main.to,
    afterFocus: view.hasFocus,
    restoredSelection,
    reappliedScrollOnRaf: false,
  };

  // レイアウト再計測後にスクロール位置がずれていれば再適用して最終結果を報告する
  requestAnimationFrame(() => {
    let reapplied = false;
    if (Math.abs(view.scrollDOM.scrollTop - before.scrollTop) > 1) {
      view.scrollDOM.scrollTop = before.scrollTop;
      reapplied = true;
    }
    const finalSel = view.state.selection.main;
    onDone?.({
      deferred,
      before,
      afterScrollTop: view.scrollDOM.scrollTop,
      afterSelFrom: finalSel.from,
      afterSelTo: finalSel.to,
      afterFocus: view.hasFocus,
      restoredSelection,
      reappliedScrollOnRaf: reapplied,
    });
  });

  return syncResult;
}

export function createEditorRelocator(getView: () => EditorView | null): EditorRelocator {
  let composing = false;
  let pending: {
    targetHost: HTMLElement;
    onDone?: (result: RelocateResult) => void;
    beforeRelocate?: () => void;
  } | null = null;

  function flushPending() {
    if (!pending) return;
    const view = getView();
    const { targetHost, onDone, beforeRelocate } = pending;
    pending = null;
    if (!view) return;
    relocateEditorView(view, targetHost, onDone, true, beforeRelocate);
  }

  return {
    relocate(targetHost, onDone, beforeRelocate) {
      const view = getView();
      if (!view) return false;
      if (composing || view.composing) {
        pending = { targetHost, onDone, beforeRelocate };
        return true; // deferred until compositionend
      }
      relocateEditorView(view, targetHost, onDone, false, beforeRelocate);
      return false;
    },
    onCompositionStart() {
      composing = true;
    },
    onCompositionEnd() {
      composing = false;
      if (pending) {
        // 確定文字の DOM / EditorView 反映直後に移設する
        queueMicrotask(flushPending);
      }
    },
    isComposing() {
      const view = getView();
      return composing || Boolean(view?.composing);
    },
    hasPending() {
      return pending !== null;
    },
  };
}
