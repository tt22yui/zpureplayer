#!/usr/bin/env node
/**
 * 生成 GitHub Release 正文（`--out <file>`）。
 *
 * 为什么不用 `generate_release_notes`：那套只收录**通过 PR 合并**的提交，本仓库是
 * 直接往 main 推（0 个 PR），自动生成的结果只剩一行 Full Changelog，看上去像没有
 * 发布日志。
 *
 * 正文 = 固定说明（安装 / 升级 / 数据位置）+ 可选的本版本 CHANGELOG 段。
 * 本仓库目前没有 CHANGELOG.md；有的话按 `## vX.Y.Z` 或 `## X.Y.Z` 取那一节。
 *
 * 用法：
 *   node scripts/release-notes.mjs --tag v0.1.2 --out .release-notes.md
 */
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");

function arg(name, fallback = "") {
  const index = process.argv.indexOf(`--${name}`);
  return index >= 0 && process.argv[index + 1] ? process.argv[index + 1] : fallback;
}

const tag = arg("tag", "");
const out = arg("out", join(ROOT, ".release-notes.md"));
if (!tag) {
  console.error("缺少 --tag（例如 --tag v0.1.2）");
  process.exit(1);
}

const version = tag.replace(/^v/, "");

/** 从 CHANGELOG.md 取本版本那一节；没有文件或没有该版本时返回空串。 */
function changelogSection(v) {
  const file = join(ROOT, "CHANGELOG.md");
  if (!existsSync(file)) return "";
  const lines = readFileSync(file, "utf8").split(/\r?\n/);
  const start = lines.findIndex((line) => new RegExp(`^##\\s*v?${v.replace(/\./g, "\\.")}\\b`).test(line));
  if (start < 0) return "";
  const rest = lines.slice(start + 1);
  const end = rest.findIndex((line) => /^##\s/.test(line));
  const body = (end < 0 ? rest : rest.slice(0, end)).join("\n").trim();
  return body;
}

const section = changelogSection(version);

const lines = [
  `## Zpure Player v${version}`,
  "",
  "纯本地音乐播放器：不联网、不做媒体库，只有播放列表。支持 FLAC / MP3 / WAV / M4A / OGG，",
  "以及通过内置 ffmpeg 解码的 APE / WMA / DSD。",
  "",
];

if (section) {
  lines.push(section, "");
}

lines.push(
  "### 下载",
  "",
  `- **新用户**：\`ZpurePlayer-win64-v${version}.zip\`，解压即用（\`ZpurePlayer.exe\` 与 \`ffmpeg.exe\` 必须放在同一目录）`,
  "- **已有旧版本**：程序会自己提示更新；`ZpurePlayer.exe` 与 `latest.json` 是升级物料，请保留在 Release 上",
  "",
  "### 说明",
  "",
  "- 数据存放在 `<exe 同级>/data/`，覆盖更新不会丢歌单；整个目录拷走即可迁移",
  "- 许可证 GPL-3.0（内置 GPL 版 ffmpeg），详见仓库内 `LICENSE` 与 `README.md`",
  "- 系统要求：Windows 10/11 x64 + WebView2 运行时",
  "",
);

writeFileSync(out, lines.join("\n"), "utf8");
console.log(`[release-notes] 已写入 ${out}（${lines.length} 行）`);
