// Shared document model with cross-view sync and shared Undo/Redo history (D12 / D22).

import { Annotation, ChangeSet, Text } from "@codemirror/state";
import type { EditorView } from "codemirror";

export const syncAnnotation = Annotation.define<boolean>();

interface HistoryEntry {
  forward: ChangeSet;
  inverse: ChangeSet;
  prevVersion: number;
  nextVersion: number;
}

export interface DocumentRecord {
  id: string;
  title: string;
  path: string | null;
  resolvedPath: string | null;
  encoding: string;
  bom: boolean;
  eol: string;
  mixedEol: boolean;
  trailingNewline: boolean;
  isSymlink: boolean;
  hardlinkCount: number;
  bytes: number;
  mtimeMs: number;
  inode: number | null;
  externalState: "none" | "modified" | "deleted";
  keepExternalOverride: boolean;
  plainTextMode: boolean;
  longLineNoHighlight: boolean;
  previewAutoUpdate: boolean;
  content: string;
  version: number;
  savedVersion: number;
  undoStack: HistoryEntry[];
  redoStack: HistoryEntry[];
  views: Set<EditorView>;
}

const documents = new Map<string, DocumentRecord>();
let untitledSeq = 1;

function baseName(filePath: string): string {
  const parts = filePath.split(/[\\/]/);
  return parts[parts.length - 1] || filePath;
}

export function getDocument(docId: string): DocumentRecord | undefined {
  return documents.get(docId);
}

export function getOrCreateFileDocument(file: ReadFileResult): DocumentRecord {
  const existing = documents.get(file.resolvedPath);
  if (existing) {
    return existing;
  }
  const doc: DocumentRecord = {
    id: file.resolvedPath,
    title: baseName(file.path),
    path: file.path,
    resolvedPath: file.resolvedPath,
    encoding: file.encoding,
    bom: file.bom,
    eol: file.eol,
    mixedEol: file.mixedEol,
    trailingNewline: file.trailingNewline,
    isSymlink: file.isSymlink,
    hardlinkCount: file.hardlinkCount,
    bytes: file.bytes,
    mtimeMs: file.mtimeMs,
    inode: file.inode,
    externalState: "none",
    keepExternalOverride: false,
    plainTextMode: file.plainTextMode,
    longLineNoHighlight: file.longLineNoHighlight,
    previewAutoUpdate: file.previewAutoUpdate,
    content: file.content,
    version: 0,
    savedVersion: 0,
    undoStack: [],
    redoStack: [],
    views: new Set(),
  };
  documents.set(doc.id, doc);
  return doc;
}

export function createUntitledDocument(
  title: string,
  content: string,
  defaults?: { eol?: string; encoding?: string; bom?: boolean },
): DocumentRecord {
  const id = `untitled-${untitledSeq++}`;
  const doc: DocumentRecord = {
    id,
    title,
    path: null,
    resolvedPath: null,
    encoding: defaults?.encoding ?? "UTF-8",
    bom: defaults?.bom ?? false,
    eol: defaults?.eol ?? "LF",
    mixedEol: false,
    trailingNewline: content.endsWith("\n"),
    isSymlink: false,
    hardlinkCount: 1,
    bytes: content.length,
    mtimeMs: 0,
    inode: null,
    externalState: "none",
    keepExternalOverride: false,
    plainTextMode: false,
    longLineNoHighlight: false,
    previewAutoUpdate: true,
    content,
    version: 0,
    savedVersion: 0,
    undoStack: [],
    redoStack: [],
    views: new Set(),
  };
  documents.set(id, doc);
  return doc;
}

