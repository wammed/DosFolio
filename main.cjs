const { performance } = require("node:perf_hooks");
const processStartMs = performance.now();

const { app, BrowserWindow, dialog, ipcMain, screen, shell } = require("electron");
const { spawn } = require("node:child_process");
const fs = require("node:fs");
const http = require("node:http");
const https = require("node:https");
const path = require("node:path");
const readline = require("node:readline");

const PROTOCOL_VERSION = 1;

let mainWindow = null;
let sidecarProc = null;
let nextRpcId = 1;
const pending = new Map();
let isQuitting = false;
let sidecarSaveStoppedLogged = false;
let sidecarRecoveryStoppedLogged = false;
let quitFlushResolver = null;

let sidecarStatus = {
  connected: false,
  version: null,
  protocolVersion: null,
  detail: "Starting...",
};

// [Step 0.4 spike] Startup timing checkpoints (ms from main process start)
const startupMarks = {
  windowShownMs: null,
  sidecarReadyMs: null,
  editorReadyMs: null,
};

function logStartupSummary() {
  const fmt = (v) => (v === null ? "n/a" : `${v.toFixed(1)}ms`);
  console.log(
    `[perf:startup] windowShown=${fmt(startupMarks.windowShownMs)} sidecarReady=${fmt(startupMarks.sidecarReadyMs)} editorReady=${fmt(startupMarks.editorReadyMs)}`,
  );
}

function resolveSidecarBinary() {
  const exe = process.platform === "win32" ? "dosfolio-core.exe" : "dosfolio-core";
  const debugPath = path.join(__dirname, "target", "debug", exe);
  const releasePath = path.join(__dirname, "target", "release", exe);
  const preferRelease =
    process.env.DOSFOLIO_PREFER_RELEASE === "1" || process.argv.includes("--prefer-release");
  const candidates = preferRelease ? [releasePath, debugPath] : [debugPath, releasePath];
  for (const p of candidates) {
    if (fs.existsSync(p)) {
      return p;
    }
  }
  return null;
}

function broadcastStatus(next) {
  sidecarStatus = { ...sidecarStatus, ...next };
  if (mainWindow && !mainWindow.isDestroyed()) {
    mainWindow.webContents.send("sidecar:status", sidecarStatus);
  }
}

function rejectAllPending(reason) {
  for (const [id, entry] of pending.entries()) {
    entry.reject(new Error(reason));
    pending.delete(id);
  }
}

function rpcCall(method, params = {}) {
  return new Promise((resolve, reject) => {
    if (!sidecarProc || !sidecarProc.stdin || sidecarProc.stdin.destroyed) {
      reject(new Error("Sidecar is not running"));
      return;
    }
    const id = nextRpcId++;
    pending.set(id, { resolve, reject });
    const payload = JSON.stringify({
      jsonrpc: "2.0",
      id,
      method,
      params,
    });
    sidecarProc.stdin.write(`${payload}\n`, (err) => {
      if (err) {
        pending.delete(id);
        reject(err);
      }
    });
  });
}

