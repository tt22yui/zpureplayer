#!/usr/bin/env node
/**
 * 下载 ffmpeg 边车二进制（Tauri 2 sidecar）。
 *
 * 为什么需要它：项目要解码 ape/wma/dsf/dff 这类 WebView 不支持的格式，
 * 采用「ffmpeg 子进程 → f32le 管道 → cpal」的路由，因此发行包内需要一份 ffmpeg.exe。
 *
 * 约定：
 * - 来源采用 BtbN 的 GPL 全量构建（含 libx264 等），与项目 GPL-3.0 许可一致。
 * - 产物落盘名必须带 target triple，Tauri 2 才能解析 `externalBin: ["binaries/ffmpeg"]`
 *   → `src-tauri/binaries/ffmpeg-x86_64-pc-windows-msvc.exe`。
 * - 二进制不入库（见 .gitignore），体积约 130 MB。
 *
 * 用法：
 *   node scripts/fetch-ffmpeg.mjs           # 目标已存在则跳过
 *   node scripts/fetch-ffmpeg.mjs --force   # 强制重新下载
 */

import { execFileSync } from "node:child_process";
import { createWriteStream } from "node:fs";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";

const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
const PROJECT_ROOT = path.resolve(SCRIPT_DIR, "..");
const BINARIES_DIR = path.join(PROJECT_ROOT, "src-tauri", "binaries");

const DOWNLOAD_URL =
  "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";

/** 平台 → 期望的 sidecar 文件名（不带 .exe 的 target triple 部分）。 */
const TARGET_TRIPLE_BY_PLATFORM = {
  "win32-x64": "x86_64-pc-windows-msvc",
  "win32-arm64": "aarch64-pc-windows-msvc",
  "darwin-x64": "x86_64-apple-darwin",
  "darwin-arm64": "aarch64-apple-darwin",
  "linux-x64": "x86_64-unknown-linux-gnu",
};

/** 打印带前缀的日志。 */
function log(message) {
  process.stdout.write(`[fetch-ffmpeg] ${message}\n`);
}

/** 解析当前平台的 target triple。 */
function resolveTargetTriple() {
  const key = `${process.platform}-${process.arch}`;
  const triple = TARGET_TRIPLE_BY_PLATFORM[key];
  if (triple === undefined) {
    throw new Error(`不支持的平台：${key}`);
  }
  return triple;
}

/** 递归查找目录下第一个匹配文件名的文件。 */
async function findFileRecursively(rootDir, fileName) {
  const entries = await fs.readdir(rootDir, { withFileTypes: true });
  for (const entry of entries) {
    const fullPath = path.join(rootDir, entry.name);
    if (entry.isDirectory()) {
      const nested = await findFileRecursively(fullPath, fileName);
      if (nested !== null) {
        return nested;
      }
      continue;
    }
    if (entry.isFile() && entry.name.toLowerCase() === fileName.toLowerCase()) {
      return fullPath;
    }
  }
  return null;
}

/** 解压 zip。Windows 走 PowerShell 的 Expand-Archive，其它平台走 unzip。 */
async function extractZip(zipPath, destDir) {
  await fs.mkdir(destDir, { recursive: true });

  if (process.platform === "win32") {
    const command = [
      "-NoProfile",
      "-NonInteractive",
      "-Command",
      `Expand-Archive -LiteralPath '${zipPath.replace(/'/g, "''")}' ` +
        `-DestinationPath '${destDir.replace(/'/g, "''")}' -Force`,
    ];
    execFileSync("powershell.exe", command, { stdio: "inherit" });
    return;
  }

  execFileSync("unzip", ["-o", "-q", zipPath, "-d", destDir], { stdio: "inherit" });
}

/** 带重定向跟随的下载，返回下载到的临时文件路径。 */
async function download(url, destPath) {
  log(`下载 ${url}`);
  const response = await fetch(url, {
    redirect: "follow",
    headers: { "User-Agent": "zpure-player-fetch-ffmpeg" },
  });

  if (!response.ok || response.body === null) {
    throw new Error(`下载失败：HTTP ${response.status} ${response.statusText}`);
  }

  const totalBytes = Number(response.headers.get("content-length") ?? "0");
  if (totalBytes > 0) {
    log(`文件大小约 ${(totalBytes / (1024 * 1024)).toFixed(1)} MB`);
  }

  let receivedBytes = 0;
  let lastReportedPercent = -10;
  const source = Readable.fromWeb(response.body);
  source.on("data", (chunk) => {
    receivedBytes += chunk.length;
    if (totalBytes > 0) {
      const percent = Math.floor((receivedBytes / totalBytes) * 100);
      if (percent >= lastReportedPercent + 10) {
        lastReportedPercent = percent;
        log(`已下载 ${percent}%`);
      }
    }
  });

  await pipeline(source, createWriteStream(destPath));
  log(`下载完成：${(receivedBytes / (1024 * 1024)).toFixed(1)} MB`);
}

/** 主流程。 */
async function main() {
  const force = process.argv.includes("--force");

  if (process.platform !== "win32") {
    // TODO(M3): macOS 走 https://evermeet.cx/ffmpeg/ 或自编译静态 GPL 构建，
    //          产物命名为 ffmpeg-<target-triple> 并 chmod +x。
    log(`当前平台 ${process.platform} 暂未提供自动下载，请手动放置边车二进制后重试。`);
    process.exitCode = 0;
    return;
  }

  const triple = resolveTargetTriple();
  const sidecarPath = path.join(BINARIES_DIR, `ffmpeg-${triple}.exe`);

  if (!force) {
    try {
      await fs.access(sidecarPath);
      log(`已存在，跳过下载：${path.relative(PROJECT_ROOT, sidecarPath)}`);
      return;
    } catch {
      // 不存在则继续下载
    }
  }

  await fs.mkdir(BINARIES_DIR, { recursive: true });
  const workDir = await fs.mkdtemp(path.join(os.tmpdir(), "zpure-ffmpeg-"));
  const zipPath = path.join(workDir, "ffmpeg.zip");
  const extractDir = path.join(workDir, "extracted");

  try {
    await download(DOWNLOAD_URL, zipPath);
    log("解压中…");
    await extractZip(zipPath, extractDir);

    const ffmpegExe = await findFileRecursively(extractDir, "ffmpeg.exe");
    if (ffmpegExe === null) {
      throw new Error("压缩包内未找到 ffmpeg.exe");
    }

    // 目标目录可能在解压期间被外部流程清理，这里再确认一次
    await fs.mkdir(BINARIES_DIR, { recursive: true });
    await fs.copyFile(ffmpegExe, sidecarPath);
    const stat = await fs.stat(sidecarPath);
    log(
      `已放置边车：${path.relative(PROJECT_ROOT, sidecarPath)} ` +
        `(${(stat.size / (1024 * 1024)).toFixed(1)} MB)`,
    );

    // 验证可执行（顺带打印版本，便于在 CI 日志里留痕）
    try {
      const versionOutput = execFileSync(sidecarPath, ["-hide_banner", "-version"], {
        encoding: "utf8",
      });
      log(versionOutput.split("\n")[0].trim());
    } catch (error) {
      log(`警告：ffmpeg 可执行性校验失败（${String(error)}）`);
    }
  } finally {
    await fs.rm(workDir, { recursive: true, force: true });
  }
}

main().catch((error) => {
  process.stderr.write(`[fetch-ffmpeg] 失败：${String(error)}\n`);
  process.exitCode = 1;
});
