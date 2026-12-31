/// <reference types="vite/client" />

interface SidecarStatus {
  connected: boolean;
  version: string | null;
  protocolVersion: number | null;
  detail: string | null;
}

// [Step 0.2 spike]
interface SpikeFile {
  path: string;
  content: string;
  bytes: number;
  error?: string;
}

interface DirEntryInfo {
  name: string;
  path: string;
  isDir: boolean;
}

interface SearchIndexResult {
  fileCount: number;
  totalBytes: number;
  scanMs: number;
}

interface FuzzyHit {
  path: string;
  score: number;
}

interface SearchFuzzyResult {
  hits: FuzzyHit[];
  queryMs: number;
}

interface ReadFileResult {
  path: string;
  resolvedPath: string;
  kind: "text" | "binary";
  content: string;
  bytes: number;
  encoding: string;
  bom: boolean;
  encodingAmbiguous: boolean;
  eol: string;
  mixedEol: boolean;
  trailingNewline: boolean;
  isSymlink: boolean;
  hardlinkCount: number;
  plainTextMode: boolean;
  longLineNoHighlight: boolean;
  previewAutoUpdate: boolean;
}

interface SaveFileParams {
  path: string;
  content: string;
  encoding: string;
  bom: boolean;
  eol: string;
  forceHardlink?: boolean;
}

interface SaveFileResult {
  saved: boolean;
  requiresHardlinkConfirm: boolean;
  hardlinkCount: number;
  path: string;
  resolvedPath: string;
  bytes: number;
  encoding: string;
  eol: string;
}

interface RenderMarkdownResult {
  html: string;
  convertMs: number;
}

interface DosFolioBridge {
  getSidecarStatus: () => Promise<SidecarStatus>;
  pingSidecar: () => Promise<string>;
  openFileDialog: () => Promise<string | null>;
  openFolderDialog: () => Promise<string | null>;
  listDir: (dirPath: string) => Promise<{ entries: DirEntryInfo[] }>;
  searchIndex: (rootPath: string) => Promise<SearchIndexResult>;
  searchFuzzy: (query: string, limit?: number) => Promise<SearchFuzzyResult>;
  readFile: (filePath: string) => Promise<ReadFileResult>;
  saveFile: (params: SaveFileParams) => Promise<SaveFileResult>;
  openExternalPath: (filePath: string) => Promise<string>;
  renderMarkdown: (markdown: string) => Promise<RenderMarkdownResult>;
  onSidecarStatus: (callback: (status: SidecarStatus) => void) => () => void;
  getSpikeFile?: () => Promise<SpikeFile | null>;
  markEditorReady?: () => Promise<unknown>;
}

interface Window {
  dosfolio?: DosFolioBridge;
}
