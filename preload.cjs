const { contextBridge, ipcRenderer } = require("electron");

contextBridge.exposeInMainWorld("dosfolio", {
  getSidecarStatus: () => ipcRenderer.invoke("sidecar:get-status"),
  pingSidecar: () => ipcRenderer.invoke("sidecar:ping"),
  renderMarkdown: (markdown) => ipcRenderer.invoke("sidecar:render-markdown", markdown),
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