export function restoreUntitledDocument(
  docId: string,
  title: string,
  content: string,
  isDirty: boolean,
): DocumentRecord {
  const existing = documents.get(docId);
  if (existing) return existing;
  const m = /^untitled-(\d+)$/.exec(docId);
  if (m) {
    const num = Number(m[1]);
    if (Number.isFinite(num) && num >= untitledSeq) {
      untitledSeq = num + 1;
    }
  }
  const doc: DocumentRecord = {
    id: docId,
    title,
    path: null,
    resolvedPath: null,
    encoding: "UTF-8",
    bom: false,
    eol: "LF",
    mixedEol: false,
    trailingNewline: content.endsWith("\n"),
    isSymlink: false,
    hardlinkCount: 1,
    bytes: content.length,
    mtimeMs: 0,
    inode: null,
    externalState: "none",
    keepExternalOverride: false,
    plainTextMode: false,
    longLineNoHighlight: false,
    previewAutoUpdate: true,
    content,
    version: isDirty ? 1 : 0,
    savedVersion: 0,
    undoStack: [],
    redoStack: [],
    views: new Set(),
  };
  documents.set(docId, doc);
  return doc;
}

export function restoreFileDocument(
  file: ReadFileResult,
  recovery?: RecoveryEntry,
): DocumentRecord {
  const existing = documents.get(file.resolvedPath);
  if (existing) return existing;
  const hasRecovery = Boolean(recovery);
  const content = recovery ? recovery.content : file.content;
  const baselineMtime =
    recovery && typeof recovery.diskMtimeMs === "number" ? recovery.diskMtimeMs : file.mtimeMs;
  const baselineBytes =
    recovery && typeof recovery.diskBytes === "number" ? recovery.diskBytes : file.bytes;
  const baselineInode =
    recovery && recovery.diskInode !== undefined ? recovery.diskInode : file.inode;
  const changedWhileClosed =
    hasRecovery &&
    (baselineMtime !== file.mtimeMs ||
      baselineBytes !== file.bytes ||
      baselineInode !== file.inode);

  const doc: DocumentRecord = {
    id: file.resolvedPath,
    title: baseName(file.path),
    path: file.path,
    resolvedPath: file.resolvedPath,
    encoding: file.encoding,
    bom: file.bom,
    eol: file.eol,
    mixedEol: file.mixedEol,
    trailingNewline: file.trailingNewline,
    isSymlink: file.isSymlink,
    hardlinkCount: file.hardlinkCount,
    bytes: baselineBytes,
    mtimeMs: baselineMtime,
    inode: baselineInode,
    externalState: changedWhileClosed ? "modified" : "none",
    keepExternalOverride: false,
    plainTextMode: file.plainTextMode,
    longLineNoHighlight: file.longLineNoHighlight,
    previewAutoUpdate: file.previewAutoUpdate,
    content,
    version: hasRecovery ? 1 : 0,
    savedVersion: 0,
    undoStack: [],
    redoStack: [],
    views: new Set(),
  };
  documents.set(doc.id, doc);
  return doc;
}

export function attachView(docId: string, view: EditorView) {
  documents.get(docId)?.views.add(view);
}

export function detachView(docId: string, view: EditorView) {
  const doc = documents.get(docId);
  if (!doc) return;
  doc.views.delete(view);
  if (doc.views.size === 0) {
    documents.delete(docId);
  }
}

export function isDocumentDirty(docId: string): boolean {
  const doc = documents.get(docId);
  if (!doc) return false;
  return doc.version !== doc.savedVersion;
}

export function applyLocalChange(
  docId: string,
  sourceView: EditorView,
  prevText: Text,
  changes: ChangeSet,
  nextContent: string,
) {
  const doc = documents.get(docId);
  if (!doc || changes.empty) return;

  const prevVersion = doc.version;
  const nextVersion = prevVersion + 1;
  const inverse = changes.invert(prevText);

  doc.undoStack.push({ forward: changes, inverse, prevVersion, nextVersion });
  doc.redoStack.length = 0;
  doc.version = nextVersion;
  doc.content = nextContent;

  for (const view of doc.views) {
    if (view === sourceView) continue;
    view.dispatch({
      changes,
      annotations: syncAnnotation.of(true),
    });
  }
}

export function sharedUndo(docId: string): boolean {
  const doc = documents.get(docId);
  if (!doc || doc.undoStack.length === 0) return false;
  const entry = doc.undoStack.pop()!;
  doc.redoStack.push(entry);
  doc.version = entry.prevVersion;

  let latestContent: string | null = null;
  for (const view of doc.views) {
    view.dispatch({
      changes: entry.inverse,
      annotations: syncAnnotation.of(true),
      scrollIntoView: true,
    });
    if (latestContent === null) {
      latestContent = view.state.doc.toString();
    }
  }
  if (latestContent !== null) {
    doc.content = latestContent;
  }
  return true;
}

