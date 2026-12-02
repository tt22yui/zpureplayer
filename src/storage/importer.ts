/**
 * 导入：文件对话框 + 目录递归扫描。
 *
 * 扫描在 Rust 侧（`scan_paths`），因为 WebView 拿不到真实路径。
 * 浏览器预览下两个入口都返回空，由 UI 提示"仅桌面版支持"。
 */
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

/** 扫描结果里的一个文件。 */
export interface ScannedFile {
  path: string;
  name: string;
}

/** 扫描结果。 */
export interface ScanResult {
  files: ScannedFile[];
  truncated: boolean;
  scanned: number;
}

/** 是否运行在 Tauri 运行时里。 */
export function hasTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/**
 * 把一批路径（文件或目录）展开成音频文件清单。
 *
 * 目录会递归、跳过系统/隐藏目录、按文件名排序、上限 5000 首。
 */
export async function scanPaths(paths: string[]): Promise<ScanResult> {
  if (!hasTauriRuntime() || paths.length === 0) {
    return { files: [], truncated: false, scanned: 0 };
  }
  return await invoke<ScanResult>("scan_paths", { paths });
}

/** 弹出"选择文件"对话框，返回选中的路径。 */
export async function pickAudioFiles(): Promise<string[]> {
  if (!hasTauriRuntime()) {
    return [];
  }
  const selected = await open({
    multiple: true,
    directory: false,
    title: "选择音频文件",
    filters: [
      {
        name: "音频文件",
        extensions: [
          "mp3",
          "flac",
          "wav",
          "m4a",
          "ogg",
          "oga",
          "opus",
          "aac",
          "ape",
          "wma",
          "dsf",
          "dff",
          "tak",
          "wv",
        ],
      },
    ],
  });
  if (selected === null) {
    return [];
  }
  return Array.isArray(selected) ? selected : [selected];
}

/** 弹出"选择文件夹"对话框，返回目录路径（取消时 null）。 */
export async function pickFolder(): Promise<string | null> {
  if (!hasTauriRuntime()) {
    return null;
  }
  const selected = await open({
    multiple: false,
    directory: true,
    title: "选择音乐文件夹",
  });
  if (selected === null) {
    return null;
  }
  return Array.isArray(selected) ? (selected[0] ?? null) : selected;
}
