const { contextBridge, ipcRenderer } = require("electron");

contextBridge.exposeInMainWorld("dosfolio", {
  getSidecarStatus: () => ipcRenderer.invoke("sidecar:get-status"),
  pingSidecar: () => ipcRenderer.invoke("sidecar:ping"),
  openFileDialog: () => ipcRenderer.invoke("dialog:open-file"),
  openFolderDialog: () => ipcRenderer.invoke("dialog:open-folder"),
  listDir: (dirPath) => ipcRenderer.invoke("sidecar:list-dir", dirPath),
  searchIndex: (rootPath) => ipcRenderer.invoke("sidecar:search-index", rootPath),
  searchFuzzy: (query, limit = 50) => ipcRenderer.invoke("sidecar:search-fuzzy", query, limit),
  readFile: (filePath) => ipcRenderer.invoke("sidecar:read-file", filePath),
  saveFile: (params) => ipcRenderer.invoke("sidecar:save-file", params),
  checkFileChanges: (files, workspaceRoot = null) =>
    ipcRenderer.invoke("sidecar:check-file-changes", files, workspaceRoot),
  writeRecovery: (params) => ipcRenderer.invoke("sidecar:write-recovery", params),
  removeRecovery: (docId) => ipcRenderer.invoke("sidecar:remove-recovery", docId),
  listRecovery: () => ipcRenderer.invoke("sidecar:list-recovery"),
  loadSession: () => ipcRenderer.invoke("sidecar:load-session"),
  saveSession: (sessionData) => ipcRenderer.invoke("sidecar:save-session", sessionData),
  ensureDefaultConfig: () => ipcRenderer.invoke("sidecar:ensure-default-config"),
  loadSettings: (params = {}) => ipcRenderer.invoke("sidecar:load-settings", params),
  checkSettingsChanges: (params = {}) => ipcRenderer.invoke("sidecar:check-settings-changes", params),
  onPrepareQuit: (callback) => {
    const listener = () => callback();
    ipcRenderer.on("app:prepare-quit", listener);
    return () => ipcRenderer.removeListener("app:prepare-quit", listener);
  },
  notifyQuitReady: () => ipcRenderer.send("app:quit-ready"),
  openExternalPath: (filePath) => ipcRenderer.invoke("shell:open-external-path", filePath),
  openExternalUrl: (rawUrl) => ipcRenderer.invoke("shell:open-external-url", rawUrl),
  readLocalImage: (params) => ipcRenderer.invoke("sidecar:read-local-image", params),
  checkRemoteImage: (params) => ipcRenderer.invoke("image:check-remote", params),
  allowRemoteImage: (params) => ipcRenderer.invoke("image:allow-remote", params),
  allowLocalImageDir: (params) => ipcRenderer.invoke("image:allow-local-dir", params),
  getImageAllowlist: () => ipcRenderer.invoke("image:get-allowlist"),
  fetchRemoteImage: (params) => ipcRenderer.invoke("image:fetch-remote", params),
  renderMarkdown: (markdown) => ipcRenderer.invoke("sidecar:render-markdown", markdown),
  renderHtml: (source) => ipcRenderer.invoke("sidecar:render-html", source),
  onSidecarStatus: (callback) => {
    const listener = (_event, status) => callback(status);
    ipcRenderer.on("sidecar:status", listener);
    return () => ipcRenderer.removeListener("sidecar:status", listener);
  },
  // [Step 0.2 spike] Dev-only initial file reader. Remove after Step 0.2.
  getSpikeFile: () => ipcRenderer.invoke("spike:get-initial-file"),
  // [Step 0.4 spike] Startup timing checkpoint.
  markEditorReady: () => ipcRenderer.invoke("perf:editor-ready"),
});
