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
  mtimeMs: number;
  inode: number | null;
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
  mtimeMs: number;
  inode: number | null;
}

interface WatchedFileInput {
  docId: string;
  path: string;
  resolvedPath: string;
  mtimeMs: number;
  bytes: number;
  inode: number | null;
}

interface FileWatchEvent {
  docId: string;
  status: "modified" | "deleted" | "renamed";
  newPath: string | null;
  mtimeMs: number;
  bytes: number;
  inode: number | null;
}

interface RenderMarkdownResult {
  html: string;
  convertMs: number;
}

interface RenderHtmlResult {
  html: string;
  convertMs: number;
}

interface RecoveryEntry {
  docId: string;
  path: string | null;
  content: string;
  diskMtimeMs: number | null;
  diskBytes: number | null;
  diskInode: number | null;
  updatedAtMs: number;
}

interface SessionTabData {
  docId: string;
  title: string;
  path: string | null;
  pane: "left" | "right";
  locked: boolean;
  cursorFrom: number;
  cursorTo: number;
  scrollTop: number;
  isBinary: boolean;
  isPreview?: boolean;
  previewFollow?: boolean;
  previewPaired?: boolean;
  previewTargetDocId?: string | null;
  previewTargetPath?: string | null;
  previewTargetTitle?: string | null;
}

interface SessionData {
  version: number;
  workspaceRoot: string | null;
  activePane: "left" | "right";
  leftRatio: number;
  activeLeftIndex: number | null;
  activeRightIndex: number | null;
  windowBounds?: { x: number; y: number; width: number; height: number } | null;
  tabs: SessionTabData[];
}

interface SettingFieldSchema {
  key: string;
  valueType: "integer" | "boolean" | "string" | "enum";
  min: number | null;
  max: number | null;
  enumValues: string[] | null;
  defaultValue: unknown;
  description: string;
  workspaceOverridable: boolean;
}

interface SettingsValues {
  tabSize: number;
  insertSpaces: boolean;
  wordWrap: boolean;
  fontFamily: string;
  fontSize: number;
  themeName: string;
  defaultEol: "LF" | "CRLF" | "CR";
  defaultEncoding: string;
}

interface SettingsDiagnostic {
  file: string;
  line: number | null;
  column: number | null;
  kind: string;
  message: string;
}

interface ConfigFilePaths {
  config: string;
  keybindings: string;
  themes: string;
  snippets: string;
}

interface EditorConfigProps {
  indentStyle: string | null;
  indentSize: number | null;
  tabWidth: number | null;
  endOfLine: string | null;
  charset: string | null;
  trimTrailingWhitespace: boolean | null;
  insertFinalNewline: boolean | null;
  matchedFiles: string[];
}

interface ResolvedTheme {
  id: string;
  name: string;
  category: string;
  mode: "dark" | "light";
  source: "preset" | "user";
  colors: Record<string, string>;
  syntax: Record<string, string>;
  status: Record<string, string>;
}

interface ThemeSummary {
  id: string;
  selector: string;
  name: string;
  category: string;
  mode: "dark" | "light";
  source: "preset" | "user";
}

interface LoadSettingsResult {
  ok: boolean;
  configDir: string;
  paths: ConfigFilePaths;
  schema: SettingFieldSchema[];
  global: SettingsValues;
  effective: SettingsValues;
  sources: Record<string, string>;
  keybindings: Record<string, string>;
  snippetsCount: number;
  editorconfig: EditorConfigProps;
  theme: ResolvedTheme;
  themeValid: boolean;
  availableThemes: ThemeSummary[];
  errors: SettingsDiagnostic[];
  warnings: SettingsDiagnostic[];
  watchFingerprint: string;
}

interface LocalImageResult {
  dataUrl: string;
  mime: string;
  bytes: number;
  resolvedPath: string;
}

interface RemoteImageCheckResult {
  allowed: boolean;
  reason: string;
  origin: string;
  host: string;
  isPrivate: boolean;
  isPublicSuffix: boolean;
  canIncludeSubdomains: boolean;
  subdomainBlockedReason: string | null;
  originListed: boolean;
}

interface RemoteImageFetchResult {
  ok: boolean;
  dataUrl?: string;
  mime?: string;
  bytes?: number;
  finalOrigin?: string;
  reason?: string;
  message?: string;
  origin?: string;
  host?: string;
  isPrivate?: boolean;
  canIncludeSubdomains?: boolean;
  subdomainBlockedReason?: string | null;
  originListed?: boolean;
  redirectUrl?: string | null;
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
  checkFileChanges: (
    files: WatchedFileInput[],
    workspaceRoot?: string | null,
  ) => Promise<{ events: FileWatchEvent[] }>;
  writeRecovery: (params: {
    docId: string;
    path: string | null;
    content: string;
    diskMtimeMs?: number | null;
    diskBytes?: number | null;
    diskInode?: number | null;
  }) => Promise<{ path?: string; skipped?: boolean }>;
  removeRecovery: (docId: string) => Promise<{ removed?: boolean; skipped?: boolean }>;
  listRecovery: () => Promise<{ entries: RecoveryEntry[] }>;
  loadSession: () => Promise<{ session: SessionData | null }>;
  saveSession: (sessionData: SessionData) => Promise<{ path?: string; skipped?: boolean }>;
  ensureDefaultConfig: () => Promise<{ configDir: string; paths: ConfigFilePaths }>;
  loadSettings: (params?: {
    workspaceRoot?: string | null;
    activeFilePath?: string | null;
  }) => Promise<LoadSettingsResult>;
  checkSettingsChanges: (params?: {
    workspaceRoot?: string | null;
    activeFilePath?: string | null;
    previousFingerprint?: string;
  }) => Promise<{ changed: boolean; fingerprint: string }>;
  onPrepareQuit?: (callback: () => void) => () => void;
  notifyQuitReady?: () => void;
  openExternalPath: (filePath: string) => Promise<string>;
  openExternalUrl: (rawUrl: string) => Promise<void>;
  readLocalImage: (params: {
    path: string;
    docPath?: string | null;
    workspaceRoot?: string | null;
    sessionAllowedDirs?: string[];
  }) => Promise<LocalImageResult>;
  checkRemoteImage: (params: {
    url: string;
    sessionAllowedOrigins?: string[];
    sessionAllowPrivateOrigins?: string[];
  }) => Promise<RemoteImageCheckResult>;
  allowRemoteImage: (params: {
    url: string;
    includeSubdomains?: boolean;
    allowPrivate?: boolean;
  }) => Promise<{ path: string; allowlist: unknown }>;
  allowLocalImageDir: (params: {
    dirPath: string;
    workspaceRoot?: string | null;
  }) => Promise<{ path: string; allowlist: unknown }>;
  getImageAllowlist: () => Promise<{ path: string; allowlist: unknown }>;
  fetchRemoteImage: (params: {
    url: string;
    sessionAllowedOrigins?: string[];
    sessionAllowPrivateOrigins?: string[];
  }) => Promise<RemoteImageFetchResult>;
  renderMarkdown: (markdown: string) => Promise<RenderMarkdownResult>;
  renderHtml: (source: string) => Promise<RenderHtmlResult>;
  onSidecarStatus: (callback: (status: SidecarStatus) => void) => () => void;
  getSpikeFile?: () => Promise<SpikeFile | null>;
  markEditorReady?: () => Promise<unknown>;
}

interface Window {
  dosfolio?: DosFolioBridge;
}
