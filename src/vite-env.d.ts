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

interface ReadFileResult {
  path: string;
  content: string;
  bytes: number;
}

interface RenderMarkdownResult {
  html: string;
  convertMs: number;
}

interface DosFolioBridge {
  getSidecarStatus: () => Promise<SidecarStatus>;
  pingSidecar: () => Promise<string>;
  openFileDialog: () => Promise<string | null>;
  readFile: (filePath: string) => Promise<ReadFileResult>;
  renderMarkdown: (markdown: string) => Promise<RenderMarkdownResult>;
  onSidecarStatus: (callback: (status: SidecarStatus) => void) => () => void;
  getSpikeFile?: () => Promise<SpikeFile | null>;
  markEditorReady?: () => Promise<unknown>;
}

interface Window {
  dosfolio?: DosFolioBridge;
}
