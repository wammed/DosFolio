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

export function createUntitledDocument(title: string, content: string): DocumentRecord {
  const id = `untitled-${untitledSeq++}`;
  const doc: DocumentRecord = {
    id,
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

export function markDocumentSaved(docId: string, savedVersion: number, hardlinkCount: number) {
  const doc = documents.get(docId);
  if (!doc) return;
  doc.savedVersion = savedVersion;
  doc.hardlinkCount = hardlinkCount;
}