function startSidecar() {
  const binPath = resolveSidecarBinary();
  if (!binPath) {
    broadcastStatus({
      connected: false,
      version: null,
      protocolVersion: null,
      detail: "dosfolio-core binary not found (run cargo build first)",
    });
    return;
  }

  let proc;
  try {
    proc = spawn(binPath, [], {
      stdio: ["pipe", "pipe", "pipe"],
    });
  } catch (err) {
    broadcastStatus({
      connected: false,
      version: null,
      protocolVersion: null,
      detail: `Failed to start: ${err.message}`,
    });
    return;
  }

  sidecarProc = proc;
  sidecarSaveStoppedLogged = false;
  sidecarRecoveryStoppedLogged = false;

  const markStreamClosed = (streamName, err) => {
    const isBrokenPipe = err && (err.code === "EPIPE" || err.code === "ERR_STREAM_DESTROYED");
    if (sidecarProc === proc) {
      sidecarProc = null;
    }
    rejectAllPending(`Sidecar ${streamName} error: ${err ? err.message : "closed"}`);
    if (!isQuitting && !isBrokenPipe) {
      broadcastStatus({
        connected: false,
        version: null,
        protocolVersion: null,
        detail: `I/O error (${streamName}): ${err.message}`,
      });
    } else if (!isQuitting) {
      broadcastStatus({
        connected: false,
        version: null,
        protocolVersion: null,
        detail: "Stopped (pipe closed)",
      });
    }
  };

  proc.stdin.on("error", (err) => markStreamClosed("stdin", err));
  proc.stdout.on("error", (err) => markStreamClosed("stdout", err));
  proc.stderr.on("error", (err) => {
    if (!isQuitting) {
      process.stderr.write(`[dosfolio-core] stderr error: ${err.message}\n`);
    }
  });

  const rl = readline.createInterface({ input: proc.stdout });
  rl.on("line", (line) => {
    if (!line.trim()) return;
    let msg;
    try {
      msg = JSON.parse(line);
    } catch {
      return;
    }
    if (msg.id === undefined || msg.id === null) {
      if (msg.method === "search_text_match" && mainWindow && !mainWindow.isDestroyed()) {
        mainWindow.webContents.send("sidecar:search-match", msg.params);
      }
      return;
    }
    const entry = pending.get(msg.id);
    if (!entry) return;
    pending.delete(msg.id);
    if (msg.error) {
      entry.reject(new Error(msg.error.message || "RPC error"));
    } else {
      entry.resolve(msg.result);
    }
  });

  proc.stderr.on("data", (chunk) => {
    process.stderr.write(`[dosfolio-core] ${chunk}`);
  });

  proc.on("error", (err) => {
    sidecarProc = null;
    rejectAllPending(`Sidecar error: ${err.message}`);
    broadcastStatus({
      connected: false,
      version: null,
      protocolVersion: null,
      detail: `Error: ${err.message}`,
    });
  });

  proc.on("exit", (code, signal) => {
    const wasCurrent = sidecarProc === proc;
    if (wasCurrent) {
      sidecarProc = null;
    }
    rejectAllPending(`Sidecar exited (code=${code}, signal=${signal})`);
    if (!isQuitting) {
      const reason = signal ? `signal ${signal}` : `code ${code}`;
      broadcastStatus({
        connected: false,
        version: null,
        protocolVersion: null,
        detail: `Stopped (${reason})`,
      });
    }
  });

  rpcCall("initialize", { protocolVersion: PROTOCOL_VERSION })
    .then((result) => {
      if (startupMarks.sidecarReadyMs === null) {
        startupMarks.sidecarReadyMs = performance.now() - processStartMs;
      }
      broadcastStatus({
        connected: true,
        version: result && result.version ? result.version : null,
        protocolVersion:
          result && typeof result.protocolVersion === "number"
            ? result.protocolVersion
            : null,
        detail: null,
      });
    })
    .catch((err) => {
      broadcastStatus({
        connected: false,
        version: null,
        protocolVersion: null,
        detail: `Initialization failed: ${err.message}`,
      });
    });
}

async function stopSidecar() {
  const proc = sidecarProc;
  if (!proc) return;
  try {
    await Promise.race([
      rpcCall("shutdown"),
      new Promise((resolve) => setTimeout(resolve, 1000)),
    ]);
  } catch {
    // 終了時のエラーは無視して強制終了にフォールバック
  }
  if (!proc.killed) {
    proc.kill();
  }
  sidecarProc = null;
}

// [Step 1.4] Session window bounds read/restore helpers (with off-screen fallback).
function getSessionFilePath() {
  const xdg = process.env.XDG_CONFIG_HOME;
  if (xdg && xdg.length > 0) {
    return path.join(xdg, "dosfolio", "session.json");
  }
  const home = process.env.HOME;
  if (home && home.length > 0) {
    return path.join(home, ".config", "dosfolio", "session.json");
  }
  return path.join(app.getPath("temp"), "dosfolio", "session.json");
}

function readInitialWindowBounds() {
  const fallback = { width: 960, height: 640 };
  try {
    const p = getSessionFilePath();
    if (!fs.existsSync(p)) return fallback;
    const raw = fs.readFileSync(p, "utf8");
    const parsed = JSON.parse(raw);
    const b = parsed && parsed.windowBounds;
    if (!b || typeof b.width !== "number" || typeof b.height !== "number") {
      return fallback;
    }
    const width = Math.max(480, Math.round(b.width));
    const height = Math.max(320, Math.round(b.height));
    if (typeof b.x !== "number" || typeof b.y !== "number") {
      return { width, height };
    }
    const x = Math.round(b.x);
    const y = Math.round(b.y);
    const displays = screen.getAllDisplays();
    const visible = displays.some((d) => {
      const wa = d.workArea;
      const overlapX = Math.min(x + width, wa.x + wa.width) - Math.max(x, wa.x);
      const overlapY = Math.min(y + height, wa.y + wa.height) - Math.max(y, wa.y);
      return overlapX >= 80 && overlapY >= 60;
    });
    return visible ? { x, y, width, height } : { width, height };
  } catch {
    return fallback;
  }
}

