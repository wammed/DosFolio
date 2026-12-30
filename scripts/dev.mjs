import { spawn } from "node:child_process";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(__dirname, "..");
const devUrl = "http://127.0.0.1:1420";

function runCommand(cmd, args, options = {}) {
  return new Promise((resolve, reject) => {
    const child = spawn(cmd, args, {
      cwd: rootDir,
      stdio: "inherit",
      ...options,
    });
    child.on("error", reject);
    child.on("exit", (code) => {
      if (code === 0) resolve();
      else reject(new Error(`${cmd} ${args.join(" ")} exited with code ${code}`));
    });
  });
}

function waitForServer(url, timeoutMs = 15000) {
  const deadline = Date.now() + timeoutMs;
  return new Promise((resolve, reject) => {
    const tick = () => {
      const req = http.get(url, (res) => {
        res.resume();
        resolve();
      });
      req.on("error", () => {
        if (Date.now() > deadline) {
          reject(new Error(`Timed out waiting for ${url}`));
          return;
        }
        setTimeout(tick, 150);
      });
    };
    tick();
  });
}

async function main() {
  console.log("[dev] Building dosfolio-core sidecar...");
  await runCommand("cargo", ["build", "-p", "dosfolio-core"]);

  const viteBin = path.join(
    rootDir,
    "node_modules",
    ".bin",
    process.platform === "win32" ? "vite.cmd" : "vite",
  );
  const electronBin = path.join(
    rootDir,
    "node_modules",
    ".bin",
    process.platform === "win32" ? "electron.cmd" : "electron",
  );

  console.log("[dev] Starting Vite dev server...");
  const viteProc = spawn(viteBin, [], {
    cwd: rootDir,
    stdio: "inherit",
  });

  const cleanup = () => {
    if (!viteProc.killed) {
      viteProc.kill();
    }
  };

  process.on("SIGINT", () => {
    cleanup();
    process.exit(0);
  });
  process.on("SIGTERM", () => {
    cleanup();
    process.exit(0);
  });

  try {
    await waitForServer(devUrl);
    console.log("[dev] Launching Electron...");
    const env = { ...process.env, ELECTRON_DEV_URL: devUrl };
    delete env.ELECTRON_RUN_AS_NODE;
    const extraArgs = process.argv.slice(2);

    await new Promise((resolve, reject) => {
      const electronProc = spawn(electronBin, [".", ...extraArgs], {
        cwd: rootDir,
        stdio: "inherit",
        env,
      });
      electronProc.on("error", reject);
      electronProc.on("exit", () => resolve());
    });
  } finally {
    cleanup();
  }
}

main().catch((err) => {
  console.error("[dev] Error:", err.message);
  process.exit(1);
});
