/**
 * 媒体相关的前后端桥接：转码 + 封面。
 *
 * 两个函数在**纯浏览器预览**下都有降级行为，保证 `pnpm dev` 不炸：
 * - `ensurePlayable`：原样返回路径（预览里本来也没有本地文件）
 * - `getCover`：返回 null（回退到渐变占位）
 */
import { invoke } from "@tauri-apps/api/core";

/** 是否运行在 Tauri 运行时里。 */
function hasTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/**
 * 拿到 WebView 能播的路径。
 *
 * WebView 原生可播的格式由 Rust 原样返回（零开销）；
 * ape/wma/dsd 会被预转成 `data/cache/<hash>.wav`，首次调用需要等 1-3 秒。
 */
export async function ensurePlayable(path: string): Promise<string> {
  if (!hasTauriRuntime() || path === "") {
    return path;
  }
  return await invoke<string>("ensure_playable", { path });
}

/** 读取封面 data URL；没有封面或读失败返回 null。 */
export async function getCover(path: string): Promise<string | null> {
  if (!hasTauriRuntime() || path === "") {
    return null;
  }
  try {
    return await invoke<string | null>("get_cover", { path });
  } catch (error) {
    // 封面读不到不影响播放，静默回退渐变
    console.error("[zpure] 读取封面失败：", error);
    return null;
  }
}

/** 曲目标签；字段缺失时为 null（Rust 侧不会填占位词）。 */
export interface TrackMeta {
  title: string | null;
  artist: string | null;
  album: string | null;
  durationSec: number | null;
}

/** 读取标签；文件没有标签返回 null，读失败也返回 null。 */
export async function getMetadata(path: string): Promise<TrackMeta | null> {
  if (!hasTauriRuntime() || path === "") {
    return null;
  }
  try {
    return await invoke<TrackMeta | null>("get_metadata", { path });
  } catch (error) {
    console.error("[zpure] 读取标签失败：", error);
    return null;
  }
}