let lastWindowBounds = null;

function createWindow() {
  const initialBounds = readInitialWindowBounds();
  lastWindowBounds = {
    x: initialBounds.x ?? 0,
    y: initialBounds.y ?? 0,
    width: initialBounds.width,
    height: initialBounds.height,
  };
  const appIconPath = path.join(__dirname, "images", "dosfolio-icon.png");
  mainWindow = new BrowserWindow({
    title: "DosFolio",
    icon: fs.existsSync(appIconPath) ? appIconPath : undefined,
    ...initialBounds,
    webPreferences: {
      preload: path.join(__dirname, "preload.cjs"),
      contextIsolation: true,
      nodeIntegration: false,
    },
  });
  const captureBounds = () => {
    if (!mainWindow || mainWindow.isDestroyed()) return;
    if (mainWindow.isMinimized()) return;
    const b = mainWindow.getBounds();
    lastWindowBounds = { x: b.x, y: b.y, width: b.width, height: b.height };
  };
  captureBounds();
  mainWindow.on("resize", captureBounds);
  mainWindow.on("move", captureBounds);

  const devUrl = process.env.ELECTRON_DEV_URL;
  if (devUrl) {
    mainWindow.loadURL(devUrl);
  } else {
    mainWindow.loadFile(path.join(__dirname, "dist", "index.html"));
  }

  mainWindow.once("ready-to-show", () => {
    if (startupMarks.windowShownMs === null) {
      startupMarks.windowShownMs = performance.now() - processStartMs;
      logStartupSummary();
    }
  });

  mainWindow.on("closed", () => {
    mainWindow = null;
  });
}

// [Step 0.2 spike] Dev-only CLI file loader (--open <path> or DOSFOLIO_SPIKE_FILE).
// Remove this block after Step 0.2 verification.
function resolveSpikeFile() {
  const args = process.argv.slice(2);
  let target = process.env.DOSFOLIO_SPIKE_FILE || null;
  for (let i = 0; i < args.length; i++) {
    if (args[i] === "--open" && args[i + 1]) {
      target = args[i + 1];
      break;
    }
    if (args[i].startsWith("--open=")) {
      target = args[i].slice("--open=".length);
      break;
    }
  }
  if (!target) return null;
  const resolved = path.resolve(target);
  try {
    const content = fs.readFileSync(resolved, "utf8");
    return { path: resolved, content, bytes: Buffer.byteLength(content, "utf8") };
  } catch (err) {
    process.stderr.write(`[spike] Failed to read ${resolved}: ${err.message}\n`);
    return { path: resolved, content: "", bytes: 0, error: err.message };
  }
}

const spikeInitialFile = resolveSpikeFile();
ipcMain.handle("spike:get-initial-file", () => spikeInitialFile);
// [/Step 0.2 spike]

ipcMain.handle("perf:editor-ready", () => {
  if (startupMarks.editorReadyMs === null) {
    startupMarks.editorReadyMs = performance.now() - processStartMs;
    logStartupSummary();
  }
  return { ...startupMarks };
});

ipcMain.handle("sidecar:get-status", () => sidecarStatus);
ipcMain.handle("sidecar:ping", async () => {
  const res = await rpcCall("ping");
  return res;
});
ipcMain.handle("dialog:open-file", async () => {
  const result = await dialog.showOpenDialog(mainWindow, {
    properties: ["openFile"],
  });
  if (result.canceled || result.filePaths.length === 0) {
    return null;
  }
  return result.filePaths[0];
});

ipcMain.handle("dialog:open-folder", async () => {
  const result = await dialog.showOpenDialog(mainWindow, {
    properties: ["openDirectory"],
  });
  if (result.canceled || result.filePaths.length === 0) {
    return null;
  }
  return result.filePaths[0];
});

ipcMain.handle("sidecar:list-dir", async (_event, dirPath) => {
  if (typeof dirPath !== "string" || dirPath.length === 0) {
    throw new Error("dirPath must be a non-empty string");
  }
  return rpcCall("list_dir", { path: dirPath });
});

ipcMain.handle("sidecar:search-index", async (_event, rootPath) => {
  if (typeof rootPath !== "string" || rootPath.length === 0) {
    throw new Error("rootPath must be a non-empty string");
  }
  return rpcCall("search_index", { root: rootPath });
});

