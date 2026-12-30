/// <reference types="vite/client" />

interface SidecarStatus {
  connected: boolean;
  version: string | null;
  protocolVersion: number | null;
  detail: string | null;
}

interface DosFolioBridge {
  getSidecarStatus: () => Promise<SidecarStatus>;
  pingSidecar: () => Promise<string>;
  onSidecarStatus: (callback: (status: SidecarStatus) => void) => () => void;
}

interface Window {
  dosfolio?: DosFolioBridge;
}
