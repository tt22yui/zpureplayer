/**
 * 在线升级的前后端桥接。
 *
 * 非 Tauri 环境（浏览器预览）下全部静默降级：查更新返回 null，其余调用直接 no-op。
 */
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getVersion } from "@tauri-apps/api/app";

/** 新版本信息（Rust 侧 `UpdateInfo` 的 camelCase 投影）。 */
export interface UpdateInfo {
  version: string;
  current: string;
  notes: string;
  size: number;
  pubDate: string;
}

/** 下载进度阶段。 */
export type UpdatePhase = "download" | "verify" | "launch" | "error";

/** `update:progress` 事件载荷。 */
export interface UpdateProgress {
  phase: UpdatePhase;
  copied: number;
  total: number;
}

/** 是否运行在 Tauri 运行时里。 */
export function hasTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** 当前版本（来自 tauri.conf.json 的 version）。 */
export async function currentVersion(): Promise<string> {
  if (!hasTauriRuntime()) {
    return "0.1.1";
  }
  try {
    return await getVersion();
  } catch (error) {
    console.warn("[zpure] 取版本号失败：", error);
    return "0.0.0";
  }
}

/** 查更新；没有新版本返回 null，网络/清单问题抛错（调用方静默）。 */
export async function checkUpdate(current: string): Promise<UpdateInfo | null> {
  if (!hasTauriRuntime()) {
    return null;
  }
  return await invoke<UpdateInfo | null>("check_update", { current });
}

/** 下载新版本（进度走 `update:progress`）。 */
export async function startUpdate(current: string): Promise<void> {
  if (!hasTauriRuntime()) {
    return;
  }
  await invoke("start_update", { current });
}

/** 替换并重启（本进程会退出）。 */
export async function applyUpdate(): Promise<void> {
  if (!hasTauriRuntime()) {
    return;
  }
  await invoke("apply_update_and_restart");
}

/** 只重启，不替换。 */
export async function restartApp(): Promise<void> {
  if (!hasTauriRuntime()) {
    return;
  }
  await invoke("restart_app");
}

/** 订阅下载进度。 */
export async function onUpdateProgress(
  handler: (progress: UpdateProgress) => void,
): Promise<UnlistenFn | null> {
  if (!hasTauriRuntime()) {
    return null;
  }
  try {
    return await listen<UpdateProgress>("update:progress", (event) => {
      handler(event.payload);
    });
  } catch (error) {
    console.warn("[zpure] 订阅更新进度失败：", error);
    return null;
  }
}

/** 字节数 → `11.6 MB`。 */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return "";
  }
  const mb = bytes / 1024 / 1024;
  return mb >= 1 ? `${mb.toFixed(1)} MB` : `${Math.max(1, Math.round(bytes / 1024))} KB`;
}
