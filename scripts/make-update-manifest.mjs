#!/usr/bin/env node
/**
 * 生成在线升级的发布物料：
 *   release/ZpurePlayer.exe   ← 裸 exe 副本（就是更新载荷，sha256 对它算）
 *   release/latest.json       ← 清单（version / url / sha256 / size / notes / pub_date）
 *
 * `url` 用**相对路径**：GitHub Release 里 `latest.json` 与载荷在同一个
 * `releases/latest/download/` 目录下，相对路径天然命中，也方便本机起静态服务联调。
 *
 * 用法：
 *   node scripts/make-update-manifest.mjs
 *   node scripts/make-update-manifest.mjs --version 0.1.2 --notes "修了 xxx"
 *   node scripts/make-update-manifest.mjs --exe path/to/app.exe --out dir
 */
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const projectRoot = resolve(here, "..");

/** 载荷文件名（与清单里的 `url` 一致）。 */
const PAYLOAD_NAME = "ZpurePlayer.exe";
/** 清单文件名。 */
const MANIFEST_NAME = "latest.json";

/** 解析 `--key value` 形式的参数。 */
function parseArgs(argv) {
  const options = {};
  for (let index = 0; index < argv.length; index += 1) {
    const token = argv[index];
    if (!token.startsWith("--")) {
      continue;
    }
    const key = token.slice(2);
    const value = argv[index + 1];
    if (value === undefined || value.startsWith("--")) {
      options[key] = "true";
      continue;
    }
    options[key] = value;
    index += 1;
  }
  return options;
}

/** 读 CHANGELOG 里最新一节的正文（取不到就空串）。 */
function notesFromChangelog() {
  const path = join(projectRoot, "CHANGELOG.md");
  if (!existsSync(path)) {
    return "";
  }
  const text = readFileSync(path, "utf8");
  // 第一个二级标题到第二个二级标题之间
  const match = text.match(/^##\s[^\n]*\n([\s\S]*?)(?=^##\s|$(?![\s\S]))/m);
  return match ? match[1].trim() : "";
}

/** 小写 hex 的 sha256。 */
function sha256Of(file) {
  return createHash("sha256").update(readFileSync(file)).digest("hex");
}

const options = parseArgs(process.argv.slice(2));

const exePath = resolve(options.exe ?? join(projectRoot, "src-tauri/target/release/zpure-player.exe"));
if (!existsSync(exePath)) {
  console.error(`[make-update-manifest] 找不到 exe：${exePath}`);
  console.error("  先跑一次 npm run package:win，或显式传 --exe <路径>");
  process.exit(1);
}

const version = String(options.version ?? JSON.parse(readFileSync(join(projectRoot, "package.json"), "utf8")).version).replace(/^v/i, "");
if (!/^\d+\.\d+\.\d+$/.test(version)) {
  console.error(`[make-update-manifest] 版本号格式不对：${version}（要 x.y.z）`);
  process.exit(1);
}

const outDir = resolve(options.out ?? join(projectRoot, "release"));
mkdirSync(outDir, { recursive: true });

const payloadPath = join(outDir, PAYLOAD_NAME);
copyFileSync(exePath, payloadPath);

const sha256 = sha256Of(payloadPath);
const size = statSync(payloadPath).size;
const notes = options.notes ?? notesFromChangelog();
const pubDate = options["pub-date"] ?? new Date().toISOString().replace(/\.\d{3}Z$/, "Z");

const manifest = {
  version,
  url: PAYLOAD_NAME,
  sha256,
  size,
  notes,
  pub_date: pubDate,
};

const manifestPath = join(outDir, MANIFEST_NAME);
writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`, "utf8");

console.log("[make-update-manifest] 载荷：", payloadPath);
console.log("[make-update-manifest]   大小：", `${(size / 1024 / 1024).toFixed(1)} MB`);
console.log("[make-update-manifest]   sha256：", sha256);
console.log("[make-update-manifest] 清单：", manifestPath);
console.log("[make-update-manifest]   版本：", version);
if (notes === "") {
  console.log("[make-update-manifest]   notes 为空（可用 --notes 或 CHANGELOG.md 提供）");
}
