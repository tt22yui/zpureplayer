#!/usr/bin/env node
/**
 * 打便携版 zip（Windows x64）。
 *
 * 为什么不用 `tauri build` 自带的 bundle：
 * 产品只出"绿色版"，`bundle.active` 已经关掉，CLI 不会再帮我们
 * 把 ffmpeg 边车拷到 exe 旁边——所以这里**显式**复制，避免运行期找不到边车。
 *
 * 产物：`release/ZpurePlayer-win64-v{version}.zip`，内含
 *   ZpurePlayer.exe / ffmpeg.exe / LICENSE / README.md
 *
 * 不引入第三方依赖：zip 结构很简单（stored/deflate + central directory），
 * 用 node:zlib 足够。
 */

import fs from "node:fs/promises";
import path from "node:path";
import zlib from "node:zlib";
import { fileURLToPath } from "node:url";

const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
const PROJECT_ROOT = path.resolve(SCRIPT_DIR, "..");
const RELEASE_DIR = path.join(PROJECT_ROOT, "release");

/** 打包清单：zip 内文件名 → 源文件绝对路径。 */
const ENTRIES = [
  {
    name: "ZpurePlayer.exe",
    source: path.join(PROJECT_ROOT, "src-tauri", "target", "release", "zpure-player.exe"),
  },
  {
    name: "ffmpeg.exe",
    source: path.join(
      PROJECT_ROOT,
      "src-tauri",
      "binaries",
      "ffmpeg-x86_64-pc-windows-msvc.exe",
    ),
  },
  { name: "LICENSE", source: path.join(PROJECT_ROOT, "LICENSE") },
  { name: "README.md", source: path.join(PROJECT_ROOT, "README.md") },
];

const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let index = 0; index < 256; index += 1) {
    let value = index;
    for (let bit = 0; bit < 8; bit += 1) {
      value = (value & 1) !== 0 ? 0xedb88320 ^ (value >>> 1) : value >>> 1;
    }
    table[index] = value >>> 0;
  }
  return table;
})();

/** CRC32；优先用 Node 内置实现，没有则回落到查表法。 */
function crc32(buffer) {
  if (typeof zlib.crc32 === "function") {
    return zlib.crc32(buffer) >>> 0;
  }
  let crc = 0xffffffff;
  for (let index = 0; index < buffer.length; index += 1) {
    crc = CRC_TABLE[(crc ^ buffer[index]) & 0xff] ^ (crc >>> 8);
  }
  return (crc ^ 0xffffffff) >>> 0;
}

/** 把 Date 转成 zip 使用的 DOS 时间/日期。 */
function toDosDateTime(date) {
  const time =
    ((date.getHours() & 0x1f) << 11) |
    ((date.getMinutes() & 0x3f) << 5) |
    (Math.floor(date.getSeconds() / 2) & 0x1f);
  const day =
    (((date.getFullYear() - 1980) & 0x7f) << 9) |
    (((date.getMonth() + 1) & 0x0f) << 5) |
    (date.getDate() & 0x1f);
  return { time, day };
}

/** 打印带前缀的日志。 */
function log(message) {
  process.stdout.write(`[package-portable] ${message}\n`);
}

/** 读取文件并确认存在。 */
async function readRequired(filePath) {
  try {
    const stat = await fs.stat(filePath);
    if (!stat.isFile()) {
      throw new Error(`不是普通文件：${filePath}`);
    }
    return await fs.readFile(filePath);
  } catch (error) {
    throw new Error(
      `缺少打包输入：${path.relative(PROJECT_ROOT, filePath)}\n` +
        `  请先执行 \`npm run tauri build -- --no-bundle\` 与 \`npm run fetch:ffmpeg\`。\n` +
        `  原始错误：${String(error)}`,
    );
  }
}