ipcMain.handle("sidecar:search-fuzzy", async (_event, query, limit = 50) => {
  if (typeof query !== "string") {
    throw new Error("query must be a string");
  }
  return rpcCall("search_fuzzy", { query, limit });
});

ipcMain.handle("sidecar:read-file", async (_event, filePath) => {
  if (typeof filePath !== "string" || filePath.length === 0) {
    throw new Error("filePath must be a non-empty string");
  }
  return rpcCall("read_file", { path: filePath });
});

ipcMain.handle("sidecar:save-file", async (_event, params) => {
  if (!params || typeof params.path !== "string" || typeof params.content !== "string") {
    throw new Error("Invalid save parameters");
  }
  return rpcCall("save_file", params);
});

ipcMain.handle("sidecar:check-file-changes", async (_event, files, workspaceRoot = null) => {
  if (!Array.isArray(files)) {
    throw new Error("files must be an array");
  }
  return rpcCall("check_file_changes", { files, workspaceRoot });
});

ipcMain.handle("sidecar:write-recovery", async (_event, params) => {
  if (!params || typeof params.docId !== "string" || typeof params.content !== "string") {
    throw new Error("Invalid recovery parameters");
  }
  if (!sidecarProc || !sidecarProc.stdin || sidecarProc.stdin.destroyed) {
    if (!sidecarRecoveryStoppedLogged) {
      sidecarRecoveryStoppedLogged = true;
      console.warn("[sidecar] write-recovery skipped because sidecar is not running");
    }
    return { skipped: true };
  }
  try {
    return await rpcCall("write_recovery_buffer", params);
  } catch (err) {
    if (!sidecarRecoveryStoppedLogged) {
      sidecarRecoveryStoppedLogged = true;
      console.warn(`[sidecar] write-recovery failed: ${err.message}`);
    }
    return { skipped: true };
  }
});

ipcMain.handle("sidecar:remove-recovery", async (_event, docId) => {
  if (typeof docId !== "string") {
    throw new Error("docId must be a string");
  }
  if (!sidecarProc || !sidecarProc.stdin || sidecarProc.stdin.destroyed) {
    if (!sidecarRecoveryStoppedLogged) {
      sidecarRecoveryStoppedLogged = true;
      console.warn("[sidecar] remove-recovery skipped because sidecar is not running");
    }
    return { skipped: true };
  }
  try {
    return await rpcCall("remove_recovery_buffer", { docId });
  } catch (err) {
    if (!sidecarRecoveryStoppedLogged) {
      sidecarRecoveryStoppedLogged = true;
      console.warn(`[sidecar] remove-recovery failed: ${err.message}`);
    }
    return { skipped: true };
  }
});

ipcMain.handle("sidecar:list-recovery", async () => {
  return rpcCall("list_recovery_buffers");
});

ipcMain.handle("sidecar:load-session", async () => {
  return rpcCall("load_session");
});

ipcMain.handle("sidecar:ensure-default-config", async () => {
  return rpcCall("ensure_default_config");
});

ipcMain.handle("sidecar:load-settings", async (_event, params = {}) => {
  return rpcCall("load_settings", params && typeof params === "object" ? params : {});
});

ipcMain.handle("sidecar:check-settings-changes", async (_event, params = {}) => {
  return rpcCall("check_settings_changes", params && typeof params === "object" ? params : {});
});

ipcMain.handle("sidecar:save-session", async (_event, sessionData) => {
  if (!sessionData || typeof sessionData !== "object") {
    throw new Error("sessionData must be an object");
  }
  if (!sidecarProc || !sidecarProc.stdin || sidecarProc.stdin.destroyed) {
    if (!sidecarSaveStoppedLogged) {
      sidecarSaveStoppedLogged = true;
      console.warn("[sidecar] save-session skipped because sidecar is not running");
    }
    return { skipped: true };
  }
  const merged = {
    ...sessionData,
    windowBounds: lastWindowBounds ?? sessionData.windowBounds ?? null,
  };
  try {
    return await rpcCall("save_session", { session: merged });
  } catch (err) {
    if (!sidecarSaveStoppedLogged) {
      sidecarSaveStoppedLogged = true;
      console.warn(`[sidecar] save-session failed: ${err.message}`);
    }
    return { skipped: true };
  }
});

ipcMain.on("app:quit-ready", () => {
  if (quitFlushResolver) {
    const resolve = quitFlushResolver;
    quitFlushResolver = null;
    resolve();
  }
});

