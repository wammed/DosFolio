<script lang="ts">
  import { flushSync, onMount, tick } from "svelte";
  import { Compartment, EditorState, Prec, type Extension } from "@codemirror/state";
  import { indentUnit } from "@codemirror/language";
  import { keymap } from "@codemirror/view";
  import { basicSetup, EditorView } from "codemirror";
  import { createEditorRelocator } from "../spike/relocate";
  import { warmUpPreviewLibraries } from "../spike/preview";
  import { matchCommandFromKeyEvent, type CommandId } from "../lib/commands";
  import { isHtmlFile, isPreviewableFile } from "../lib/previewUtils";
  import {
    GLOBAL_CONFIG_FILES,
    flattenDiagnostics,
    formatDiagnostic,
    formatOtherFilesSummary,
    mergeDiagnosticsByFile,
    resolveConfigFileKey,
    type DiagnosticsByFile,
  } from "../lib/settingsDiagnostics";
  import {
    applyThemeCssVars,
    buildCodeMirrorThemeExtension,
    editorThemeCssVars,
  } from "../lib/theme";
  import {
    applyLocalChange,
    applyReloadedDocument,
    attachView,
    createUntitledDocument,
    detachView,
    getDocument,
    getOrCreateFileDocument,
    isDocumentDirty,
    listDirtyDocuments,
    listWatchedDocuments,
    markDocumentSaved,
    renameTrackedDocument,
    restoreFileDocument,
    restoreUntitledDocument,
    setDocumentExternalState,
    sharedRedo,
    sharedUndo,
    syncAnnotation,
    type DocumentRecord,
  } from "../lib/documentStore";
  import FileTreeNode from "./FileTreeNode.svelte";
  import HtmlPreviewPane from "./HtmlPreviewPane.svelte";
  import MarkdownPreviewPane from "./MarkdownPreviewPane.svelte";
  import QuickOpenModal from "./QuickOpenModal.svelte";
  import UnsavedCloseModal from "./UnsavedCloseModal.svelte";
  import WELCOME_MARKDOWN from "../assets/welcome.md?raw";

  interface Props {
    connected: boolean;
    coreVersion: string | null;
    statusDetail: string | null;
    onOpenHarness: () => void;
  }

  type PaneId = "left" | "right";

  interface EditorTab {
    id: string;
    docId: string;
    title: string;
    path: string | null;
    language: string;
    pane: PaneId;
    dirty: boolean;
    locked: boolean;
    externalState: "none" | "modified" | "deleted";
    keepExternalOverride: boolean;
    isBinary?: boolean;
    binaryBytes?: number;
    isPreview?: boolean;
    previewFollow?: boolean;
    previewPaired?: boolean;
    previewTargetDocId?: string | null;
    previewTargetPath?: string | null;
    previewTargetTitle?: string | null;
    previewTargetClosed?: boolean;
    isWelcome?: boolean;
  }

  let { connected, coreVersion, statusDetail, onOpenHarness }: Props = $props();

  let leftHost: HTMLElement;
  let rightHost: HTMLElement;
  let workspaceEl: HTMLElement;

  let tabs = $state<EditorTab[]>([]);
  let activeTabId = $state<Record<PaneId, string | null>>({
    left: null,
    right: null,
  });
  let activePane = $state<PaneId>("left");
  let leftRatio = $state(0.5);
  let cursorPos = $state({ line: 1, col: 1 });
  let errorMessage = $state<string | null>(null);
  let moveInfo = $state<string | null>(null);
  let dragging = $state(false);
  let docRevision = $state(0);
  let editorLineByDocId = $state<Record<string, number>>({});
  const previewLastContentMap = new Map<string, { text: string; bytes: number }>();
  const lastActiveTabIdByDocAndPane = new Map<string, string>();
  const welcomeDocIds = new Set<string>();
  let syncingPair = false;

  // [Step 1.2] Workspace, file tree, and fuzzy quick-open state
  let workspaceRoot = $state<string | null>(null);
  let rootEntries = $state<DirEntryInfo[]>([]);
  let refreshToken = $state(0);
  let indexing = $state(false);
  let indexedCount = $state(0);
  let lastScanMs = $state<number | null>(null);
  let quickOpenVisible = $state(false);

  let nextTabSeq = 1;
  const viewMap = new Map<string, EditorView>();
  const relocatorMap = new Map<string, ReturnType<typeof createEditorRelocator>>();
  const lockCompartmentMap = new Map<string, Compartment>();
  const settingsCompartmentMap = new Map<string, Compartment>();
  const themeCompartmentMap = new Map<string, Compartment>();
  const visibilityCompartmentMap = new Map<string, Compartment>();
  const lastAppliedSettingsKeyMap = new Map<string, string>();
  const lockNotifiedTabs = new Set<string>();
  const lastCompositionEndMap = new Map<string, number>();
  const imeBlockedClickSet = new Set<string>();
  const COMPOSITION_GUARD_WINDOW_MS = 250;

  // [Step 1.5] Settings state (preserves last valid settings on parse/validation errors)
  const DEFAULT_SETTINGS: SettingsValues = {
    tabSize: 4,
    insertSpaces: true,
    wordWrap: true,
    fontFamily:
      'ui-monospace, SFMono-Regular, Menlo, Consolas, "Hiragino Kaku Gothic ProN", "Noto Sans Mono CJK JP", "Noto Sans CJK JP", monospace',
    fontSize: 14,
    themeName: "inkstone",
    defaultEol: "LF",
    defaultEncoding: "UTF-8",
  };
  let effectiveSettings = $state<SettingsValues>({ ...DEFAULT_SETTINGS });
  let activeTheme = $state<ResolvedTheme | null>(null);
  let lastAppliedThemeKey = "";
  let configPaths = $state<ConfigFilePaths | null>(null);
  let keybindingOverrides = $state<Record<string, string>>({});
  let settingsErrorsByFile = $state<DiagnosticsByFile>({});
  let settingsWarningsByFile = $state<DiagnosticsByFile>({});
  const settingsErrors = $derived(flattenDiagnostics(settingsErrorsByFile));
  const settingsWarnings = $derived(flattenDiagnostics(settingsWarningsByFile));
  let settingsFingerprint = "";
  let settingsLoadedOnce = false;

  // [Step 1.3 part 2] Context menu for tab lock / open locked in opposite pane
  let contextMenu = $state<{ tabId: string; x: number; y: number } | null>(null);
  let pendingClose = $state<{
    pane: PaneId;
    tabId: string;
    docId: string;
    title: string;
    hasPath: boolean;
  } | null>(null);
  let closingSaveBusy = $state(false);
  let transientBanner = $state<{ pane: PaneId; message: string } | null>(null);
  let transientBannerTimer: number | null = null;
  let watchTimer: number | null = null;
  let recoveryTimer: number | null = null;
  let sessionSaveTimer: number | null = null;
  let watchBusy = false;
  let sessionInitStarted = false;
  let sessionReady = false;

  function showTransientWarning(pane: PaneId, message: string) {
    moveInfo = message;
    transientBanner = { pane, message };
    if (transientBannerTimer !== null) {
      window.clearTimeout(transientBannerTimer);
    }
    transientBannerTimer = window.setTimeout(() => {
      transientBanner = null;
      transientBannerTimer = null;
    }, 4000);
  }

  function baseName(filePath: string): string {
    const parts = filePath.split(/[\\/]/);
    return parts[parts.length - 1] || filePath;
  }

  // Only installed Lezer language packages are enabled; fallback is plain text.
  function detectLanguageLabel(_filePath: string | null): string {
    return "plain text";
  }

  function hostForPane(pane: PaneId): HTMLElement {
    return pane === "left" ? leftHost : rightHost;
  }

  function updateCursorFromView(view: EditorView, docId?: string) {
    const head = view.state.selection.main.head;
    const line = view.state.doc.lineAt(head);
    cursorPos = { line: line.number, col: head - line.from + 1 };
    if (docId && editorLineByDocId[docId] !== line.number) {
      editorLineByDocId = { ...editorLineByDocId, [docId]: line.number };
    }
  }

  function getActiveTab(pane: PaneId): EditorTab | null {
    const id = activeTabId[pane];
    if (!id) return null;
    return tabs.find((t) => t.id === id && t.pane === pane) ?? null;
  }

  function syncDocumentTabs(docId: string) {
    const doc = getDocument(docId);
    const dirty = isDocumentDirty(docId);
    tabs = tabs.map((t) => {
      if (t.docId !== docId) return t;
      return {
        ...t,
        title: doc ? doc.title : t.title,
        path: doc ? doc.path : t.path,
        dirty,
        externalState: doc ? doc.externalState : t.externalState,
        keepExternalOverride: doc ? doc.keepExternalOverride : t.keepExternalOverride,
      };
    });
  }

  function syncDirtyFlags(docId: string) {
    syncDocumentTabs(docId);
  }

  function toggleTabLock(tabId: string) {
    const tab = tabs.find((t) => t.id === tabId);
    if (!tab || tab.isBinary) return;
    const nextLocked = !tab.locked;
    tabs = tabs.map((t) => (t.id === tabId ? { ...t, locked: nextLocked } : t));
    lockNotifiedTabs.delete(tabId);
    const cm = viewMap.get(tabId);
    const comp = lockCompartmentMap.get(tabId);
    if (cm && comp) {
      cm.dispatch({ effects: comp.reconfigure(EditorState.readOnly.of(nextLocked)) });
    }
    moveInfo = nextLocked ? "Tab locked (saving still allowed)" : "Tab unlocked";
  }

  async function openTabLockedInOtherPane(tabId: string) {
    const tab = tabs.find((t) => t.id === tabId);
    if (!tab || tab.isBinary) return;
    const doc = getDocument(tab.docId);
    if (!doc) return;
    const toPane: PaneId = tab.pane === "left" ? "right" : "left";
    await openDocumentTab(toPane, doc, true);
  }

  async function removeRecoveryForDocument(docId: string, paths: (string | null | undefined)[]) {
    const bridge = window.dosfolio;
    if (!bridge) return;
    const removedIds = new Set<string>([docId]);
    try {
      await bridge.removeRecovery(docId);
    } catch {
      // Best-effort cleanup
    }
    const matchPaths = new Set(paths.filter((p): p is string => Boolean(p)));
    if (matchPaths.size === 0) return;
    try {
      const { entries } = await bridge.listRecovery();
      for (const rec of entries) {
        if (removedIds.has(rec.docId)) continue;
        if (rec.path && matchPaths.has(rec.path)) {
          removedIds.add(rec.docId);
          await bridge.removeRecovery(rec.docId).catch(() => {});
        }
      }
    } catch {
      // Best-effort orphan cleanup
    }
  }

  async function reloadExternalDocument(docId: string) {
    const doc = getDocument(docId);
    const bridge = window.dosfolio;
    if (!doc || !doc.path || !bridge) return;
    const prevPath = doc.path;
    const prevResolvedPath = doc.resolvedPath;
    try {
      const res = await bridge.readFile(doc.path);
      if (res.kind === "binary") {
        errorMessage = "File became binary after external change";
        return;
      }
      applyReloadedDocument(docId, res);
      docRevision += 1;
      syncDocumentTabs(docId);
      void removeRecoveryForDocument(docId, [prevPath, prevResolvedPath, res.path, res.resolvedPath]);
      moveInfo = "Reloaded external changes";
    } catch (err) {
      errorMessage = (err as Error).message;
    }
  }

  function keepExternalDocument(docId: string) {
    setDocumentExternalState(docId, "modified", true);
    syncDocumentTabs(docId);
    moveInfo = "Kept current buffer (will prompt before overwriting external changes on save)";
  }

  function settingsKey(s: SettingsValues): string {
    return `${s.tabSize}|${s.insertSpaces}|${s.wordWrap}|${s.fontSize}|${s.fontFamily}`;
  }

  // Static theme reading CSS custom properties so reloads never allocate new StyleModules.
  const editorDynamicTheme = EditorView.theme({
    "&": {
      height: "100%",
      fontSize: "var(--df-editor-font-size, 14px)",
    },
    ".cm-scroller": {
      fontFamily:
        'var(--df-editor-font-family, ui-monospace, SFMono-Regular, Menlo, Consolas, "Hiragino Kaku Gothic ProN", "Noto Sans Mono CJK JP", "Noto Sans CJK JP", monospace)',
      lineHeight: "1.6",
    },
    ".cm-content": {
      padding: "10px 14px",
    },
  });

  function buildEditorSettingsExtension(s: SettingsValues): Extension {
    const unit = s.insertSpaces ? " ".repeat(Math.max(1, s.tabSize)) : "\t";
    return [
      EditorState.tabSize.of(s.tabSize),
      indentUnit.of(unit),
      s.wordWrap ? EditorView.lineWrapping : [],
    ];
  }

  function applySettingsToView(tabId: string, s: SettingsValues) {
    const cm = viewMap.get(tabId);
    const comp = settingsCompartmentMap.get(tabId);
    if (!cm || !comp) return;
    cm.dom.style.setProperty("--df-editor-font-size", `${s.fontSize}px`);
    cm.dom.style.setProperty("--df-editor-font-family", s.fontFamily);
    const key = settingsKey(s);
    if (lastAppliedSettingsKeyMap.get(tabId) === key) return;
    lastAppliedSettingsKeyMap.set(tabId, key);
    cm.dispatch({
      effects: comp.reconfigure(buildEditorSettingsExtension(s)),
    });
  }

  function isSettingsFilePath(filePath: string): boolean {
    const name = baseName(filePath);
    if (name === ".dosfolio.toml" || name === ".editorconfig" || name === "image_allowlist.toml") {
      return true;
    }
    if (!configPaths) return false;
    return (
      filePath === configPaths.config ||
      filePath === configPaths.keybindings ||
      filePath === configPaths.snippets ||
      filePath === configPaths.themes
    );
  }

  async function applyPerFileSettings(tabId: string, filePath: string | null) {
    const bridge = window.dosfolio;
    if (!bridge || !connected) return;
    if (!filePath) {
      applySettingsToView(tabId, effectiveSettings);
      return;
    }
    try {
      const res = await bridge.loadSettings({ workspaceRoot, activeFilePath: filePath });
      if (res.ok) {
        applySettingsToView(tabId, res.effective);
      }
    } catch {
      // Keep current view settings on transient errors
    }
  }

  function themeKey(theme: ResolvedTheme): string {
    return JSON.stringify([theme.id, theme.mode, theme.colors, theme.syntax, theme.status]);
  }

  function applyTheme(theme: ResolvedTheme) {
    activeTheme = theme;
    applyThemeCssVars(theme);
    const key = themeKey(theme);
    if (key === lastAppliedThemeKey) return;
    lastAppliedThemeKey = key;
    const ext = buildCodeMirrorThemeExtension(theme);
    for (const [tabId, cm] of viewMap.entries()) {
      const comp = themeCompartmentMap.get(tabId);
      if (comp) {
        cm.dispatch({ effects: comp.reconfigure(ext) });
      }
    }
  }

  async function reloadSettings(
    reason: "init" | "save" | "poll" | "workspace" = "init",
    savedFileKey: string | null = null,
  ) {
    const bridge = window.dosfolio;
    if (!bridge || !connected) return;
    const currentTab = getActiveTab(activePane);
    const activeFilePath = currentTab && !currentTab.isBinary ? currentTab.path : null;
    try {
      const res = await bridge.loadSettings({ workspaceRoot, activeFilePath });
      configPaths = res.paths;
      settingsFingerprint = res.watchFingerprint;
      const checkedFiles: string[] = [...GLOBAL_CONFIG_FILES];
      if (workspaceRoot) checkedFiles.push(".dosfolio.toml");
      settingsErrorsByFile = mergeDiagnosticsByFile(settingsErrorsByFile, res.errors, checkedFiles);
      settingsWarningsByFile = mergeDiagnosticsByFile(
        settingsWarningsByFile,
        res.warnings,
        checkedFiles,
      );
      keybindingOverrides = res.keybindings ?? {};

      // Apply theme only when valid; otherwise keep the previously active valid theme (D35)
      if (res.themeValid && res.theme) {
        applyTheme(res.theme);
      } else if (!activeTheme && res.theme) {
        // First startup with invalid theme: fall back to neutral default preset returned by core
        applyTheme(res.theme);
      }

      if (res.ok) {
        effectiveSettings = res.effective;
        for (const t of tabs) {
          if (t.isBinary) continue;
          if (t.path) {
            void applyPerFileSettings(t.id, t.path);
          } else {
            applySettingsToView(t.id, res.effective);
          }
        }
        if (reason === "save" && savedFileKey) {
          const fileErrs = settingsErrorsByFile[savedFileKey] ?? [];
          const fileWarns = settingsWarningsByFile[savedFileKey] ?? [];
          if (fileErrs.length > 0) {
            showTransientWarning(activePane, `[${savedFileKey}] ${formatDiagnostic(fileErrs[0])}`);
          } else if (fileWarns.length > 0) {
            showTransientWarning(activePane, `[${savedFileKey}] ${formatDiagnostic(fileWarns[0])}`);
          } else {
            moveInfo = `Reloaded ${savedFileKey}`;
          }
        } else if (reason === "save" || reason === "poll") {
          if (!res.themeValid && res.errors.length > 0) {
            showTransientWarning(
              activePane,
              `Theme error (keeping previous theme): ${formatDiagnostic(res.errors[0])}`,
            );
          } else if (res.errors.length > 0) {
            showTransientWarning(activePane, `Settings error: ${formatDiagnostic(res.errors[0])}`);
          } else if (res.warnings.length > 0) {
            const first = res.warnings[0];
            showTransientWarning(activePane, `Settings warning: ${formatDiagnostic(first)}`);
          } else {
            moveInfo = "Settings reloaded";
          }
        } else if (reason === "workspace" && res.warnings.length > 0) {
          const disabled = res.warnings.find((w) => w.kind === "disabled") ?? res.warnings[0];
          showTransientWarning(activePane, `Settings warning: ${formatDiagnostic(disabled)}`);
        } else if (reason === "init" && res.errors.length > 0) {
          showTransientWarning(activePane, `Settings error: ${formatDiagnostic(res.errors[0])}`);
        } else if (reason === "init" && res.warnings.length > 0) {
          showTransientWarning(activePane, `Settings warning: ${formatDiagnostic(res.warnings[0])}`);
        }
      } else {
        // Keep previous valid effectiveSettings on error (spec §1 / §3)
        const firstErr = res.errors[0];
        const msg = firstErr ? `Settings error (keeping previous settings): ${formatDiagnostic(firstErr)}` : "Settings error (keeping previous settings)";
        showTransientWarning(activePane, msg);
      }
      settingsLoadedOnce = true;
    } catch (err) {
      errorMessage = `Failed to load settings: ${(err as Error).message}`;
    }
  }

  async function openConfigFile() {
    const bridge = window.dosfolio;
    if (!bridge || !connected) return;
    try {
      let target = configPaths?.config ?? null;
      if (!target) {
        const ensured = await bridge.ensureDefaultConfig();
        configPaths = ensured.paths;
        target = ensured.paths.config;
      }
      await openFileByPath(target, activePane);
    } catch (err) {
      errorMessage = (err as Error).message;
    }
  }

  function createViewForTab(
    tabId: string,
    docId: string,
    initialText: string,
    host: HTMLElement,
    initialLocked = false,
  ) {
    const relocator = createEditorRelocator(() => viewMap.get(tabId) ?? null);
    const lockComp = new Compartment();
    const settingsComp = new Compartment();
    const themeComp = new Compartment();
    const visComp = new Compartment();
    const sharedHistoryKeymap = Prec.highest(
      keymap.of([
        {
          key: "Mod-z",
          run: (view) => {
            if (view.composing) return false;
            const t = tabs.find((item) => item.id === tabId);
            if (t?.locked) {
              if (!lockNotifiedTabs.has(tabId)) {
                lockNotifiedTabs.add(tabId);
              }
              showTransientWarning(t.pane, "This tab is locked");
              return true;
            }
            const ok = sharedUndo(docId);
            if (ok) {
              docRevision += 1;
              syncDirtyFlags(docId);
            }
            return true;
          },
        },
        {
          key: "Mod-Shift-z",
          run: (view) => {
            if (view.composing) return false;
            const t = tabs.find((item) => item.id === tabId);
            if (t?.locked) {
              if (!lockNotifiedTabs.has(tabId)) {
                lockNotifiedTabs.add(tabId);
              }
              showTransientWarning(t.pane, "This tab is locked");
              return true;
            }
            const ok = sharedRedo(docId);
            if (ok) {
              docRevision += 1;
              syncDirtyFlags(docId);
            }
            return true;
          },
        },
        {
          key: "Mod-y",
          run: (view) => {
            if (view.composing) return false;
            const t = tabs.find((item) => item.id === tabId);
            if (t?.locked) {
              if (!lockNotifiedTabs.has(tabId)) {
                lockNotifiedTabs.add(tabId);
              }
              showTransientWarning(t.pane, "This tab is locked");
              return true;
            }
            const ok = sharedRedo(docId);
            if (ok) {
              docRevision += 1;
              syncDirtyFlags(docId);
            }
            return true;
          },
        },
      ]),
    );

    const cm = new EditorView({
      doc: initialText,
      extensions: [
        sharedHistoryKeymap,
        lockComp.of(EditorState.readOnly.of(initialLocked)),
        visComp.of([]),
        basicSetup,
        editorThemeCssVars,
        themeComp.of(activeTheme ? buildCodeMirrorThemeExtension(activeTheme) : []),
        editorDynamicTheme,
        settingsComp.of(buildEditorSettingsExtension(effectiveSettings)),
        EditorView.domEventHandlers({
          keydown(event) {
            const current = tabs.find((t) => t.id === tabId);
            if (
              current?.locked &&
              !event.metaKey &&
              !event.ctrlKey &&
              !event.altKey &&
              event.key.length === 1
            ) {
              lockNotifiedTabs.add(tabId);
              showTransientWarning(current.pane, "This tab is locked");
            }
            return false;
          },
          focus() {
            const current = tabs.find((t) => t.id === tabId);
            if (current) {
              activePane = current.pane;
            }
            updateCursorFromView(cm, docId);
            return false;
          },
          compositionstart() {
            imeBlockedClickSet.delete(tabId);
            relocator.onCompositionStart();
            return false;
          },
          compositionend() {
            lastCompositionEndMap.set(tabId, performance.now());
            relocator.onCompositionEnd();
            return false;
          },
        }),
        EditorView.updateListener.of((update) => {
          if (update.docChanged) {
            const isSync = update.transactions.some((tr) => tr.annotation(syncAnnotation));
            if (!isSync) {
              applyLocalChange(
                docId,
                update.view,
                update.startState.doc,
                update.changes,
                update.state.doc.toString(),
              );
              docRevision += 1;
              syncDirtyFlags(docId);
            }
          }
          if ((update.selectionSet || update.docChanged) && activeTabId[activePane] === tabId) {
            updateCursorFromView(update.view, docId);
          } else if (update.selectionSet) {
            const line = update.view.state.doc.lineAt(update.view.state.selection.main.head).number;
            if (editorLineByDocId[docId] !== line) {
              editorLineByDocId = { ...editorLineByDocId, [docId]: line };
            }
          }
        }),
      ],
      parent: host,
    });

    cm.dom.style.setProperty("--df-editor-font-size", `${effectiveSettings.fontSize}px`);
    cm.dom.style.setProperty("--df-editor-font-family", effectiveSettings.fontFamily);
    lastAppliedSettingsKeyMap.set(tabId, settingsKey(effectiveSettings));

    const onScrollSync = () => {
      try {
        const block = cm.lineBlockAtHeight(cm.scrollDOM.scrollTop + 8);
        const line = cm.state.doc.lineAt(block.from).number;
        if (editorLineByDocId[docId] !== line) {
          editorLineByDocId = { ...editorLineByDocId, [docId]: line };
        }
      } catch {
        // Ignore transient geometry errors
      }
    };
    cm.scrollDOM.addEventListener("scroll", onScrollSync, { passive: true });

    viewMap.set(tabId, cm);
    relocatorMap.set(tabId, relocator);
    lockCompartmentMap.set(tabId, lockComp);
    settingsCompartmentMap.set(tabId, settingsComp);
    themeCompartmentMap.set(tabId, themeComp);
    visibilityCompartmentMap.set(tabId, visComp);
    attachView(docId, cm);
    return cm;
  }

  function syncPaneVisibility(pane: PaneId) {
    const activeId = activeTabId[pane];
    for (const tab of tabs) {
      if (tab.pane !== pane) continue;
      const cm = viewMap.get(tab.id);
      const visComp = visibilityCompartmentMap.get(tab.id);
      if (!cm) continue;
      const shouldHide = tab.id !== activeId;
      // Manage `cm-tab-hidden` via CodeMirror's `editorAttributes` facet so that
      // future `Compartment.reconfigure` calls never overwrite it in `updateAttrs()`.
      if (visComp) {
        const isCurrentlyHidden = cm.dom.classList.contains("cm-tab-hidden");
        if (isCurrentlyHidden !== shouldHide) {
          cm.dispatch({
            effects: visComp.reconfigure(
              shouldHide ? EditorView.editorAttributes.of({ class: "cm-tab-hidden" }) : [],
            ),
          });
        }
      } else {
        cm.dom.classList.toggle("cm-tab-hidden", shouldHide);
      }
    }
  }

  function syncAllPaneVisibility() {
    syncPaneVisibility("left");
    syncPaneVisibility("right");
  }

  async function openDocumentTab(
    pane: PaneId,
    doc: DocumentRecord,
    locked = false,
    shouldFocus = true,
    isWelcome = false,
  ) {
    const id = `tab-${nextTabSeq++}`;
    const tab: EditorTab = {
      id,
      docId: doc.id,
      title: doc.title,
      path: doc.path,
      language: detectLanguageLabel(doc.path),
      pane,
      dirty: isDocumentDirty(doc.id),
      locked,
      externalState: doc.externalState,
      keepExternalOverride: doc.keepExternalOverride,
      isWelcome,
    };
    tabs = [...tabs, tab];
    activeTabId = { ...activeTabId, [pane]: id };
    lastActiveTabIdByDocAndPane.set(`${pane}:${doc.id}`, id);
    if (shouldFocus) {
      activePane = pane;
    }
    await tick();

    const host = hostForPane(pane);
    const cm = createViewForTab(tab.id, doc.id, doc.content, host, locked);
    if (doc.path) {
      void applyPerFileSettings(tab.id, doc.path);
    }
    syncAllPaneVisibility();
    if (shouldFocus) {
      cm.focus();
      updateCursorFromView(cm);
    }
    return tab;
  }

  async function openNewTab(
    pane: PaneId,
    title: string,
    _path: string | null,
    content: string,
    isWelcome = false,
  ) {
    const enc = effectiveSettings.defaultEncoding;
    const doc = createUntitledDocument(title, content, {
      eol: effectiveSettings.defaultEol,
      encoding: enc === "UTF-8-BOM" ? "UTF-8" : enc,
      bom: enc === "UTF-8-BOM",
    });
    if (isWelcome) {
      welcomeDocIds.add(doc.id);
    }
    return openDocumentTab(pane, doc, false, true, isWelcome);
  }

  async function openBinaryTab(pane: PaneId, file: ReadFileResult) {
    const id = `tab-${nextTabSeq++}`;
    const tab: EditorTab = {
      id,
      docId: `binary-${id}`,
      title: baseName(file.path),
      path: file.path,
      language: "BINARY",
      pane,
      dirty: false,
      locked: false,
      externalState: "none",
      keepExternalOverride: false,
      isBinary: true,
      binaryBytes: file.bytes,
    };
    tabs = [...tabs, tab];
    activeTabId = { ...activeTabId, [pane]: id };
    activePane = pane;
    await tick();
    syncAllPaneVisibility();
  }

  async function openFileByPath(filePath: string, pane: PaneId = activePane) {
    errorMessage = null;
    const bridge = window.dosfolio;
    if (!bridge) {
      errorMessage = "preload bridge not connected";
      return;
    }
    try {
      const result = await bridge.readFile(filePath);
      if (result.kind === "binary") {
        await openBinaryTab(pane, result);
        return;
      }
      if (result.encodingAmbiguous) {
        const proceed = window.confirm(
          `Encoding detection for ${baseName(result.path)} is ambiguous (guessed: ${result.encoding}). Open anyway?`,
        );
        if (!proceed) return;
      }
      const doc = getOrCreateFileDocument(result);
      await openDocumentTab(pane, doc);
      const flags: string[] = [];
      if (result.plainTextMode) flags.push("Large file: plain text mode");
      else if (result.longLineNoHighlight) flags.push("Long line (>10k chars): highlighting disabled");
      if (result.mixedEol) flags.push("Mixed EOL");
      if (result.isSymlink) flags.push("symlink");
      if (flags.length > 0) {
        moveInfo = flags.join(" / ");
      }
    } catch (err) {
      errorMessage = (err as Error).message;
    }
  }

  async function saveDocumentById(docId: string, forceHardlink = false): Promise<boolean> {
    errorMessage = null;
    const doc = getDocument(docId);
    if (!doc) return false;
    if (!doc.path) {
      moveInfo = "Untitled tab has no file path (open a file to save)";
      return false;
    }
    const bridge = window.dosfolio;
    if (!bridge) {
      errorMessage = "preload bridge not connected";
      return false;
    }
    if (!forceHardlink) {
      if (doc.externalState === "deleted") {
        const recreate = window.confirm(
          `${doc.title} was deleted externally. Recreate it with the current buffer?`,
        );
        if (!recreate) return false;
      } else if (doc.externalState === "modified" && doc.keepExternalOverride) {
        const overwrite = window.confirm(
          `${doc.title} was modified externally. Saving will overwrite those changes. Continue?`,
        );
        if (!overwrite) return false;
      }
    }
    const versionToSave = doc.version;
    try {
      const res = await bridge.saveFile({
        path: doc.path,
        content: doc.content,
        encoding: doc.encoding,
        bom: doc.bom,
        eol: doc.eol,
        forceHardlink,
      });
      if (res.requiresHardlinkConfirm) {
        const ok = window.confirm(
          `This file has ${res.hardlinkCount} hard links. Atomic save will break the link. Continue?`,
        );
        if (ok) {
          return await saveDocumentById(docId, true);
        }
        return false;
      }
      if (res.saved) {
        const prevPath = doc.path;
        const prevResolvedPath = doc.resolvedPath;
        markDocumentSaved(doc.id, versionToSave, res.hardlinkCount, res.bytes, res.mtimeMs, res.inode);
        syncDocumentTabs(doc.id);
        void removeRecoveryForDocument(doc.id, [
          prevPath,
          prevResolvedPath,
          res.path,
          res.resolvedPath,
        ]);
        moveInfo = `Saved (${res.encoding}${doc.bom ? " BOM" : ""} / ${res.eol} / ${res.bytes.toLocaleString()} B)`;
        if (isSettingsFilePath(doc.path)) {
          void reloadSettings("save", resolveConfigFileKey(doc.path, configPaths));
        }
        return true;
      }
      return false;
    } catch (err) {
      errorMessage = (err as Error).message;
      return false;
    }
  }

  async function saveActiveTab(forceHardlink = false): Promise<boolean> {
    errorMessage = null;
    const tab = getActiveTab(activePane);
    if (!tab || tab.isBinary) return false;
    return saveDocumentById(tab.docId, forceHardlink);
  }

  async function handleOpenFile(pane: PaneId = activePane) {
    errorMessage = null;
    const bridge = window.dosfolio;
    if (!bridge) {
      errorMessage = "preload bridge not connected";
      return;
    }
    try {
      const selected = await bridge.openFileDialog();
      if (!selected) return;
      await openFileByPath(selected, pane);
    } catch (err) {
      errorMessage = (err as Error).message;
    }
  }

  async function refreshWorkspace(root: string) {
    const bridge = window.dosfolio;
    if (!bridge) return;
    errorMessage = null;
    refreshToken += 1;
    try {
      const res = await bridge.listDir(root);
      rootEntries = res.entries;
    } catch (err) {
      errorMessage = (err as Error).message;
    }
    // Build/refresh fuzzy index asynchronously so large trees never block UI.
    indexing = true;
    try {
      const idx = await bridge.searchIndex(root);
      if (workspaceRoot === root) {
        indexedCount = idx.fileCount;
        lastScanMs = idx.scanMs;
      }
    } catch (err) {
      errorMessage = (err as Error).message;
    } finally {
      if (workspaceRoot === root) {
        indexing = false;
      }
    }
  }

  async function handleOpenFolder() {
    errorMessage = null;
    const bridge = window.dosfolio;
    if (!bridge) {
      errorMessage = "preload bridge not connected";
      return;
    }
    try {
      const selected = await bridge.openFolderDialog();
      if (!selected) return;
      workspaceRoot = selected;
      indexedCount = 0;
      lastScanMs = null;
      await refreshWorkspace(selected);
      void reloadSettings("workspace");
    } catch (err) {
      errorMessage = (err as Error).message;
    }
  }

  // [Step 1.6] Preview tab helpers (D10 / D11 / D21 / D33 / D44 / D45)
  type PreviewMode = "follow" | "pinned" | "paired";

  interface CreatePreviewTabOptions {
    pane: PaneId;
    mode: PreviewMode;
    targetDocId: string | null;
    targetPath: string | null;
    targetTitle: string | null;
    isWelcome?: boolean;
    activate?: boolean;
    focusPane?: boolean;
  }

  function findPreviewTab(): EditorTab | undefined {
    return tabs.find((t) => t.isPreview && t.previewFollow) ?? tabs.find((t) => t.isPreview);
  }

  function createPreviewTab(opts: CreatePreviewTabOptions): EditorTab {
    const id = `tab-${nextTabSeq++}`;
    const previewTab: EditorTab = {
      id,
      docId: `preview-${id}`,
      title: "Preview",
      path: null,
      language: "PREVIEW",
      pane: opts.pane,
      dirty: false,
      locked: false,
      externalState: "none",
      keepExternalOverride: false,
      isPreview: true,
      previewFollow: opts.mode === "follow",
      previewPaired: opts.mode === "paired",
      previewTargetDocId: opts.targetDocId,
      previewTargetPath: opts.targetPath,
      previewTargetTitle: opts.targetTitle,
      previewTargetClosed: false,
      isWelcome: opts.isWelcome,
    };
    tabs = [...tabs, previewTab];
    if (opts.activate !== false) {
      activeTabId = { ...activeTabId, [opts.pane]: id };
    }
    if (opts.focusPane) {
      activePane = opts.pane;
    }
    return previewTab;
  }

  function findOppositeActivePreviewableTab(previewPane: PaneId): EditorTab | null {
    const otherPane: PaneId = previewPane === "left" ? "right" : "left";
    const other = getActiveTab(otherPane);
    if (!other || other.isBinary || other.isPreview) return null;
    return isPreviewableFile(other.path, other.title) ? other : null;
  }

  async function openOrFocusPreview() {
    const existing = findPreviewTab();
    if (existing) {
      selectTab(existing.pane, existing.id);
      return;
    }
    const targetPane: PaneId = activePane === "left" ? "right" : "left";
    const sourceTab = findOppositeActivePreviewableTab(targetPane);
    createPreviewTab({
      pane: targetPane,
      mode: "follow",
      targetDocId: sourceTab ? sourceTab.docId : null,
      targetPath: sourceTab ? sourceTab.path : null,
      targetTitle: sourceTab ? sourceTab.title : null,
      activate: true,
      focusPane: true,
    });
    await tick();
    syncAllPaneVisibility();
  }

  async function ensureWelcomePair() {
    const welcomeTab = await openNewTab("left", "Welcome.md", null, WELCOME_MARKDOWN, true);
    const welcomePreview = createPreviewTab({
      pane: "right",
      mode: "paired",
      targetDocId: welcomeTab.docId,
      targetPath: null,
      targetTitle: welcomeTab.title,
      isWelcome: true,
      activate: true,
      focusPane: false,
    });
    activeTabId = { left: welcomeTab.id, right: welcomePreview.id };
    activePane = "left";
    await tick();
    syncAllPaneVisibility();
    const cm = viewMap.get(welcomeTab.id);
    if (cm) {
      cm.focus();
      updateCursorFromView(cm, welcomeTab.docId);
    }
  }

  async function pairTab(sourceTabId?: string) {
    const sourceTab = sourceTabId
      ? tabs.find((t) => t.id === sourceTabId)
      : getActiveTab(activePane);
    if (!sourceTab || sourceTab.isBinary || sourceTab.isPreview) {
      showTransientWarning(activePane, "Select a Markdown or HTML tab to pair with a preview");
      return;
    }
    if (!isPreviewableFile(sourceTab.path, sourceTab.title)) {
      showTransientWarning(
        sourceTab.pane,
        "Only Markdown or HTML tabs can be paired with a preview",
      );
      return;
    }

    const oppositePane: PaneId = sourceTab.pane === "left" ? "right" : "left";
    const existingPaired = tabs.find(
      (t) =>
        t.pane === oppositePane &&
        t.isPreview &&
        !t.previewFollow &&
        Boolean(t.previewPaired) &&
        t.previewTargetDocId === sourceTab.docId,
    );
    if (existingPaired) {
      activeTabId = { ...activeTabId, [oppositePane]: existingPaired.id };
      syncPaneVisibility(oppositePane);
      moveInfo = `Already paired with "${sourceTab.title}"`;
      return;
    }

    const oppActive = getActiveTab(oppositePane);
    const reusable =
      (oppActive && oppActive.isPreview && !oppActive.previewPaired ? oppActive : undefined) ??
      tabs.find((t) => t.pane === oppositePane && t.isPreview && t.previewFollow) ??
      tabs.find((t) => t.pane === oppositePane && t.isPreview && !t.previewPaired);

    if (reusable) {
      tabs = tabs.map((t) =>
        t.id === reusable.id
          ? {
              ...t,
              previewFollow: false,
              previewPaired: true,
              previewTargetDocId: sourceTab.docId,
              previewTargetPath: sourceTab.path,
              previewTargetTitle: sourceTab.title,
              previewTargetClosed: false,
            }
          : t,
      );
      activeTabId = { ...activeTabId, [oppositePane]: reusable.id };
    } else {
      createPreviewTab({
        pane: oppositePane,
        mode: "paired",
        targetDocId: sourceTab.docId,
        targetPath: sourceTab.path,
        targetTitle: sourceTab.title,
        activate: true,
        focusPane: false,
      });
    }

    await tick();
    syncAllPaneVisibility();
    moveInfo = `Paired "${sourceTab.title}" with preview`;
  }

  function unpairPreviewTab(tabId?: string) {
    let pTab: EditorTab | undefined;
    if (tabId) {
      pTab = tabs.find((t) => t.id === tabId && t.isPreview);
    } else {
      const current = getActiveTab(activePane);
      if (current?.isPreview && current.previewPaired && !current.previewFollow) {
        pTab = current;
      } else {
        const opp = getActiveTab(activePane === "left" ? "right" : "left");
        if (opp?.isPreview && opp.previewPaired && !opp.previewFollow) {
          pTab = opp;
        }
      }
    }
    if (!pTab || !pTab.previewPaired || pTab.previewFollow) {
      showTransientWarning(activePane, "No paired preview tab selected to unpair");
      return;
    }
    tabs = tabs.map((t) =>
      t.id === pTab.id ? { ...t, previewFollow: false, previewPaired: false } : t,
    );
    moveInfo = pTab.previewTargetTitle
      ? `Unpaired "${pTab.previewTargetTitle}" (kept as Pinned)`
      : "Preview unpaired (kept as Pinned)";
  }

  function togglePreviewFollow(tabId?: string) {
    let pTab: EditorTab | undefined;
    if (tabId) {
      pTab = tabs.find((t) => t.id === tabId && t.isPreview);
    } else {
      const active = getActiveTab(activePane);
      pTab = active?.isPreview ? active : tabs.find((t) => t.isPreview);
    }
    if (!pTab) return;
    const nextFollow = !pTab.previewFollow;
    if (nextFollow) {
      const oppTab = findOppositeActivePreviewableTab(pTab.pane);
      tabs = tabs.map((t) =>
        t.id === pTab.id
          ? {
              ...t,
              previewFollow: true,
              previewPaired: false,
              previewTargetDocId: oppTab ? oppTab.docId : t.previewTargetDocId,
              previewTargetPath: oppTab ? oppTab.path : t.previewTargetPath,
              previewTargetTitle: oppTab ? oppTab.title : t.previewTargetTitle,
              previewTargetClosed: oppTab ? false : Boolean(t.previewTargetClosed),
            }
          : t,
      );
      moveInfo = "Preview switched to Follow mode";
    } else {
      tabs = tabs.map((t) =>
        t.id === pTab.id ? { ...t, previewFollow: false, previewPaired: false } : t,
      );
      moveInfo = pTab.previewTargetTitle
        ? `Preview pinned to "${pTab.previewTargetTitle}"`
        : "Preview switched to Pinned mode";
    }
  }

  function getPreviewRenderState(pTab: EditorTab | null) {
    void docRevision;
    if (!pTab || !pTab.isPreview) {
      return {
        markdown: "",
        bytes: 0,
        targetPath: null as string | null,
        targetTitle: null as string | null,
        targetClosed: false,
        editorLine: 1,
      };
    }
    const targetDocId = pTab.previewTargetDocId ?? null;
    const doc = targetDocId ? getDocument(targetDocId) : undefined;
    if (doc) {
      const bytes = new TextEncoder().encode(doc.content).length;
      previewLastContentMap.set(pTab.id, { text: doc.content, bytes });
      return {
        markdown: doc.content,
        bytes,
        targetPath: doc.path,
        targetTitle: doc.title,
        targetInstanceId:
          tabs.find((t) => !t.isPreview && !t.isBinary && t.docId === doc.id)?.id ?? doc.id,
        targetClosed: Boolean(pTab.previewTargetClosed),
        editorLine: editorLineByDocId[doc.id] ?? 1,
      };
    }
    const cached = previewLastContentMap.get(pTab.id);
    return {
      markdown: cached ? cached.text : "",
      bytes: cached ? cached.bytes : 0,
      targetPath: pTab.previewTargetPath ?? null,
      targetTitle: pTab.previewTargetTitle ?? null,
      targetInstanceId: pTab.previewTargetDocId ?? null,
      targetClosed: Boolean(pTab.previewTargetClosed),
      editorLine: targetDocId ? (editorLineByDocId[targetDocId] ?? 1) : 1,
    };
  }

  function jumpEditorToLine(pTab: EditorTab, lineNumber: number) {
    const targetDocId = pTab.previewTargetDocId;
    if (!targetDocId) return;
    const editTab = tabs.find((t) => !t.isPreview && !t.isBinary && t.docId === targetDocId);
    if (!editTab) return;
    const cm = viewMap.get(editTab.id);
    if (!cm) return;
    selectTab(editTab.pane, editTab.id);
    const clampedLine = Math.max(1, Math.min(cm.state.doc.lines, lineNumber));
    const lineObj = cm.state.doc.line(clampedLine);
    cm.dispatch({
      selection: { anchor: lineObj.from },
      effects: EditorView.scrollIntoView(lineObj.from, { y: "center" }),
    });
    cm.focus();
  }

  // Keep follow-mode preview tabs synced with the opposite pane's active previewable tab.
  $effect(() => {
    void activeTabId.left;
    void activeTabId.right;
    void tabs.map((t) => `${t.id}:${t.pane}:${t.docId}:${t.title}:${t.path ?? ""}`).join("|");

    let changed = false;
    const nextTabs = tabs.map((t) => {
      if (!t.isPreview || !t.previewFollow) return t;
      const oppTab = findOppositeActivePreviewableTab(t.pane);
      if (!oppTab) {
        // Non-previewable tab in opposite pane: keep showing previous target!
        return t;
      }
      if (
        t.previewTargetDocId === oppTab.docId &&
        t.previewTargetPath === oppTab.path &&
        t.previewTargetTitle === oppTab.title &&
        !t.previewTargetClosed
      ) {
        return t;
      }
      changed = true;
      return {
        ...t,
        previewTargetDocId: oppTab.docId,
        previewTargetPath: oppTab.path,
        previewTargetTitle: oppTab.title,
        previewTargetClosed: false,
      };
    });
    if (changed) {
      tabs = nextTabs;
    }
  });

  function executeCommand(command: CommandId) {
    if (command === "search.quickOpen") {
      quickOpenVisible = true;
    } else if (command === "file.open") {
      void handleOpenFile(activePane);
    } else if (command === "file.save") {
      void saveActiveTab();
    } else if (command === "workspace.openFolder") {
      void handleOpenFolder();
    } else if (command === "workspace.refresh" && workspaceRoot) {
      void refreshWorkspace(workspaceRoot);
    } else if (command === "settings.openConfig") {
      void openConfigFile();
    } else if (command === "preview.toggle") {
      void openOrFocusPreview();
    } else if (command === "preview.toggleFollow") {
      togglePreviewFollow();
    } else if (command === "preview.pair") {
      void pairTab();
    } else if (command === "preview.unpair") {
      unpairPreviewTab();
    }
  }

  function handleGlobalKeydown(event: KeyboardEvent) {
    if (pendingClose) return;
    const cmd = matchCommandFromKeyEvent(event, keybindingOverrides);
    if (!cmd) return;
    event.preventDefault();
    executeCommand(cmd);
  }

  function syncPairedOppositePane(sourcePane: PaneId, sourceTab: EditorTab) {
    if (syncingPair) return;
    const oppositePane: PaneId = sourcePane === "left" ? "right" : "left";
    let partner: EditorTab | undefined;

    if (sourceTab.isPreview) {
      if (!sourceTab.previewPaired || sourceTab.previewFollow || !sourceTab.previewTargetDocId) {
        return;
      }
      const lastId = lastActiveTabIdByDocAndPane.get(
        `${oppositePane}:${sourceTab.previewTargetDocId}`,
      );
      if (lastId) {
        partner = tabs.find(
          (t) =>
            t.id === lastId &&
            t.pane === oppositePane &&
            !t.isPreview &&
            !t.isBinary &&
            t.docId === sourceTab.previewTargetDocId,
        );
      }
      if (!partner) {
        partner = tabs.find(
          (t) =>
            t.pane === oppositePane &&
            !t.isPreview &&
            !t.isBinary &&
            t.docId === sourceTab.previewTargetDocId,
        );
      }
    } else if (!sourceTab.isBinary) {
      partner = tabs.find(
        (t) =>
          t.pane === oppositePane &&
          t.isPreview &&
          !t.previewFollow &&
          Boolean(t.previewPaired) &&
          t.previewTargetDocId === sourceTab.docId,
      );
    }

    if (!partner || activeTabId[oppositePane] === partner.id) return;

    syncingPair = true;
    try {
      activeTabId = { ...activeTabId, [oppositePane]: partner.id };
      if (!partner.isPreview && !partner.isBinary) {
        lastActiveTabIdByDocAndPane.set(`${oppositePane}:${partner.docId}`, partner.id);
      }
      // Sync visibility only: never steal activePane or keyboard focus from the operated pane.
      syncPaneVisibility(oppositePane);
    } finally {
      syncingPair = false;
    }
  }

  function selectTab(pane: PaneId, tabId: string) {
    const selectedTab = tabs.find((t) => t.id === tabId && t.pane === pane);
    activeTabId = { ...activeTabId, [pane]: tabId };
    activePane = pane;
    if (selectedTab && !selectedTab.isPreview && !selectedTab.isBinary) {
      lastActiveTabIdByDocAndPane.set(`${pane}:${selectedTab.docId}`, selectedTab.id);
    }
    syncPaneVisibility(pane);
    if (selectedTab) {
      syncPairedOppositePane(pane, selectedTab);
    }
    const cm = viewMap.get(tabId);
    if (cm) {
      cm.focus();
      updateCursorFromView(cm);
    }
  }

  function refocusActiveEditor() {
    const currentId = activeTabId[activePane];
    if (!currentId) return;
    const cm = viewMap.get(currentId);
    if (cm) {
      cm.focus();
      updateCursorFromView(cm);
    }
  }

  function requestCloseTab(pane: PaneId, tabId: string) {
    if (pendingClose) return;
    const closingTab = tabs.find((t) => t.id === tabId);
    if (!closingTab) return;
    if (!closingTab.isPreview && !closingTab.isBinary && isDocumentDirty(closingTab.docId)) {
      const hasOtherView = tabs.some(
        (t) =>
          t.id !== closingTab.id &&
          !t.isPreview &&
          !t.isBinary &&
          t.docId === closingTab.docId,
      );
      if (!hasOtherView) {
        const doc = getDocument(closingTab.docId);
        pendingClose = {
          pane,
          tabId,
          docId: closingTab.docId,
          title: doc?.title ?? closingTab.title,
          hasPath: Boolean(doc?.path),
        };
        return;
      }
    }
    closeTab(pane, tabId);
  }

  function cancelPendingClose() {
    if (closingSaveBusy) return;
    pendingClose = null;
    refocusActiveEditor();
  }

  function confirmDiscardPendingClose() {
    if (closingSaveBusy || !pendingClose) return;
    const target = pendingClose;
    pendingClose = null;
    void window.dosfolio?.removeRecovery(target.docId);
    closeTab(target.pane, target.tabId);
  }

  async function confirmSavePendingClose() {
    if (closingSaveBusy || !pendingClose) return;
    const target = pendingClose;
    if (!target.hasPath) return;
    closingSaveBusy = true;
    try {
      const saved = await saveDocumentById(target.docId);
      pendingClose = null;
      if (saved) {
        closeTab(target.pane, target.tabId);
      } else {
        refocusActiveEditor();
      }
    } finally {
      closingSaveBusy = false;
    }
  }

  function closeTab(pane: PaneId, tabId: string) {
    const closingTab = tabs.find((t) => t.id === tabId);
    const cm = viewMap.get(tabId);
    if (cm) {
      if (closingTab) {
        detachView(closingTab.docId, cm);
      }
      cm.destroy();
      viewMap.delete(tabId);
    }
    relocatorMap.delete(tabId);
    lockCompartmentMap.delete(tabId);
    settingsCompartmentMap.delete(tabId);
    themeCompartmentMap.delete(tabId);
    visibilityCompartmentMap.delete(tabId);
    lastAppliedSettingsKeyMap.delete(tabId);
    lockNotifiedTabs.delete(tabId);
    lastCompositionEndMap.delete(tabId);
    imeBlockedClickSet.delete(tabId);

    previewLastContentMap.delete(tabId);
    if (closingTab && !closingTab.isPreview && !closingTab.isBinary) {
      const key = `${closingTab.pane}:${closingTab.docId}`;
      if (lastActiveTabIdByDocAndPane.get(key) === tabId) {
        lastActiveTabIdByDocAndPane.delete(key);
      }
    }
    const remainingInPane = tabs.filter((t) => t.pane === pane && t.id !== tabId);
    let nextTabs = tabs.filter((t) => t.id !== tabId);

    // If a pinned/paired preview tab's target document was just closed (and no other view holds it),
    // keep its last rendered content, mark it as closed, and dissolve any pairing.
    if (closingTab && !closingTab.isPreview && !closingTab.isBinary) {
      const stillOpen = nextTabs.some(
        (t) => !t.isPreview && !t.isBinary && t.docId === closingTab.docId,
      );
      if (!stillOpen) {
        welcomeDocIds.delete(closingTab.docId);
        nextTabs = nextTabs.map((t) => {
          if (t.isPreview && !t.previewFollow && t.previewTargetDocId === closingTab.docId) {
            return { ...t, previewTargetClosed: true, previewPaired: false };
          }
          return t;
        });
      }
    }
    tabs = nextTabs;

    if (activeTabId[pane] === tabId) {
      const nextActive =
        remainingInPane.length > 0 ? remainingInPane[remainingInPane.length - 1].id : null;
      activeTabId = { ...activeTabId, [pane]: nextActive };
    }
    syncPaneVisibility(pane);
    if (activeTabId[pane]) {
      const nextView = viewMap.get(activeTabId[pane]!);
      if (nextView) {
        nextView.focus();
        updateCursorFromView(nextView);
      }
    }
  }

  function isTabComposingOrJustEnded(tabId: string): boolean {
    const cm = viewMap.get(tabId);
    const relocator = relocatorMap.get(tabId);
    if (!cm) return false;
    if (cm.composing || cm.compositionStarted || Boolean(relocator?.isComposing())) {
      return true;
    }
    const lastEnd = lastCompositionEndMap.get(tabId);
    return lastEnd !== undefined && performance.now() - lastEnd < COMPOSITION_GUARD_WINDOW_MS;
  }

  function handleMoveMouseDown(event: MouseEvent, tabId: string) {
    event.preventDefault();
    if (isTabComposingOrJustEnded(tabId)) {
      imeBlockedClickSet.add(tabId);
      const tab = tabs.find((t) => t.id === tabId);
      showTransientWarning(
        tab ? tab.pane : activePane,
        "Cannot move tab while IME composition is active. Commit input first.",
      );
    } else {
      imeBlockedClickSet.delete(tabId);
    }
  }

  // Always relocate EditorView across panes via the Step 0.2 save/restore wrapper.
  function moveTabToOtherPane(tabId: string) {
    const tab = tabs.find((t) => t.id === tabId);
    if (!tab) return;
    if (tab.isPreview || tab.isBinary) {
      const fromPane = tab.pane;
      const toPane: PaneId = fromPane === "left" ? "right" : "left";
      const prevRemaining = tabs.filter((t) => t.pane === fromPane && t.id !== tabId);
      tabs = tabs.map((t) => (t.id === tabId ? { ...t, pane: toPane } : t));
      activeTabId = {
        ...activeTabId,
        [fromPane]:
          activeTabId[fromPane] === tabId
            ? prevRemaining.length > 0
              ? prevRemaining[prevRemaining.length - 1].id
              : null
            : activeTabId[fromPane],
        [toPane]: tabId,
      };
      activePane = toPane;
      syncAllPaneVisibility();
      return;
    }
    const relocator = relocatorMap.get(tabId);
    const cm = viewMap.get(tabId);
    if (!relocator || !cm) return;

    // Guard: Chromium/fcitx5 may fire `compositionend` between mousedown and click.
    // Block both active composition and clicks immediately following compositionend.
    if (imeBlockedClickSet.delete(tabId) || isTabComposingOrJustEnded(tabId)) {
      showTransientWarning(
        tab.pane,
        "Cannot move tab while IME composition is active. Commit input first.",
      );
      return;
    }

    const fromPane = tab.pane;
    const toPane: PaneId = fromPane === "left" ? "right" : "left";
    const targetHost = hostForPane(toPane);

    const deferred = relocator.relocate(
      targetHost,
      (res) => {
        syncAllPaneVisibility();
        // macOS may drop a synchronous focus() called in the same frame as DOM relocation.
        // Explicitly re-focus after visibility sync and rAF when the moved tab is active.
        if (activeTabId[toPane] === tabId) {
          cm.focus();
          activePane = toPane;
        }
        const finalFocus = cm.hasFocus;
        moveInfo = `Moved ${fromPane}→${toPane} scroll:${Math.round(res.before.scrollTop)}→${Math.round(res.afterScrollTop)} sel:${res.before.selFrom}-${res.before.selTo}→${res.afterSelFrom}-${res.afterSelTo} focus:${res.before.hadFocus}→${finalFocus}`;
        if (res.deferred) {
          moveInfo += " [after IME commit]";
        }
        updateCursorFromView(cm);
      },
      () => {
        flushSync(() => {
          const prevRemaining = tabs.filter((t) => t.pane === fromPane && t.id !== tabId);
          tabs = tabs.map((t) => (t.id === tabId ? { ...t, pane: toPane } : t));
          activeTabId = {
            ...activeTabId,
            [fromPane]:
              activeTabId[fromPane] === tabId
                ? prevRemaining.length > 0
                  ? prevRemaining[prevRemaining.length - 1].id
                  : null
                : activeTabId[fromPane],
            [toPane]: tabId,
          };
          activePane = toPane;
        });
        syncAllPaneVisibility();
      },
    );

    if (deferred) {
      moveInfo = "Deferring tab move until IME composition commits";
    }
  }

  function startSplitDrag(event: PointerEvent) {
    event.preventDefault();
    dragging = true;
    const onMove = (e: PointerEvent) => {
      if (!workspaceEl) return;
      const rect = workspaceEl.getBoundingClientRect();
      if (rect.width <= 0) return;
      const ratio = (e.clientX - rect.left) / rect.width;
      leftRatio = Math.min(0.8, Math.max(0.2, ratio));
    };
    const onUp = () => {
      dragging = false;
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  }

  const activeTab = $derived(getActiveTab(activePane));
  const activeDoc = $derived(activeTab && !activeTab.isBinary ? getDocument(activeTab.docId) : undefined);
  const leftActiveTab = $derived(getActiveTab("left"));
  const rightActiveTab = $derived(getActiveTab("right"));
  const leftSettingsFileKey = $derived(
    leftActiveTab && !leftActiveTab.isBinary && !leftActiveTab.isPreview
      ? resolveConfigFileKey(leftActiveTab.path, configPaths)
      : null,
  );
  const rightSettingsFileKey = $derived(
    rightActiveTab && !rightActiveTab.isBinary && !rightActiveTab.isPreview
      ? resolveConfigFileKey(rightActiveTab.path, configPaths)
      : null,
  );
  function buildSettingsDiagBanner(fileKey: string | null) {
    if (!fileKey) return null;
    const errs = settingsErrorsByFile[fileKey] ?? [];
    const warns = settingsWarningsByFile[fileKey] ?? [];
    const otherSummary = formatOtherFilesSummary(
      settingsErrorsByFile,
      settingsWarningsByFile,
      fileKey,
    );
    if (errs.length === 0 && warns.length === 0 && !otherSummary) return null;
    return { fileKey, errs, warns, otherSummary };
  }

  const leftDiagBanner = $derived(buildSettingsDiagBanner(leftSettingsFileKey));
  const rightDiagBanner = $derived(buildSettingsDiagBanner(rightSettingsFileKey));
  const leftPreviewState = $derived(
    leftActiveTab?.isPreview ? getPreviewRenderState(leftActiveTab) : null,
  );
  const rightPreviewState = $derived(
    rightActiveTab?.isPreview ? getPreviewRenderState(rightActiveTab) : null,
  );
  const leftPreviewEditorLine = $derived(
    leftActiveTab?.isPreview && leftActiveTab.previewTargetDocId
      ? (editorLineByDocId[leftActiveTab.previewTargetDocId] ?? 1)
      : 1,
  );
  const rightPreviewEditorLine = $derived(
    rightActiveTab?.isPreview && rightActiveTab.previewTargetDocId
      ? (editorLineByDocId[rightActiveTab.previewTargetDocId] ?? 1)
      : 1,
  );
  const leftPreviewTargetPath = $derived(leftPreviewState?.targetPath ?? null);
  const leftPreviewTargetTitle = $derived(leftPreviewState?.targetTitle ?? null);
  const rightPreviewTargetPath = $derived(rightPreviewState?.targetPath ?? null);
  const rightPreviewTargetTitle = $derived(rightPreviewState?.targetTitle ?? null);
  const ctxTab = $derived(contextMenu ? tabs.find((t) => t.id === contextMenu?.tabId) : undefined);

  async function pollExternalChanges() {
    const bridge = window.dosfolio;
    if (!bridge || watchBusy) return;
    const files = listWatchedDocuments();
    watchBusy = true;
    try {
      if (files.length > 0) {
        const res = await bridge.checkFileChanges(files, workspaceRoot);
        for (const ev of res.events) {
          if (ev.status === "modified") {
            const doc = getDocument(ev.docId);
            if (doc && !(doc.externalState === "modified" && doc.keepExternalOverride)) {
              setDocumentExternalState(ev.docId, "modified", false);
              syncDocumentTabs(ev.docId);
            }
          } else if (ev.status === "deleted") {
            setDocumentExternalState(ev.docId, "deleted", false);
            syncDocumentTabs(ev.docId);
          } else if (ev.status === "renamed" && ev.newPath) {
            renameTrackedDocument(ev.docId, ev.newPath, ev.mtimeMs, ev.bytes, ev.inode);
            syncDocumentTabs(ev.docId);
            moveInfo = `Tracked moved file: ${baseName(ev.newPath)}`;
          }
        }
      }

      if (connected && settingsLoadedOnce) {
        const activeT = getActiveTab(activePane);
        const activePath = activeT && !activeT.isBinary ? activeT.path : null;
        const cfgCheck = await bridge.checkSettingsChanges({
          workspaceRoot,
          activeFilePath: activePath,
          previousFingerprint: settingsFingerprint,
        });
        if (cfgCheck.changed) {
          await reloadSettings("poll");
        }
      }
    } catch {
      // Ignore transient polling errors
    } finally {
      watchBusy = false;
    }
  }

  function isWelcomeDocId(docId: string): boolean {
    return (
      welcomeDocIds.has(docId) ||
      tabs.some((t) => t.isWelcome && !t.isPreview && !t.isBinary && t.docId === docId)
    );
  }

  async function flushRecoveryBuffers() {
    const bridge = window.dosfolio;
    if (!bridge || !connected) return;
    for (const doc of listDirtyDocuments()) {
      if (isWelcomeDocId(doc.id)) continue;
      try {
        await bridge.writeRecovery({
          docId: doc.id,
          path: doc.path,
          content: doc.content,
          diskMtimeMs: doc.path ? doc.mtimeMs : null,
          diskBytes: doc.path ? doc.bytes : null,
          diskInode: doc.path ? doc.inode : null,
        });
      } catch {
        // Best-effort periodic snapshot
      }
    }
  }

  function buildSessionSnapshot(): SessionData {
    // Exclude Welcome pair BEFORE computing active tab indices per pane (D45 §3.2).
    const persistableTabs = tabs.filter((t) => !t.isWelcome);
    const leftTabs = persistableTabs.filter((t) => t.pane === "left");
    const rightTabs = persistableTabs.filter((t) => t.pane === "right");
    const rawLeftIdx = activeTabId.left
      ? leftTabs.findIndex((t) => t.id === activeTabId.left)
      : -1;
    const rawRightIdx = activeTabId.right
      ? rightTabs.findIndex((t) => t.id === activeTabId.right)
      : -1;
    const activeLeftIdx =
      rawLeftIdx >= 0 ? rawLeftIdx : leftTabs.length > 0 ? leftTabs.length - 1 : -1;
    const activeRightIdx =
      rawRightIdx >= 0 ? rawRightIdx : rightTabs.length > 0 ? rightTabs.length - 1 : -1;

    const sessionTabs: SessionTabData[] = persistableTabs.map((t) => {
      const cm = viewMap.get(t.id);
      const sel = cm?.state.selection.main;
      return {
        docId: t.docId,
        title: t.title,
        path: t.path,
        pane: t.pane,
        locked: t.locked,
        cursorFrom: sel ? sel.from : 0,
        cursorTo: sel ? sel.to : 0,
        scrollTop: cm ? cm.scrollDOM.scrollTop : 0,
        isBinary: Boolean(t.isBinary),
        isPreview: Boolean(t.isPreview),
        previewFollow: t.isPreview ? Boolean(t.previewFollow) : true,
        previewPaired: t.isPreview ? Boolean(t.previewPaired && !t.previewFollow) : false,
        previewTargetDocId: t.isPreview ? (t.previewTargetDocId ?? null) : null,
        previewTargetPath: t.isPreview ? (t.previewTargetPath ?? null) : null,
        previewTargetTitle: t.isPreview ? (t.previewTargetTitle ?? null) : null,
      };
    });

    return {
      version: 1,
      workspaceRoot,
      activePane,
      leftRatio,
      activeLeftIndex: activeLeftIdx >= 0 ? activeLeftIdx : null,
      activeRightIndex: activeRightIdx >= 0 ? activeRightIdx : null,
      tabs: sessionTabs,
    };
  }

  async function persistSessionNow() {
    const bridge = window.dosfolio;
    if (!bridge || !sessionReady || !connected) return;
    try {
      await bridge.saveSession(buildSessionSnapshot());
    } catch {
      // Best-effort session persistence
    }
  }

  function scheduleSaveSession() {
    if (!sessionReady || !connected || preparingQuit) return;
    if (sessionSaveTimer !== null) {
      window.clearTimeout(sessionSaveTimer);
    }
    sessionSaveTimer = window.setTimeout(() => {
      sessionSaveTimer = null;
      void persistSessionNow();
    }, 600);
  }

  async function restoreSessionOrWelcome() {
    if (sessionInitStarted) return;
    sessionInitStarted = true;
    const bridge = window.dosfolio;
    if (!bridge) {
      await ensureWelcomePair();
      return;
    }

    try {
      const [{ session }, { entries: recoveryEntries }] = await Promise.all([
        bridge.loadSession(),
        bridge.listRecovery(),
      ]);

      if (session?.workspaceRoot) {
        workspaceRoot = session.workspaceRoot;
        void refreshWorkspace(session.workspaceRoot);
      }
      if (session && typeof session.leftRatio === "number") {
        leftRatio = Math.min(0.8, Math.max(0.2, session.leftRatio));
      }

      if (session && Array.isArray(session.tabs) && session.tabs.length > 0) {
        const recoveryByDocId = new Map<string, RecoveryEntry>();
        const recoveryByPath = new Map<string, RecoveryEntry>();
        for (const rec of recoveryEntries) {
          recoveryByDocId.set(rec.docId, rec);
          if (rec.path) recoveryByPath.set(rec.path, rec);
        }

        const restoredLeftIds: string[] = [];
        const restoredRightIds: string[] = [];

        for (const sTab of session.tabs) {
          const pane: PaneId = sTab.pane === "right" ? "right" : "left";
          const bucket = pane === "left" ? restoredLeftIds : restoredRightIds;

          if (sTab.isPreview) {
            const follow = sTab.previewFollow !== false;
            const paired = !follow && Boolean(sTab.previewPaired);
            const created = createPreviewTab({
              pane,
              mode: follow ? "follow" : paired ? "paired" : "pinned",
              targetDocId: sTab.previewTargetDocId ?? null,
              targetPath: sTab.previewTargetPath ?? null,
              targetTitle: sTab.previewTargetTitle ?? null,
              activate: false,
              focusPane: false,
            });
            bucket.push(created.id);
            continue;
          }

          if (sTab.path) {
            try {
              const file = await bridge.readFile(sTab.path);
              if (file.kind === "binary") {
                await openBinaryTab(pane, file);
                const created = tabs[tabs.length - 1];
                if (created) bucket.push(created.id);
                continue;
              }
              const rec =
                recoveryByDocId.get(file.resolvedPath) ??
                recoveryByDocId.get(sTab.docId) ??
                recoveryByPath.get(sTab.path);
              const doc = restoreFileDocument(file, rec);
              if (rec && rec.docId !== doc.id) {
                // Migrate legacy/orphaned recovery record to canonical doc.id (resolvedPath) before removing it.
                try {
                  const written = await bridge.writeRecovery({
                    docId: doc.id,
                    path: doc.path,
                    content: doc.content,
                    diskMtimeMs: doc.path ? doc.mtimeMs : null,
                    diskBytes: doc.path ? doc.bytes : null,
                    diskInode: doc.path ? doc.inode : null,
                  });
                  if (!written?.skipped) {
                    await bridge.removeRecovery(rec.docId);
                  }
                } catch {
                  // Best-effort migration
                }
              }
              const created = await openDocumentTab(pane, doc, Boolean(sTab.locked), false);
              if (created) {
                bucket.push(created.id);
                const cm = viewMap.get(created.id);
                if (cm) {
                  const maxPos = cm.state.doc.length;
                  const from = Math.max(0, Math.min(maxPos, sTab.cursorFrom ?? 0));
                  const to = Math.max(0, Math.min(maxPos, sTab.cursorTo ?? from));
                  cm.dispatch({ selection: { anchor: from, head: to } });
                  const top = sTab.scrollTop ?? 0;
                  cm.scrollDOM.scrollTop = top;
                  requestAnimationFrame(() => {
                    cm.scrollDOM.scrollTop = top;
                  });
                }
              }
            } catch {
              // Skip deleted/unreadable files without blocking startup (D21)
            }
          } else {
            const rec = recoveryByDocId.get(sTab.docId);
            const doc = restoreUntitledDocument(
              sTab.docId || `untitled-${nextTabSeq}`,
              sTab.title || "Untitled",
              rec ? rec.content : "",
              Boolean(rec),
            );
            const created = await openDocumentTab(pane, doc, Boolean(sTab.locked), false);
            if (created) {
              bucket.push(created.id);
              const cm = viewMap.get(created.id);
              if (cm) {
                const maxPos = cm.state.doc.length;
                const from = Math.max(0, Math.min(maxPos, sTab.cursorFrom ?? 0));
                const to = Math.max(0, Math.min(maxPos, sTab.cursorTo ?? from));
                cm.dispatch({ selection: { anchor: from, head: to } });
                const top = sTab.scrollTop ?? 0;
                cm.scrollDOM.scrollTop = top;
                requestAnimationFrame(() => {
                  cm.scrollDOM.scrollTop = top;
                });
              }
            }
          }
        }

        if (restoredLeftIds.length > 0 || restoredRightIds.length > 0) {
          // Mark pinned/paired preview tabs whose target doc wasn't restored as closed (D21 / D45)
          tabs = tabs.map((t) => {
            if (!t.isPreview || t.previewFollow || !t.previewTargetDocId) return t;
            const exists = tabs.some(
              (other) => !other.isPreview && !other.isBinary && other.docId === t.previewTargetDocId,
            );
            return exists ? t : { ...t, previewTargetClosed: true, previewPaired: false };
          });
        }
      }

      // Always open a fresh Welcome pair on startup regardless of restored tabs (D45 §3.1).
      await ensureWelcomePair();
      sessionReady = true;
    } catch {
      await ensureWelcomePair();
      sessionReady = true;
    }
  }

  $effect(() => {
    if (connected && !sessionInitStarted) {
      void reloadSettings("init").then(() => restoreSessionOrWelcome());
    }
  });

  // Persist session whenever layout/tabs change (debounced)
  $effect(() => {
    void tabs.length;
    void activeTabId.left;
    void activeTabId.right;
    void activePane;
    void leftRatio;
    void workspaceRoot;
    void tabs.map((t) => `${t.id}:${t.pane}:${t.locked}:${t.path ?? ""}:${t.isPreview ? 1 : 0}:${t.previewFollow ? 1 : 0}:${t.previewPaired ? 1 : 0}:${t.previewTargetDocId ?? ""}`).join("|");
    scheduleSaveSession();
  });

  // Stop background save/watch timers immediately if the sidecar disconnects.
  $effect(() => {
    if (!connected && sessionReady) {
      if (sessionSaveTimer !== null) {
        window.clearTimeout(sessionSaveTimer);
        sessionSaveTimer = null;
      }
      if (recoveryTimer !== null) {
        window.clearInterval(recoveryTimer);
        recoveryTimer = null;
      }
      if (watchTimer !== null) {
        window.clearInterval(watchTimer);
        watchTimer = null;
      }
    }
  });

  let preparingQuit = false;

  onMount(() => {
    const onBeforeUnload = () => {
      if (!connected || preparingQuit) return;
      void flushRecoveryBuffers();
      void persistSessionNow();
    };
    window.addEventListener("beforeunload", onBeforeUnload);

    const unsubscribeQuit = window.dosfolio?.onPrepareQuit?.(() => {
      if (preparingQuit) {
        window.dosfolio?.notifyQuitReady?.();
        return;
      }
      preparingQuit = true;
      if (sessionSaveTimer !== null) {
        window.clearTimeout(sessionSaveTimer);
        sessionSaveTimer = null;
      }
      if (recoveryTimer !== null) {
        window.clearInterval(recoveryTimer);
        recoveryTimer = null;
      }
      if (watchTimer !== null) {
        window.clearInterval(watchTimer);
        watchTimer = null;
      }
      if (!connected) {
        window.dosfolio?.notifyQuitReady?.();
        return;
      }
      void (async () => {
        try {
          await flushRecoveryBuffers();
          await persistSessionNow();
        } finally {
          window.dosfolio?.notifyQuitReady?.();
        }
      })();
    });

    watchTimer = window.setInterval(() => void pollExternalChanges(), 1500);
    recoveryTimer = window.setInterval(() => {
      if (!connected || preparingQuit) return;
      void flushRecoveryBuffers();
      void persistSessionNow();
    }, 5000);

    // [Step 1.6 / D37] Pre-warm KaTeX and Mermaid during startup idle time.
    const scheduleWarmUp = () => {
      void warmUpPreviewLibraries().then((ms) => {
        console.log(`[perf:preview-warmup] ${ms.toFixed(1)}ms`);
      });
    };
    const w = window as Window & {
      requestIdleCallback?: (cb: () => void, opts?: { timeout?: number }) => number;
    };
    const idleTimer = w.requestIdleCallback
      ? w.requestIdleCallback(scheduleWarmUp, { timeout: 2000 })
      : window.setTimeout(scheduleWarmUp, 800);

    return () => {
      window.removeEventListener("beforeunload", onBeforeUnload);
      unsubscribeQuit?.();
      const cw = window as Window & { cancelIdleCallback?: (id: number) => void };
      if (cw.cancelIdleCallback) cw.cancelIdleCallback(idleTimer);
      else window.clearTimeout(idleTimer);
      if (transientBannerTimer !== null) window.clearTimeout(transientBannerTimer);
      if (sessionSaveTimer !== null) window.clearTimeout(sessionSaveTimer);
      if (watchTimer !== null) window.clearInterval(watchTimer);
      if (recoveryTimer !== null) window.clearInterval(recoveryTimer);
      for (const cm of viewMap.values()) {
        cm.destroy();
      }
      viewMap.clear();
      relocatorMap.clear();
      lockCompartmentMap.clear();
      settingsCompartmentMap.clear();
      themeCompartmentMap.clear();
      visibilityCompartmentMap.clear();
      lastAppliedSettingsKeyMap.clear();
    };
  });
</script>

<svelte:window
  onkeydown={handleGlobalKeydown}
  onclick={(e) => {
    if (e.button !== 0 || !contextMenu) return;
    if (e.target instanceof Element && e.target.closest(".context-menu")) return;
    contextMenu = null;
  }}
/>

<div class={["product-shell", dragging && "dragging"]}>
  <div class="main-area">
    <aside class="sidebar">
      <div class="sidebar-header">
        <span>EXPLORER</span>
        <div class="sidebar-header-actions">
          <button
            class="mini-btn"
            onclick={() => executeCommand("settings.openConfig")}
            title="Open Settings (Ctrl+, / Cmd+,)"
          >
            Settings
          </button>
          <button
            class="mini-btn"
            onclick={() => executeCommand("search.quickOpen")}
            title="Quick Open (Ctrl+P / Cmd+P)"
          >
            Search
          </button>
          {#if workspaceRoot}
            <button
              class="mini-btn"
              onclick={() => executeCommand("workspace.refresh")}
              title="Refresh tree and index"
            >
              Refresh
            </button>
          {/if}
        </div>
      </div>
      <div class="sidebar-actions">
        <button class="open-btn" onclick={() => void handleOpenFolder()}>
          Open Folder…
        </button>
        <button class="open-btn" onclick={() => void handleOpenFile(activePane)}>
          Open File… ({activePane === "left" ? "Left" : "Right"} pane)
        </button>
      </div>
      {#if workspaceRoot}
        <div class="workspace-meta" title={workspaceRoot}>
          <span class="ws-name">{baseName(workspaceRoot)}</span>
          <span class="ws-stat">
            {#if indexing}
              Scanning...
            {:else}
              {indexedCount.toLocaleString()} files{#if lastScanMs !== null} ({lastScanMs.toFixed(0)}ms){/if}
            {/if}
          </span>
        </div>
        <div class="tree-scroll">
          {#each rootEntries as entry (entry.path)}
            <FileTreeNode
              {entry}
              depth={0}
              {refreshToken}
              onOpenFile={(p) => void openFileByPath(p, activePane)}
            />
          {/each}
        </div>
      {:else}
        <p class="placeholder">
          Open a workspace folder to browse files and use Quick Open (Ctrl+P / Cmd+P).
        </p>
      {/if}
    </aside>

    <section class="workspace" bind:this={workspaceEl}>
      <!-- Left Pane -->
      <div
        class={["pane", activePane === "left" && "focused-pane"]}
        style="flex-basis: {leftRatio * 100}%;"
        role="region"
        aria-label="Left pane"
        onpointerdown={() => (activePane = "left")}
      >
        <div class="tab-bar">
          <div class="tabs">
            {#each tabs.filter((t) => t.pane === "left") as tab (tab.id)}
              <div
                class={["tab", activeTabId.left === tab.id && "active"]}
                oncontextmenu={(e) => {
                  e.preventDefault();
                  e.stopPropagation();
                  contextMenu = { tabId: tab.id, x: e.clientX, y: e.clientY };
                }}
                role="presentation"
              >
                {#if tab.locked}
                  <button
                    class="tab-icon lock-icon"
                    onclick={() => toggleTabLock(tab.id)}
                    title="Unlock tab"
                  >
                    🔒
                  </button>
                {/if}
                <button
                  class="tab-title"
                  onclick={() => selectTab("left", tab.id)}
                  title={tab.isPreview ? (tab.previewTargetPath ?? tab.previewTargetTitle ?? tab.title) : (tab.path ?? tab.title)}
                >
                  {#if tab.isPreview}Preview{#if !tab.previewFollow && tab.previewTargetTitle}: {tab.previewTargetTitle}{/if}{:else}{tab.title}{/if}
                </button>
                {#if tab.dirty}
                  <span class="badge badge-unsaved">Unsaved</span>
                {/if}
                {#if tab.isPreview}
                  <button
                    class={[
                      "badge",
                      tab.previewFollow
                        ? "badge-follow"
                        : tab.previewPaired
                          ? "badge-paired"
                          : "badge-pinned",
                    ]}
                    onclick={() => togglePreviewFollow(tab.id)}
                    title={tab.previewFollow
                      ? "Follow mode (click to pin)"
                      : tab.previewPaired
                        ? "Paired mode (click to switch to Follow)"
                        : "Pinned mode (click to switch to Follow)"}
                  >
                    {tab.previewFollow ? "Follow" : tab.previewPaired ? "Paired" : "Pinned"}
                  </button>
                  {#if tab.previewTargetClosed}
                    <span class="badge badge-deleted">Target closed</span>
                  {/if}
                {/if}
                {#if tab.externalState === "modified"}
                  <span class="badge badge-modified">Changed</span>
                {:else if tab.externalState === "deleted"}
                  <span class="badge badge-deleted">Deleted</span>
                {/if}
                <button
                  class="tab-icon"
                  onpointerdown={(e) => e.stopPropagation()}
                  onmousedown={(e) => handleMoveMouseDown(e, tab.id)}
                  onclick={() => moveTabToOtherPane(tab.id)}
                  title="Move to right pane"
                >
                  ⇄
                </button>
                <button
                  class="tab-icon"
                  onclick={() => requestCloseTab("left", tab.id)}
                  title="Close tab"
                >
                  ×
                </button>
              </div>
            {/each}
          </div>
          <div class="tab-actions">
            <button onclick={() => void openNewTab("left", "Untitled", null, "")} title="New tab">
              +
            </button>
            <button onclick={() => void handleOpenFile("left")} title="Open file">Open</button>
          </div>
        </div>
        {#if activePane === "left" && leftActiveTab && leftActiveTab.externalState === "modified" && !leftActiveTab.keepExternalOverride}
          <div class="external-banner" role="alert">
            <span>This file was modified externally. Auto-reload is disabled.</span>
            <div class="banner-actions">
              <button
                onmousedown={(e) => e.preventDefault()}
                onclick={() => void reloadExternalDocument(leftActiveTab.docId)}
              >
                Reload
              </button>
              <button
                onmousedown={(e) => e.preventDefault()}
                onclick={() => keepExternalDocument(leftActiveTab.docId)}
              >
                Keep current (confirm on save)
              </button>
            </div>
          </div>
        {/if}
        {#if leftDiagBanner}
          <div
            class={["settings-diag-banner", leftDiagBanner.errs.length > 0 && "has-error"]}
            role="status"
          >
            <div class="diag-primary">
              <span class="diag-scope">[{leftDiagBanner.fileKey}]</span>
              {#if leftDiagBanner.errs.length > 0}
                <span>{leftDiagBanner.errs.length} error{leftDiagBanner.errs.length === 1 ? "" : "s"}: {formatDiagnostic(leftDiagBanner.errs[0])}</span>
              {:else if leftDiagBanner.warns.length > 0}
                <span>{leftDiagBanner.warns.length} warning{leftDiagBanner.warns.length === 1 ? "" : "s"}: {formatDiagnostic(leftDiagBanner.warns[0])}</span>
              {:else}
                <span class="diag-ok">No errors or warnings in this file</span>
              {/if}
            </div>
            {#if leftDiagBanner.otherSummary}
              <span class="diag-other">Other files: {leftDiagBanner.otherSummary}</span>
            {/if}
          </div>
        {/if}
        {#if activePane === "left" && transientBanner?.pane === "left"}
          <div class="transient-banner" role="status">
            <span>{transientBanner.message}</span>
          </div>
        {/if}
        <div class="editor-host" bind:this={leftHost}>
          {#if !activeTabId.left}
            <div class="empty-pane">
              <button onclick={() => void handleOpenFile("left")}>Open File…</button>
            </div>
          {:else if leftActiveTab?.isPreview && leftPreviewState}
            {#if isHtmlFile(leftPreviewState.targetPath, leftPreviewState.targetTitle ?? "")}
              <HtmlPreviewPane
                source={leftPreviewState.markdown}
                targetPath={leftPreviewState.targetPath}
                targetTitle={leftPreviewState.targetTitle}
                targetClosed={leftPreviewState.targetClosed}
                follow={Boolean(leftActiveTab.previewFollow)}
                paired={Boolean(leftActiveTab.previewPaired && !leftActiveTab.previewFollow)}
                bytes={leftPreviewState.bytes}
                {connected}
                onToggleFollow={() => togglePreviewFollow(leftActiveTab.id)}
              />
            {:else}
              <MarkdownPreviewPane
                markdown={leftPreviewState.markdown}
                targetPath={leftPreviewTargetPath}
                targetTitle={leftPreviewTargetTitle}
                targetInstanceId={leftPreviewState.targetInstanceId}
                targetClosed={Boolean(leftActiveTab.previewTargetClosed)}
                follow={Boolean(leftActiveTab.previewFollow)}
                paired={Boolean(leftActiveTab.previewPaired && !leftActiveTab.previewFollow)}
                bytes={leftPreviewState.bytes}
                editorLine={leftPreviewEditorLine}
                {workspaceRoot}
                {connected}
                onToggleFollow={() => togglePreviewFollow(leftActiveTab.id)}
                onOpenRelativeLink={(absPath) => void openFileByPath(absPath, "right")}
                onJumpToLine={(line) => jumpEditorToLine(leftActiveTab, line)}
              />
            {/if}
          {:else if leftActiveTab?.isBinary}
            <div class="binary-pane">
              <p>Binary file — not opened in the editor (D19)</p>
              <p class="binary-meta">{leftActiveTab.path}（{(leftActiveTab.binaryBytes ?? 0).toLocaleString()} B）</p>
              <button onclick={() => leftActiveTab?.path && void window.dosfolio?.openExternalPath(leftActiveTab.path)}>
                Open externally
              </button>
            </div>
          {/if}
        </div>
      </div>

      <!-- Draggable Splitter -->
      <div
        class="splitter"
        role="separator"
        aria-orientation="vertical"
        tabindex="-1"
        onpointerdown={startSplitDrag}
      ></div>

      <!-- Right Pane -->
      <div
        class={["pane", activePane === "right" && "focused-pane"]}
        style="flex: 1;"
        role="region"
        aria-label="Right pane"
        onpointerdown={() => (activePane = "right")}
      >
        <div class="tab-bar">
          <div class="tabs">
            {#each tabs.filter((t) => t.pane === "right") as tab (tab.id)}
              <div
                class={["tab", activeTabId.right === tab.id && "active"]}
                oncontextmenu={(e) => {
                  e.preventDefault();
                  e.stopPropagation();
                  contextMenu = { tabId: tab.id, x: e.clientX, y: e.clientY };
                }}
                role="presentation"
              >
                {#if tab.locked}
                  <button
                    class="tab-icon lock-icon"
                    onclick={() => toggleTabLock(tab.id)}
                    title="Unlock tab"
                  >
                    🔒
                  </button>
                {/if}
                <button
                  class="tab-title"
                  onclick={() => selectTab("right", tab.id)}
                  title={tab.isPreview ? (tab.previewTargetPath ?? tab.previewTargetTitle ?? tab.title) : (tab.path ?? tab.title)}
                >
                  {#if tab.isPreview}Preview{#if !tab.previewFollow && tab.previewTargetTitle}: {tab.previewTargetTitle}{/if}{:else}{tab.title}{/if}
                </button>
                {#if tab.dirty}
                  <span class="badge badge-unsaved">Unsaved</span>
                {/if}
                {#if tab.isPreview}
                  <button
                    class={[
                      "badge",
                      tab.previewFollow
                        ? "badge-follow"
                        : tab.previewPaired
                          ? "badge-paired"
                          : "badge-pinned",
                    ]}
                    onclick={() => togglePreviewFollow(tab.id)}
                    title={tab.previewFollow
                      ? "Follow mode (click to pin)"
                      : tab.previewPaired
                        ? "Paired mode (click to switch to Follow)"
                        : "Pinned mode (click to switch to Follow)"}
                  >
                    {tab.previewFollow ? "Follow" : tab.previewPaired ? "Paired" : "Pinned"}
                  </button>
                  {#if tab.previewTargetClosed}
                    <span class="badge badge-deleted">Target closed</span>
                  {/if}
                {/if}
                {#if tab.externalState === "modified"}
                  <span class="badge badge-modified">Changed</span>
                {:else if tab.externalState === "deleted"}
                  <span class="badge badge-deleted">Deleted</span>
                {/if}
                <button
                  class="tab-icon"
                  onpointerdown={(e) => e.stopPropagation()}
                  onmousedown={(e) => handleMoveMouseDown(e, tab.id)}
                  onclick={() => moveTabToOtherPane(tab.id)}
                  title="Move to left pane"
                >
                  ⇄
                </button>
                <button
                  class="tab-icon"
                  onclick={() => requestCloseTab("right", tab.id)}
                  title="Close tab"
                >
                  ×
                </button>
              </div>
            {/each}
          </div>
          <div class="tab-actions">
            <button onclick={() => void openNewTab("right", "Untitled", null, "")} title="New tab">
              +
            </button>
            <button onclick={() => void handleOpenFile("right")} title="Open file">Open</button>
          </div>
        </div>
        {#if activePane === "right" && rightActiveTab && rightActiveTab.externalState === "modified" && !rightActiveTab.keepExternalOverride}
          <div class="external-banner" role="alert">
            <span>This file was modified externally. Auto-reload is disabled.</span>
            <div class="banner-actions">
              <button
                onmousedown={(e) => e.preventDefault()}
                onclick={() => void reloadExternalDocument(rightActiveTab.docId)}
              >
                Reload
              </button>
              <button
                onmousedown={(e) => e.preventDefault()}
                onclick={() => keepExternalDocument(rightActiveTab.docId)}
              >
                Keep current (confirm on save)
              </button>
            </div>
          </div>
        {/if}
        {#if rightDiagBanner}
          <div
            class={["settings-diag-banner", rightDiagBanner.errs.length > 0 && "has-error"]}
            role="status"
          >
            <div class="diag-primary">
              <span class="diag-scope">[{rightDiagBanner.fileKey}]</span>
              {#if rightDiagBanner.errs.length > 0}
                <span>{rightDiagBanner.errs.length} error{rightDiagBanner.errs.length === 1 ? "" : "s"}: {formatDiagnostic(rightDiagBanner.errs[0])}</span>
              {:else if rightDiagBanner.warns.length > 0}
                <span>{rightDiagBanner.warns.length} warning{rightDiagBanner.warns.length === 1 ? "" : "s"}: {formatDiagnostic(rightDiagBanner.warns[0])}</span>
              {:else}
                <span class="diag-ok">No errors or warnings in this file</span>
              {/if}
            </div>
            {#if rightDiagBanner.otherSummary}
              <span class="diag-other">Other files: {rightDiagBanner.otherSummary}</span>
            {/if}
          </div>
        {/if}
        {#if activePane === "right" && transientBanner?.pane === "right"}
          <div class="transient-banner" role="status">
            <span>{transientBanner.message}</span>
          </div>
        {/if}
        <div class="editor-host" bind:this={rightHost}>
          {#if !activeTabId.right}
            <div class="empty-pane">
              <button onclick={() => void handleOpenFile("right")}>Open File…</button>
            </div>
          {:else if rightActiveTab?.isPreview && rightPreviewState}
            {#if isHtmlFile(rightPreviewState.targetPath, rightPreviewState.targetTitle ?? "")}
              <HtmlPreviewPane
                source={rightPreviewState.markdown}
                targetPath={rightPreviewState.targetPath}
                targetTitle={rightPreviewState.targetTitle}
                targetClosed={rightPreviewState.targetClosed}
                follow={Boolean(rightActiveTab.previewFollow)}
                paired={Boolean(rightActiveTab.previewPaired && !rightActiveTab.previewFollow)}
                bytes={rightPreviewState.bytes}
                {connected}
                onToggleFollow={() => togglePreviewFollow(rightActiveTab.id)}
              />
            {:else}
              <MarkdownPreviewPane
                markdown={rightPreviewState.markdown}
                targetPath={rightPreviewTargetPath}
                targetTitle={rightPreviewTargetTitle}
                targetInstanceId={rightPreviewState.targetInstanceId}
                targetClosed={Boolean(rightActiveTab.previewTargetClosed)}
                follow={Boolean(rightActiveTab.previewFollow)}
                paired={Boolean(rightActiveTab.previewPaired && !rightActiveTab.previewFollow)}
                bytes={rightPreviewState.bytes}
                editorLine={rightPreviewEditorLine}
                {workspaceRoot}
                {connected}
                onToggleFollow={() => togglePreviewFollow(rightActiveTab.id)}
                onOpenRelativeLink={(absPath) => void openFileByPath(absPath, "left")}
                onJumpToLine={(line) => jumpEditorToLine(rightActiveTab, line)}
              />
            {/if}
          {:else if rightActiveTab?.isBinary}
            <div class="binary-pane">
              <p>Binary file — not opened in the editor (D19)</p>
              <p class="binary-meta">{rightActiveTab.path}（{(rightActiveTab.binaryBytes ?? 0).toLocaleString()} B）</p>
              <button onclick={() => rightActiveTab?.path && void window.dosfolio?.openExternalPath(rightActiveTab.path)}>
                Open externally
              </button>
            </div>
          {/if}
        </div>
      </div>
    </section>
  </div>

  <footer class={["status-bar", !connected && "disconnected"]}>
    <div class="status-left">
      <span class={["dot", connected && "on"]}></span>
      <span>
        {#if connected}
          Sidecar: connected{#if coreVersion} (core v{coreVersion}){/if}
        {:else}
          Sidecar: disconnected{#if statusDetail} ({statusDetail}){/if}
        {/if}
      </span>
      <span class="sep">|</span>
      <span title={activeTab?.path ?? ""}>{activeTab ? activeTab.title : "No file"}</span>
      <span class="sep">|</span>
      <span>
        {#if activeDoc}
          {activeDoc.encoding}{activeDoc.bom ? " BOM" : ""} / {activeDoc.eol}{activeDoc.mixedEol ? " (mixed)" : ""}{activeDoc.isSymlink ? " / symlink" : ""}
        {:else if activeTab?.isBinary}
          BINARY
        {:else}
          -
        {/if}
      </span>
      <span class="sep">|</span>
      <span>Ln {cursorPos.line}, Col {cursorPos.col}</span>
      {#if activeTab && !activeTab.isBinary}
        <button class="mini-btn" onclick={() => toggleTabLock(activeTab.id)}>
          {activeTab.locked ? "Unlock" : "Lock"}
        </button>
      {/if}
      {#if activeTab && !activeTab.isBinary && activeTab.path}
        <button class="mini-btn" onclick={() => void saveActiveTab()} title="Save (Ctrl+S / Cmd+S)">
          Save
        </button>
      {/if}
      {#if settingsErrors.length > 0 || settingsWarnings.length > 0}
        <span class="sep">|</span>
        <span
          class={["badge", settingsErrors.length > 0 ? "badge-deleted" : "badge-modified"]}
          title={[...settingsErrors, ...settingsWarnings].map(formatDiagnostic).join("\n")}
        >
          {#if settingsErrors.length > 0 && settingsWarnings.length > 0}
            Settings: {settingsErrors.length} error{settingsErrors.length === 1 ? "" : "s"} / {settingsWarnings.length} warning{settingsWarnings.length === 1 ? "" : "s"}
          {:else if settingsErrors.length > 0}
            Settings: {settingsErrors.length} error{settingsErrors.length === 1 ? "" : "s"}
          {:else}
            Settings: {settingsWarnings.length} warning{settingsWarnings.length === 1 ? "" : "s"}
          {/if}
        </span>
      {/if}
      {#if moveInfo}
        <span class="sep">|</span>
        <span class="move-info">{moveInfo}</span>
      {/if}
      {#if errorMessage}
        <span class="sep">|</span>
        <span class="error-text">{errorMessage}</span>
      {/if}
    </div>
    <div class="status-right">
      <button
        class="harness-toggle"
        onclick={() => executeCommand("preview.toggle")}
        title="Toggle / focus Preview (Ctrl+Shift+V / Cmd+Shift+V)"
      >
        Preview
      </button>
      <button class="harness-toggle" onclick={onOpenHarness}>Perf Harness</button>
    </div>
  </footer>
</div>

<QuickOpenModal
  open={quickOpenVisible}
  {workspaceRoot}
  {indexing}
  {indexedCount}
  onSelect={(p) => void openFileByPath(p, activePane)}
  onClose={() => (quickOpenVisible = false)}
/>

<UnsavedCloseModal
  open={pendingClose !== null}
  title={pendingClose?.title ?? ""}
  hasPath={pendingClose?.hasPath ?? false}
  saving={closingSaveBusy}
  onSave={() => void confirmSavePendingClose()}
  onDiscard={confirmDiscardPendingClose}
  onCancel={cancelPendingClose}
/>

{#if contextMenu && ctxTab}
  <div
    class="context-menu"
    style="left: {contextMenu.x}px; top: {contextMenu.y}px;"
    role="menu"
  >
    {#if !ctxTab.isPreview && !ctxTab.isBinary}
      <button
        role="menuitem"
        onclick={() => {
          toggleTabLock(ctxTab.id);
          contextMenu = null;
        }}
      >
        {ctxTab.locked ? "Unlock tab" : "Lock tab"}
      </button>
      <button
        role="menuitem"
        onclick={() => {
          void openTabLockedInOtherPane(ctxTab.id);
          contextMenu = null;
        }}
      >
        Open locked in opposite pane
      </button>
      {#if isPreviewableFile(ctxTab.path, ctxTab.title)}
        <button
          role="menuitem"
          onclick={() => {
            void pairTab(ctxTab.id);
            contextMenu = null;
          }}
        >
          Pair with preview in opposite pane
        </button>
      {/if}
    {:else if ctxTab.isPreview}
      {#if ctxTab.previewPaired && !ctxTab.previewFollow}
        <button
          role="menuitem"
          onclick={() => {
            unpairPreviewTab(ctxTab.id);
            contextMenu = null;
          }}
        >
          Unpair preview (keep Pinned)
        </button>
      {/if}
      <button
        role="menuitem"
        onclick={() => {
          togglePreviewFollow(ctxTab.id);
          contextMenu = null;
        }}
      >
        {ctxTab.previewFollow ? "Pin preview" : "Switch to Follow"}
      </button>
    {/if}
  </div>
{/if}

<style>
  .product-shell {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
    background: var(--df-color-background);
    color: var(--df-color-main_text);
  }

  .product-shell.dragging {
    user-select: none;
    cursor: col-resize;
  }

  .main-area {
    flex: 1;
    min-height: 0;
    display: flex;
  }

  .sidebar {
    width: 210px;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    background: var(--df-color-surface);
    border-right: 1px solid var(--df-color-border);
  }

  .sidebar-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 5px 8px;
    font-size: 11px;
    letter-spacing: 0.06em;
    color: var(--df-color-sub_text);
    border-bottom: 1px solid var(--df-border-subtle);
  }

  .sidebar-header-actions {
    display: flex;
    gap: 4px;
  }

  .mini-btn {
    font-size: 10px;
    padding: 1px 6px;
    cursor: pointer;
    letter-spacing: 0;
    background: var(--df-color-surface_raised);
    color: var(--df-color-main_text);
    border: 1px solid var(--df-color-border);
    border-radius: 3px;
  }

  .mini-btn:hover {
    border-color: var(--df-color-focus_border);
  }

  .sidebar-actions {
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    border-bottom: 1px solid var(--df-border-subtle);
  }

  .workspace-meta {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 6px;
    padding: 4px 8px;
    font-size: 11px;
    border-bottom: 1px solid var(--df-border-subtle);
    background: var(--df-hover);
  }

  .ws-name {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ws-stat {
    opacity: 0.7;
    flex-shrink: 0;
    font-size: 10px;
  }

  .tree-scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 4px 0;
  }

  .open-btn {
    padding: 4px 8px;
    font-size: 12px;
    cursor: pointer;
    background: var(--df-color-surface_raised);
    color: var(--df-color-main_text);
    border: 1px solid var(--df-color-border);
    border-radius: 3px;
  }

  .open-btn:hover {
    border-color: var(--df-color-focus_border);
  }

  .placeholder {
    margin: 10px;
    font-size: 12px;
    color: var(--df-color-sub_text_2);
    line-height: 1.5;
  }

  .workspace {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
  }

  .pane {
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--df-color-background);
  }

  .tab-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    border-bottom: 1px solid var(--df-color-border);
    background: var(--df-color-surface);
    min-height: 30px;
  }

  .tabs {
    display: flex;
    overflow-x: auto;
    flex: 1;
    min-width: 0;
  }

  .tab {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 2px 4px 2px 8px;
    border-right: 1px solid var(--df-border-subtle);
    color: var(--df-color-sub_text);
    white-space: nowrap;
  }

  .tab.active {
    color: var(--df-color-main_text);
    background: var(--df-color-background);
    border-bottom: 2px solid var(--df-color-accent);
  }

  .tab button {
    border: 0;
    background: transparent;
    color: inherit;
    cursor: pointer;
    font-size: 12px;
    padding: 2px 4px;
  }

  .tab-icon {
    opacity: 0.7;
  }

  .tab-icon:hover {
    opacity: 1;
  }

  .tab-actions {
    display: flex;
    gap: 2px;
    padding: 0 4px;
    flex-shrink: 0;
  }

  .tab-actions button {
    font-size: 11px;
    padding: 2px 6px;
    cursor: pointer;
  }

  .editor-host {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }

  .editor-host :global(.cm-editor) {
    position: absolute;
    inset: 0;
    height: 100%;
  }

  .editor-host :global(.cm-editor.cm-tab-hidden) {
    display: none !important;
  }

  .empty-pane {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 100%;
    opacity: 0.7;
  }

  .binary-pane {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 100%;
    padding: 16px;
    text-align: center;
  }

  .binary-meta {
    margin: 0;
    font-size: 12px;
    opacity: 0.75;
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  }

  .lock-icon {
    font-size: 11px;
    padding: 0 2px;
  }

  .badge {
    font-size: 10px;
    padding: 1px 5px;
    border-radius: 3px;
    margin-left: 2px;
    font-weight: 600;
  }

  .badge-unsaved {
    background: var(--df-warning-soft);
    color: var(--df-status-warning);
  }

  .badge-modified {
    background: var(--df-warning-soft);
    color: var(--df-status-warning);
  }

  .badge-deleted {
    background: var(--df-error-soft);
    color: var(--df-status-error);
  }

  .badge-follow {
    background: var(--df-accent-soft) !important;
    color: var(--df-color-accent) !important;
    border: 1px solid var(--df-color-accent) !important;
    cursor: pointer;
    font-size: 10px !important;
    padding: 0 5px !important;
  }

  .badge-pinned {
    background: var(--df-warning-soft) !important;
    color: var(--df-status-warning) !important;
    border: 1px solid var(--df-status-warning) !important;
    cursor: pointer;
    font-size: 10px !important;
    padding: 0 5px !important;
  }

  .badge-paired {
    background: var(--df-success-soft) !important;
    color: var(--df-status-success) !important;
    border: 1px solid var(--df-status-success) !important;
    cursor: pointer;
    font-size: 10px !important;
    padding: 0 5px !important;
  }

  .external-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 12px;
    font-size: 12px;
    background: var(--df-warning-soft);
    border-bottom: 1px solid var(--df-status-warning);
  }

  .settings-diag-banner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 4px 10px;
    padding: 4px 12px;
    font-size: 11px;
    background: var(--df-warning-soft);
    border-bottom: 1px solid var(--df-status-warning);
    color: var(--df-color-main_text);
  }

  .settings-diag-banner.has-error {
    background: var(--df-error-soft);
    border-bottom-color: var(--df-status-error);
  }

  .diag-primary {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .diag-scope {
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-weight: 600;
  }

  .diag-ok {
    color: var(--df-color-sub_text);
  }

  .diag-other {
    font-size: 10px;
    color: var(--df-color-sub_text);
    white-space: nowrap;
  }

  .transient-banner {
    display: flex;
    align-items: center;
    padding: 5px 12px;
    font-size: 12px;
    background: var(--df-warning-soft);
    border-bottom: 1px solid var(--df-status-warning);
    pointer-events: none;
  }

  .banner-actions {
    display: flex;
    gap: 6px;
    flex-shrink: 0;
  }

  .banner-actions button {
    font-size: 11px;
    padding: 2px 8px;
    cursor: pointer;
    background: var(--df-color-surface_raised);
    color: var(--df-color-main_text);
    border: 1px solid var(--df-color-border);
    border-radius: 3px;
  }

  .context-menu {
    position: fixed;
    z-index: 1200;
    display: flex;
    flex-direction: column;
    min-width: 190px;
    background: var(--df-color-surface_raised);
    color: var(--df-color-main_text);
    border: 1px solid var(--df-color-border);
    border-radius: 4px;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.35);
    padding: 4px 0;
  }

  .context-menu button {
    border: 0;
    background: transparent;
    color: inherit;
    text-align: left;
    font-size: 12px;
    padding: 6px 12px;
    cursor: pointer;
  }

  .context-menu button:hover {
    background: var(--df-accent-soft);
  }

  .splitter {
    width: 5px;
    flex-shrink: 0;
    cursor: col-resize;
    background: var(--df-color-surface);
    border-left: 1px solid var(--df-border-subtle);
    border-right: 1px solid var(--df-border-subtle);
  }

  .splitter:hover {
    background: var(--df-accent-soft);
  }

  .status-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 3px 10px;
    font-size: 12px;
    background: var(--df-color-surface);
    color: var(--df-color-main_text);
    border-top: 1px solid var(--df-color-border);
  }

  .status-left {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
  }

  .status-right {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .status-bar.disconnected {
    color: var(--df-status-error);
  }

  .sep {
    color: var(--df-color-sub_text_2);
  }

  .move-info {
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: 11px;
    color: var(--df-color-sub_text);
  }

  .error-text {
    color: var(--df-status-error);
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--df-status-error);
    flex-shrink: 0;
  }

  .dot.on {
    background: var(--df-status-success);
  }

  .harness-toggle {
    font-size: 11px;
    padding: 2px 8px;
    cursor: pointer;
    flex-shrink: 0;
    background: var(--df-color-surface_raised);
    color: var(--df-color-main_text);
    border: 1px solid var(--df-color-border);
    border-radius: 3px;
  }
</style>
