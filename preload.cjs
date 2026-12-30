const { contextBridge, ipcRenderer } = require("electron");

contextBridge.exposeInMainWorld("dosfolio", {
  getSidecarStatus: () => ipcRenderer.invoke("sidecar:get-status"),
  pingSidecar: () => ipcRenderer.invoke("sidecar:ping"),
  onSidecarStatus: (callback) => {
    const listener = (_event, status) => callback(status);
    ipcRenderer.on("sidecar:status", listener);
    return () => ipcRenderer.removeListener("sidecar:status", listener);
  },
});