ipcMain.handle("session:get-window-bounds", () => lastWindowBounds);

ipcMain.handle("shell:open-external-path", async (_event, filePath) => {
  if (typeof filePath !== "string" || filePath.length === 0) {
    throw new Error("filePath must be a non-empty string");
  }
  return shell.openPath(filePath);
});

ipcMain.handle("shell:open-external-url", async (_event, rawUrl) => {
  if (typeof rawUrl !== "string" || rawUrl.length === 0) {
    throw new Error("rawUrl must be a non-empty string");
  }
  let parsed;
  try {
    parsed = new URL(rawUrl);
  } catch {
    throw new Error("Invalid URL");
  }
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    throw new Error(`Disallowed external URL scheme: ${parsed.protocol}`);
  }
  return shell.openExternal(parsed.toString());
});

ipcMain.handle("sidecar:read-local-image", async (_event, params) => {
  if (!params || typeof params.path !== "string" || params.path.length === 0) {
    throw new Error("path must be a non-empty string");
  }
  return rpcCall("read_local_image", {
    path: params.path,
    docPath: params.docPath ?? null,
    workspaceRoot: params.workspaceRoot ?? null,
    sessionAllowedDirs: Array.isArray(params.sessionAllowedDirs) ? params.sessionAllowedDirs : [],
  });
});

ipcMain.handle("image:check-remote", async (_event, params) => {
  if (!params || typeof params.url !== "string") {
    throw new Error("url must be a string");
  }
  return rpcCall("check_remote_image", {
    url: params.url,
    sessionAllowedOrigins: Array.isArray(params.sessionAllowedOrigins)
      ? params.sessionAllowedOrigins
      : [],
    sessionAllowPrivateOrigins: Array.isArray(params.sessionAllowPrivateOrigins)
      ? params.sessionAllowPrivateOrigins
      : [],
  });
});

ipcMain.handle("image:allow-remote", async (_event, params) => {
  if (!params || typeof params.url !== "string") {
    throw new Error("url must be a string");
  }
  return rpcCall("allow_remote_image", {
    url: params.url,
    includeSubdomains: Boolean(params.includeSubdomains),
    allowPrivate: Boolean(params.allowPrivate),
  });
});

ipcMain.handle("image:allow-local-dir", async (_event, params) => {
  if (!params || typeof params.dirPath !== "string" || params.dirPath.length === 0) {
    throw new Error("dirPath must be a non-empty string");
  }
  return rpcCall("allow_local_image_dir", {
    dirPath: params.dirPath,
    workspaceRoot: params.workspaceRoot ?? null,
  });
});

ipcMain.handle("image:get-allowlist", async () => {
  return rpcCall("get_image_allowlist");
});

const REMOTE_IMAGE_MAX_BYTES = 10 * 1024 * 1024;
const REMOTE_IMAGE_MAX_REDIRECTS = 5;

function fetchSingleHttpGet(urlObj) {
  const client = urlObj.protocol === "https:" ? https : http;
  return new Promise((resolve, reject) => {
    const req = client.request(
      urlObj,
      {
        method: "GET",
        headers: {}, // No Cookie, Authorization, Referer, or Origin (D28 / §10)
        agent: false,
        timeout: 10000,
      },
      (res) => {
        const status = res.statusCode || 0;
        if (status >= 300 && status < 400 && res.headers.location) {
          res.resume();
          resolve({ redirect: res.headers.location });
          return;
        }
        if (status < 200 || status >= 300) {
          res.resume();
          reject(new Error(`HTTP ${status}`));
          return;
        }
        const rawCt = String(res.headers["content-type"] || "")
          .split(";")[0]
          .trim()
          .toLowerCase();
        if (!rawCt.startsWith("image/")) {
          res.resume();
          reject(new Error(`Disallowed content-type: ${rawCt || "none"}`));
          return;
        }
        const chunks = [];
        let total = 0;
        res.on("data", (chunk) => {
          total += chunk.length;
          if (total > REMOTE_IMAGE_MAX_BYTES) {
            req.destroy(new Error("Image exceeds 10 MB limit"));
            return;
          }
          chunks.push(chunk);
        });
        res.on("end", () => {
          const buf = Buffer.concat(chunks);
          resolve({
            mime: rawCt,
            bytes: buf.length,
            dataUrl: `data:${rawCt};base64,${buf.toString("base64")}`,
          });
        });
        res.on("error", reject);
      },
    );
    req.on("timeout", () => req.destroy(new Error("Request timed out")));
    req.on("error", reject);
    req.end();
  });
}