export function sharedRedo(docId: string): boolean {
  const doc = documents.get(docId);
  if (!doc || doc.redoStack.length === 0) return false;
  const entry = doc.redoStack.pop()!;
  doc.undoStack.push(entry);
  doc.version = entry.nextVersion;

  let latestContent: string | null = null;
  for (const view of doc.views) {
    view.dispatch({
      changes: entry.forward,
      annotations: syncAnnotation.of(true),
      scrollIntoView: true,
    });
    if (latestContent === null) {
      latestContent = view.state.doc.toString();
    }
  }
  if (latestContent !== null) {
    doc.content = latestContent;
  }
  return true;
}

export function markDocumentSaved(
  docId: string,
  savedVersion: number,
  hardlinkCount: number,
  bytes?: number,
  mtimeMs?: number,
  inode?: number | null,
) {
  const doc = documents.get(docId);
  if (!doc) return;
  doc.savedVersion = savedVersion;
  doc.hardlinkCount = hardlinkCount;
  if (bytes !== undefined) doc.bytes = bytes;
  if (mtimeMs !== undefined) doc.mtimeMs = mtimeMs;
  if (inode !== undefined) doc.inode = inode;
  doc.externalState = "none";
  doc.keepExternalOverride = false;
}

export function listWatchedDocuments(): WatchedFileInput[] {
  const list: WatchedFileInput[] = [];
  for (const doc of documents.values()) {
    if (!doc.path || !doc.resolvedPath) continue;
    list.push({
      docId: doc.id,
      path: doc.path,
      resolvedPath: doc.resolvedPath,
      mtimeMs: doc.mtimeMs,
      bytes: doc.bytes,
      inode: doc.inode,
    });
  }
  return list;
}

export function listDirtyDocuments(): DocumentRecord[] {
  const list: DocumentRecord[] = [];
  for (const doc of documents.values()) {
    if (doc.version !== doc.savedVersion) {
      list.push(doc);
    }
  }
  return list;
}

export function applyReloadedDocument(docId: string, file: ReadFileResult) {
  const doc = documents.get(docId);
  if (!doc) return;
  doc.path = file.path;
  doc.resolvedPath = file.resolvedPath;
  doc.title = baseName(file.path);
  doc.encoding = file.encoding;
  doc.bom = file.bom;
  doc.eol = file.eol;
  doc.mixedEol = file.mixedEol;
  doc.trailingNewline = file.trailingNewline;
  doc.isSymlink = file.isSymlink;
  doc.hardlinkCount = file.hardlinkCount;
  doc.bytes = file.bytes;
  doc.mtimeMs = file.mtimeMs;
  doc.inode = file.inode;
  doc.content = file.content;
  doc.externalState = "none";
  doc.keepExternalOverride = false;
  // External reload is a history boundary (D22).
  doc.undoStack.length = 0;
  doc.redoStack.length = 0;
  doc.version += 1;
  doc.savedVersion = doc.version;

  for (const view of doc.views) {
    view.dispatch({
      changes: { from: 0, to: view.state.doc.length, insert: file.content },
      annotations: syncAnnotation.of(true),
    });
  }
}

export function setDocumentExternalState(
  docId: string,
  state: "none" | "modified" | "deleted",
  keepOverride = false,
) {
  const doc = documents.get(docId);
  if (!doc) return;
  doc.externalState = state;
  doc.keepExternalOverride = keepOverride;
}

export function renameTrackedDocument(
  docId: string,
  newPath: string,
  mtimeMs: number,
  bytes: number,
  inode: number | null,
) {
  const doc = documents.get(docId);
  if (!doc) return;
  doc.path = newPath;
  doc.resolvedPath = newPath;
  doc.title = baseName(newPath);
  doc.mtimeMs = mtimeMs;
  doc.bytes = bytes;
  doc.inode = inode;
  doc.externalState = "none";
}
