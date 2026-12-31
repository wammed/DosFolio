// [Step 0.4 spike] Generate a deterministic 10,000-file workspace tree for search benchmarks.
import fs from "node:fs";
import path from "node:path";

const targetDir = process.argv[2] || "/tmp/dosfolio-step04-tree";
const FILE_COUNT = 10_000;
const EXTS = [".md", ".rs", ".ts", ".js", ".json", ".toml", ".txt"];
const DOMAINS = ["editor", "preview", "sidecar", "search", "config", "theme", "git", "ai"];
const JP_NAMES = ["仕様書", "実装メモ", "検証記録", "議事録", "設計案", "構成ガイド"];

fs.rmSync(targetDir, { recursive: true, force: true });
fs.mkdirSync(targetDir, { recursive: true });

let totalBytes = 0;
let binaryCount = 0;

for (let i = 0; i < FILE_COUNT; i++) {
  const domain = DOMAINS[i % DOMAINS.length];
  const depth = (i % 4) + 1;
  const segments = [domain];
  if (depth >= 2) segments.push(`pkg_${i % 12}`);
  if (depth >= 3) segments.push(`sub_${i % 8}`);
  if (depth >= 4) segments.push(`leaf_${i % 5}`);
  const dir = path.join(targetDir, ...segments);
  fs.mkdirSync(dir, { recursive: true });

  const ext = EXTS[i % EXTS.length];
  const isJp = i % 20 === 0;
  const isBinary = i % 500 === 0;

  let fileName;
  let content;
  if (isBinary) {
    fileName = `asset_${String(i).padStart(5, "0")}.bin`;
    content = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x00, 0x01, 0x02, i & 0xff]);
    binaryCount += 1;
  } else if (isJp) {
    const jp = JP_NAMES[i % JP_NAMES.length];
    fileName = `${jp}_${String(i).padStart(5, "0")}${ext}`;
    const rare = i === 7600 || i === 8800 ? "DOSFOLIO_RARE_NEEDLE_42" : "";
    content = `# ${jp} ${i}\nDosFolio 検索ベンチマーク用ファイル。\ncommon_token_${i % 10}\n${rare}\n`;
  } else {
    fileName = `${domain}_module_${String(i).padStart(5, "0")}${ext}`;
    const rare = i === 3333 || i === 7777 || i === 9991 ? "DOSFOLIO_RARE_NEEDLE_42" : "";
    content = `// generated file ${i} (${domain})\nexport const item_${i} = "common_token_${i % 10} DosFolio benchmark";\n${rare}\n`;
  }

  const fullPath = path.join(dir, fileName);
  fs.writeFileSync(fullPath, content);
  totalBytes += typeof content === "string" ? Buffer.byteLength(content, "utf8") : content.length;
}

console.log(
  JSON.stringify({
    targetDir,
    fileCount: FILE_COUNT,
    binaryCount,
    totalBytes,
  }),
);
