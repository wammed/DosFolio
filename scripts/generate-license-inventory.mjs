#!/usr/bin/env node
// Deterministic license inventory generator for DosFolio.
// Reads Cargo.lock and package-lock.json (plus local package metadata for Cargo crates)
// and emits docs/LICENSE_INVENTORY.md with no timestamps or machine-specific paths.

import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const REPO_ROOT = path.resolve(__dirname, "..");

function parseCargoLock(lockText) {
  const packages = [];
  const blocks = lockText.split(/^\[\[package\]\]\s*$/m).slice(1);
  for (const block of blocks) {
    const nameMatch = /^name\s*=\s*"([^"]+)"/m.exec(block);
    const versionMatch = /^version\s*=\s*"([^"]+)"/m.exec(block);
    const sourceMatch = /^source\s*=\s*"([^"]+)"/m.exec(block);
    if (!nameMatch || !versionMatch) continue;
    // Skip local workspace member itself
    if (!sourceMatch) continue;
    packages.push({ name: nameMatch[1], version: versionMatch[1] });
  }
  return packages;
}

function buildCargoLicenseIndex() {
  const index = new Map();
  const cargoHome = process.env.CARGO_HOME || path.join(os.homedir(), ".cargo");
  const srcRoot = path.join(cargoHome, "registry", "src");
  if (!fs.existsSync(srcRoot)) return index;

  for (const regDir of fs.readdirSync(srcRoot)) {
    const fullReg = path.join(srcRoot, regDir);
    if (!fs.statSync(fullReg).isDirectory()) continue;
    for (const crateDir of fs.readdirSync(fullReg)) {
      const tomlPath = path.join(fullReg, crateDir, "Cargo.toml");
      if (!fs.existsSync(tomlPath)) continue;
      const text = fs.readFileSync(tomlPath, "utf8");
      const nameMatch = /^name\s*=\s*"([^"]+)"/m.exec(text);
      const versionMatch = /^version\s*=\s*"([^"]+)"/m.exec(text);
      const licenseMatch = /^license\s*=\s*"([^"]+)"/m.exec(text);
      const licenseFileMatch = /^license-file\s*=\s*"([^"]+)"/m.exec(text);
      if (!nameMatch || !versionMatch) continue;
      const key = `${nameMatch[1]}@${versionMatch[1]}`;
      if (licenseMatch) {
        index.set(key, licenseMatch[1]);
      } else if (licenseFileMatch) {
        index.set(key, `SEE ${licenseFileMatch[1]}`);
      }
    }
  }
  return index;
}

function parseNpmLock(lockJson) {
  const pkgs = [];
  const entries = lockJson.packages || {};
  const seen = new Set();
  for (const [pkgPath, meta] of Object.entries(entries)) {
    if (!pkgPath) continue; // root package
    // Derive package name from the last node_modules/ segment
    const parts = pkgPath.split("node_modules/");
    const name = meta.name || parts[parts.length - 1];
    const version = meta.version || "unknown";
    let license = meta.license || "";
    if (!license) {
      const pkgJsonPath = path.join(REPO_ROOT, pkgPath, "package.json");
      if (fs.existsSync(pkgJsonPath)) {
        try {
          const pj = JSON.parse(fs.readFileSync(pkgJsonPath, "utf8"));
          if (typeof pj.license === "string") {
            license = pj.license;
          } else if (pj.license && typeof pj.license.type === "string") {
            license = pj.license.type;
          } else if (Array.isArray(pj.licenses)) {
            license = pj.licenses.map((l) => l.type || l).join(" OR ");
          }
        } catch {
          // ignore unreadable package.json
        }
      }
    }
    if (!license) license = "UNKNOWN";

    // Record DOMPurify dual-license choice explicitly per project policy
    if (name === "dompurify" && /MPL/i.test(license) && /Apache/i.test(license)) {
      license = `${license} (selected: Apache-2.0)`;
    }

    const dedupeKey = `${name}@${version}`;
    if (seen.has(dedupeKey)) continue;
    seen.add(dedupeKey);
    pkgs.push({
      name,
      version,
      license,
      dev: Boolean(meta.dev),
    });
  }
  return pkgs;
}

function compareByNameVersion(a, b) {
  const nameCmp = a.name.localeCompare(b.name, "en");
  if (nameCmp !== 0) return nameCmp;
  return a.version.localeCompare(b.version, "en");
}