// Fetches an approved remote image in the main process with NO credentials/Referer
// and re-checks allowlist + private-IP rules on every redirect hop (D28 / §10).
ipcMain.handle("image:fetch-remote", async (_event, params) => {
  if (!params || typeof params.url !== "string" || params.url.length === 0) {
    return { ok: false, reason: "invalid_url", message: "URL is empty" };
  }
  const sessionAllowedOrigins = Array.isArray(params.sessionAllowedOrigins)
    ? params.sessionAllowedOrigins
    : [];
  const sessionAllowPrivateOrigins = Array.isArray(params.sessionAllowPrivateOrigins)
    ? params.sessionAllowPrivateOrigins
    : [];

  let currentUrl = params.url;
  for (let hop = 0; hop <= REMOTE_IMAGE_MAX_REDIRECTS; hop++) {
    let check;
    try {
      check = await rpcCall("check_remote_image", {
        url: currentUrl,
        sessionAllowedOrigins,
        sessionAllowPrivateOrigins,
      });
    } catch (err) {
      return { ok: false, reason: "check_failed", message: err.message };
    }
    if (!check.allowed) {
      return {
        ok: false,
        reason: hop === 0 ? check.reason : "redirect_blocked",
        origin: check.origin,
        host: check.host,
        isPrivate: check.isPrivate,
        canIncludeSubdomains: check.canIncludeSubdomains,
        subdomainBlockedReason: check.subdomainBlockedReason,
        originListed: check.originListed,
        redirectUrl: hop > 0 ? currentUrl : null,
      };
    }

    let urlObj;
    try {
      urlObj = new URL(currentUrl);
    } catch {
      return { ok: false, reason: "invalid_url", message: "Invalid URL" };
    }
    if (urlObj.protocol !== "http:" && urlObj.protocol !== "https:") {
      return { ok: false, reason: "invalid_url", message: `Disallowed protocol: ${urlObj.protocol}` };
    }

    try {
      const outcome = await fetchSingleHttpGet(urlObj);
      if (outcome.redirect) {
        currentUrl = new URL(outcome.redirect, urlObj).toString();
        continue;
      }
      return {
        ok: true,
        dataUrl: outcome.dataUrl,
        mime: outcome.mime,
        bytes: outcome.bytes,
        finalOrigin: check.origin,
      };
    } catch (err) {
      return { ok: false, reason: "fetch_error", message: err.message };
    }
  }
  return { ok: false, reason: "too_many_redirects", message: "Too many redirects" };
});

ipcMain.handle("sidecar:render-markdown", async (_event, markdown) => {
  if (typeof markdown !== "string") {
    throw new Error("markdown must be a string");
  }
  return rpcCall("render_markdown", { markdown });
});

ipcMain.handle("sidecar:render-html", async (_event, source) => {
  if (typeof source !== "string") {
    throw new Error("source must be a string");
  }
  return rpcCall("render_html", { source });
});

app.whenReady().then(() => {
  const dockIconPath = path.join(__dirname, "images", "dosfolio-icon.png");
  if (process.platform === "darwin" && app.dock && fs.existsSync(dockIconPath)) {
    app.dock.setIcon(dockIconPath);
  }
  createWindow();
  startSidecar();

  app.on("activate", () => {
    if (BrowserWindow.getAllWindows().length === 0) {
      createWindow();
    }
  });
});

async function requestRendererFlush() {
  if (!mainWindow || mainWindow.isDestroyed() || !sidecarProc) return;
  await new Promise((resolve) => {
    const timer = setTimeout(() => {
      if (quitFlushResolver === done) {
        quitFlushResolver = null;
      }
      resolve();
    }, 1000);
    const done = () => {
      clearTimeout(timer);
      resolve();
    };
    quitFlushResolver = done;
    try {
      mainWindow.webContents.send("app:prepare-quit");
    } catch {
      quitFlushResolver = null;
      done();
    }
  });
}

app.on("before-quit", (event) => {
  if (isQuitting) return;
  if (sidecarProc) {
    event.preventDefault();
    isQuitting = true;
    requestRendererFlush()
      .then(() => stopSidecar())
      .finally(() => {
        app.quit();
      });
  } else {
    isQuitting = true;
  }
});

app.on("window-all-closed", () => {
  if (process.platform !== "darwin") {
    app.quit();
  }
});
