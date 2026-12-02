/**
 * 数据持久化适配层。
 *
 * 两种运行形态：
 * - **Tauri**：走 Rust 侧 `load_data` / `save_data`，落盘到 exe 同级 `data/`；
 * - **纯浏览器**（`pnpm dev` 预览）：回退到 `localStorage`，key 前缀 `zpure.dev.`。
 *
 * 读失败必须能被调用方区分出来：**"没有数据"和"版本不兼容读不了"是两件完全不同的事**。
 * 前者用默认值继续跑，后者必须停止写入，否则会把用户的新版数据覆盖成旧结构。
 */
import { invoke } from "@tauri-apps/api/core";

/** 与 Rust 侧 `DataKind` 对应的取值。 */
export type DataKind = "playlists" | "settings";

/** 读取结果：区分「没有数据」与「读失败」。 */
export type LoadResult<T> =
  | { ok: true; value: T | null }
  | { ok: false; error: string };

/** 浏览器回退时的 key 前缀。 */
const DEV_STORAGE_PREFIX = "zpure.dev.";

/** 是否运行在 Tauri 运行时里。 */
function hasTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** 浏览器回退用的 storage key。 */
function devStorageKey(kind: DataKind): string {
  return `${DEV_STORAGE_PREFIX}${kind}`;
}

/**
 * 读取并反序列化数据。
 *
 * @returns `{ ok: true, value: null }` 表示首次启动没有文件；
 *          `{ ok: false }` 表示读到了但读不了（例如数据版本过高），**此时禁止写入**。
 */
export async function loadData<T>(kind: DataKind): Promise<LoadResult<T>> {
  if (hasTauriRuntime()) {
    let raw: string | null;
    try {
      raw = await invoke<string | null>("load_data", { kind });
    } catch (error) {
      // Rust 侧的 version 检查会走到这里：必须向上暴露，不能当"没有数据"
      return { ok: false, error: error instanceof Error ? error.message : String(error) };
    }
    if (raw === null) {
      return { ok: true, value: null };
    }
    try {
      return { ok: true, value: JSON.parse(raw) as T };
    } catch (error) {
      return { ok: false, error: `解析 ${kind} 数据失败：${String(error)}` };
    }
  }

  // 浏览器回退：坏数据当没有，避免预览环境被一次手改卡死
  let raw: string | null;
  try {
    raw = window.localStorage.getItem(devStorageKey(kind));
  } catch (error) {
    return { ok: false, error: `读取 localStorage 失败：${String(error)}` };
  }
  if (raw === null) {
    return { ok: true, value: null };
  }
  try {
    return { ok: true, value: JSON.parse(raw) as T };
  } catch {
    return { ok: true, value: null };
  }
}

/**
 * 序列化并写入数据。
 *
 * @returns 实际落盘位置（Tauri 下是绝对路径，浏览器下是 `localStorage:<key>`）；失败返回 `null`。
 */
export async function saveData(kind: DataKind, value: unknown): Promise<string | null> {
  let json: string;
  try {
    json = JSON.stringify(value);
  } catch (error) {
    console.error(`[zpure] ${kind} 数据序列化失败：`, error);
    return null;
  }

  if (hasTauriRuntime()) {
    try {
      return await invoke<string>("save_data", { kind, json });
    } catch (error) {
      console.error(`[zpure] 写入 ${kind} 失败：`, error);
      return null;
    }
  }

  try {
    const key = devStorageKey(kind);
    window.localStorage.setItem(key, json);
    return `localStorage:${key}`;
  } catch (error) {
    console.error(`[zpure] 写入 ${kind}（localStorage 回退）失败：`, error);
    return null;
  }
}