function escapeCell(s) {
  return String(s).replace(/\|/g, "\\|").replace(/\r?\n/g, " ");
}

function main() {
  const cargoLockPath = path.join(REPO_ROOT, "Cargo.lock");
  const npmLockPath = path.join(REPO_ROOT, "package-lock.json");

  const cargoLockText = fs.readFileSync(cargoLockPath, "utf8");
  const npmLockJson = JSON.parse(fs.readFileSync(npmLockPath, "utf8"));

  const cargoLicenseIndex = buildCargoLicenseIndex();
  const cargoPackages = parseCargoLock(cargoLockText)
    .map((p) => ({
      name: p.name,
      version: p.version,
      license: cargoLicenseIndex.get(`${p.name}@${p.version}`) || "UNKNOWN",
    }))
    .sort(compareByNameVersion);

  const npmPackages = parseNpmLock(npmLockJson).sort(compareByNameVersion);

  const lines = [
    "# DosFolio ライセンス一覧（確定版）",
    "",
    "`scripts/generate-license-inventory.mjs` により `Cargo.lock` および `package-lock.json` から機械生成した一覧です。",
    "非決定的な要素（生成日時・ローカルパス等）は含みません。再実行で同一内容が得られます。",
    "",
    "```sh",
    "node scripts/generate-license-inventory.mjs",
    "```",
    "",
    "## 特記事項（ランタイム同梱物・二重ライセンス選択）",
    "",
    "- **Electron 同梱物**: Electron 本体は MIT だが、同梱される Chromium（BSD-3-Clause 他多数の第三者ライセンス）および FFmpeg（LGPL-2.1）を含む。バイナリ配布時は `LICENSE.electron.txt` と `LICENSES.chromium.html` を必ず同梱し、FFmpeg は差し替え可能な共有ライブラリ構成を崩さない。",
    "- **DOMPurify**: `Apache-2.0 / MPL-2.0` の二重ライセンス。DosFolio では **Apache-2.0 を選択**する。",
    "- **同梱データ — Public Suffix List** (`crates/dosfolio-core/assets/public_suffix_list.dat`): **MPL-2.0**（ファイル単位の弱コピーレフト）。出典: https://publicsuffix.org/list/public_suffix_list.dat / VERSION: `2026-12-23_14-22-00_UTC` / COMMIT: `fb7b2f6c14cfb03225337305b59adbc9a0fadc1e` / 取得日: `2027-01-01`（D28 サブドメイン一括許可の共有ドメイン判定に使用）。",
    "- **今後の追加依存**: Tree-sitter 文法・TextMate 文法・テーマ・フォント等を追加した際は本スクリプトを再実行し、出典・ライセンスを記録する。",
    "",
    `## Rust 依存（Cargo.lock: ${cargoPackages.length}件）`,
    "",
    "| クレート | バージョン | ライセンス |",
    "| --- | --- | --- |",
  ];

  for (const p of cargoPackages) {
    lines.push(`| ${escapeCell(p.name)} | ${escapeCell(p.version)} | ${escapeCell(p.license)} |`);
  }

  lines.push("");
  lines.push(`## npm 依存（package-lock.json: ${npmPackages.length}件）`);
  lines.push("");
  lines.push("| パッケージ | バージョン | ライセンス | 種別 |");
  lines.push("| --- | --- | --- | --- |");

  for (const p of npmPackages) {
    lines.push(
      `| ${escapeCell(p.name)} | ${escapeCell(p.version)} | ${escapeCell(p.license)} | ${p.dev ? "dev" : "prod"} |`,
    );
  }

  lines.push("");
  const outPath = path.join(REPO_ROOT, "docs", "LICENSE_INVENTORY.md");
  fs.mkdirSync(path.dirname(outPath), { recursive: true });
  fs.writeFileSync(outPath, lines.join("\n"), "utf8");

  const unknownCargo = cargoPackages.filter((p) => p.license === "UNKNOWN").length;
  const unknownNpm = npmPackages.filter((p) => p.license === "UNKNOWN").length;
  console.log(
    `Generated docs/LICENSE_INVENTORY.md (Cargo: ${cargoPackages.length}, unknown: ${unknownCargo}; npm: ${npmPackages.length}, unknown: ${unknownNpm})`,
  );
}

main();