/** 生成 zip 的完整字节。 */
function buildZip(files) {
  const { time, day } = toDosDateTime(new Date());
  const localParts = [];
  const centralParts = [];
  let offset = 0;

  for (const file of files) {
    const nameBytes = Buffer.from(file.name, "utf8");
    const deflated = zlib.deflateRawSync(file.data, { level: 6 });
    const checksum = crc32(file.data);

    // ---- local file header (30 bytes + name)
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0); // 签名
    local.writeUInt16LE(20, 4); // 解压所需版本
    local.writeUInt16LE(0x0800, 6); // bit 11：文件名 UTF-8
    local.writeUInt16LE(8, 8); // 压缩方法：deflate
    local.writeUInt16LE(time, 10);
    local.writeUInt16LE(day, 12);
    local.writeUInt32LE(checksum, 14);
    local.writeUInt32LE(deflated.length, 18);
    local.writeUInt32LE(file.data.length, 22);
    local.writeUInt16LE(nameBytes.length, 26);
    local.writeUInt16LE(0, 28); // extra 长度

    localParts.push(local, nameBytes, deflated);

    // ---- central directory record (46 bytes + name)
    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(20, 4); // version made by
    central.writeUInt16LE(20, 6); // version needed
    central.writeUInt16LE(0x0800, 8);
    central.writeUInt16LE(8, 10);
    central.writeUInt16LE(time, 12);
    central.writeUInt16LE(day, 14);
    central.writeUInt32LE(checksum, 16);
    central.writeUInt32LE(deflated.length, 20);
    central.writeUInt32LE(file.data.length, 24);
    central.writeUInt16LE(nameBytes.length, 28);
    central.writeUInt16LE(0, 30); // extra
    central.writeUInt16LE(0, 32); // comment
    central.writeUInt16LE(0, 34); // disk start
    central.writeUInt16LE(0, 36); // internal attrs
    central.writeUInt32LE(0, 38); // external attrs
    central.writeUInt32LE(offset, 42); // local header 偏移

    centralParts.push(central, nameBytes);

    offset += local.length + nameBytes.length + deflated.length;
  }

  const centralDirectory = Buffer.concat(centralParts);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(0, 4);
  end.writeUInt16LE(0, 6);
  end.writeUInt16LE(files.length, 8);
  end.writeUInt16LE(files.length, 10);
  end.writeUInt32LE(centralDirectory.length, 12);
  end.writeUInt32LE(offset, 16);
  end.writeUInt16LE(0, 20);

  return Buffer.concat([...localParts, centralDirectory, end]);
}

async function main() {
  const packageJson = JSON.parse(
    await fs.readFile(path.join(PROJECT_ROOT, "package.json"), "utf8"),
  );
  const version = packageJson.version ?? "0.0.0";

  const files = [];
  for (const entry of ENTRIES) {
    const data = await readRequired(entry.source);
    log(`加入 ${entry.name}（${(data.length / (1024 * 1024)).toFixed(1)} MB）`);
    files.push({ name: entry.name, data });
  }

  await fs.mkdir(RELEASE_DIR, { recursive: true });
  // 只产出这一个 zip：先清掉旧的，避免目录里堆多个版本
  for (const existing of await fs.readdir(RELEASE_DIR)) {
    if (existing.toLowerCase().endsWith(".zip")) {
      await fs.rm(path.join(RELEASE_DIR, existing), { force: true });
    }
  }

  const zip = buildZip(files);
  const outputPath = path.join(RELEASE_DIR, `ZpurePlayer-win64-v${version}.zip`);
  await fs.writeFile(outputPath, zip);

  log(`完成：${path.relative(PROJECT_ROOT, outputPath)}`);
  log(`大小：${(zip.length / (1024 * 1024)).toFixed(1)} MB`);
  log(`内含：${files.map((file) => file.name).join(" / ")}`);
}

main().catch((error) => {
  process.stderr.write(`[package-portable] 失败：${String(error)}\n`);
  process.exitCode = 1;
});
