// [Step 0.4 spike] Benchmark fuzzy & streaming full-text search via dosfolio-core NDJSON-RPC.
import { spawn } from "node:child_process";
import path from "node:path";
import readline from "node:readline";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(__dirname, "..");
const targetRoot = process.argv[2] || "/tmp/dosfolio-step04-tree";
const exe = process.platform === "win32" ? "dosfolio-core.exe" : "dosfolio-core";
const binPath = path.join(rootDir, "target", "release", exe);

function stats(arr) {
  const s = [...arr].sort((a, b) => a - b);
  const mid = Math.floor(s.length / 2);
  const med = s.length % 2 === 0 ? (s[mid - 1] + s[mid]) / 2 : s[mid];
  return { n: s.length, med, max: s[s.length - 1] };
}

function fmtMs(v) {
  return v === null || v === undefined ? "n/a" : `${v.toFixed(2)}ms`;
}

async function run() {
  const proc = spawn(binPath, [], { stdio: ["pipe", "pipe", "pipe"] });
  const rl = readline.createInterface({ input: proc.stdout });
  const pending = new Map();
  let nextId = 1;

  rl.on("line", (line) => {
    if (!line.trim()) return;
    const msg = JSON.parse(line);
    if (msg.id === undefined || msg.id === null) return;
    const entry = pending.get(msg.id);
    if (!entry) return;
    pending.delete(msg.id);
    if (msg.error) entry.reject(new Error(msg.error.message));
    else entry.resolve(msg.result);
  });

  const rpc = (method, params = {}) =>
    new Promise((resolve, reject) => {
      const id = nextId++;
      pending.set(id, { resolve, reject });
      proc.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`);
    });

  await rpc("initialize", { protocolVersion: 1 });
  const idx = await rpc("search_index", { root: targetRoot });
  console.log(`\n=== Target: ${targetRoot} ===`);
  console.log(
    `Index: files=${idx.fileCount}, totalBytes=${idx.totalBytes}, scanMs=${fmtMs(idx.scanMs)}`,
  );

  const fuzzyQueries = ["edmod", "pkg_3/sub_2", "仕様書", "cfg009", "設計案_0"];
  console.log("\n--- Fuzzy Search (5 runs each) ---");
  for (const q of fuzzyQueries) {
    const qSamples = [];
    const rttSamples = [];
    let lastCount = 0;
    for (let i = 0; i < 5; i++) {
      const t0 = performance.now();
      const res = await rpc("search_fuzzy", { query: q, limit: 50 });
      rttSamples.push(performance.now() - t0);
      qSamples.push(res.queryMs);
      lastCount = res.hits.length;
    }
    const qs = stats(qSamples);
    const rs = stats(rttSamples);
    console.log(
      `query="${q}" hits=${lastCount} | core: med=${fmtMs(qs.med)} max=${fmtMs(qs.max)} | rpc: med=${fmtMs(rs.med)} max=${fmtMs(rs.max)}`,
    );
  }

  const textQueries = [
    { label: "high-hit", query: "common_token_1" },
    { label: "low-hit", query: "DOSFOLIO_RARE_NEEDLE_42" },
  ];
  console.log("\n--- Full-Text Search (3 runs each, streaming notifications) ---");
  for (const tq of textQueries) {
    const firstSamples = [];
    const totalSamples = [];
    let lastSummary = null;
    for (let i = 0; i < 3; i++) {
      const res = await rpc("search_text", {
        root: targetRoot,
        query: tq.query,
        maxResults: 200,
      });
      if (res.firstMatchMs !== null) firstSamples.push(res.firstMatchMs);
      totalSamples.push(res.totalMs);
      lastSummary = res;
    }
    const fs = firstSamples.length > 0 ? stats(firstSamples) : null;
    const ts = stats(totalSamples);
    console.log(
      `${tq.label} ("${tq.query}"): scanned=${lastSummary.scannedFiles} skippedBin=${lastSummary.skippedBinary} matches=${lastSummary.totalMatches} | first: ${fs ? `med=${fmtMs(fs.med)} max=${fmtMs(fs.max)}` : "n/a"} | total: med=${fmtMs(ts.med)} max=${fmtMs(ts.max)}`,
    );
  }

  await rpc("shutdown");
  proc.kill();
}

run().catch((err) => {
  console.error(err);
  process.exit(1);
});
