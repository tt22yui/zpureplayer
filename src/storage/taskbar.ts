/**
 * 任务栏集成（Windows）。
 *
 * - `taskbarReady`：窗口显示后调一次，加缩略图按钮 + 设裁剪矩形
 * - `setTaskbarIcon`：播放中把专辑图设为窗口图标；传 null 恢复原图标
 * - `setTaskbarPlaying`：同步缩略图「播放/暂停」按钮的图标
 * - `onTaskbarButton`：接缩略图按钮点击（1001 上一首 / 1002 播放暂停 / 1003 下一首）
 *
 * 非 Windows / 浏览器预览下全部安全空转。
 */
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** 任务栏按钮点击事件名（与 Rust 侧 `TASKBAR_BUTTON_EVENT` 一致）。 */
const TASKBAR_BUTTON_EVENT = "taskbar://button";

/** 缩略图按钮 id。 */
export const TASKBAR_BUTTON = {
  previous: 1001,
  playPause: 1002,
  next: 1003,
} as const;

/** 是否运行在 Tauri 运行时里。 */
function hasTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** 初始化结果（透传 Rust 侧的 HRESULT，便于排查/取证）。 */
export interface TaskbarReport {
  createHresult: number;
  initHresult: number;
  addButtonsHresult: number;
  clipHresult: number;
  iconHandle: number;
}

/** 窗口显示后调用一次：加缩略图按钮 + 裁剪缩略图。 */
export async function taskbarReady(scaleFactor: number): Promise<TaskbarReport | null> {
  if (!hasTauriRuntime()) {
    return null;
  }
  try {
    const report = await invoke<TaskbarReport>("taskbar_ready", { scaleFactor });
    console.info("[zpure] 任务栏就绪：", report);
    return report;
  } catch (error) {
    console.error("[zpure] 任务栏初始化失败：", error);
    return null;
  }
}

/** 恢复普通缩略图与程序图标。 */
export async function taskbarReset(): Promise<void> {
  if (!hasTauriRuntime()) {
    return;
  }
  try {
    await invoke("taskbar_reset");
  } catch (error) {
    console.error("[zpure] 任务栏重置失败：", error);
  }
}

/**
 * 把图片字节设为窗口图标；传 `null` 恢复程序原图标。
 *
 * 返回 Rust 侧 `WM_GETICON` 读回的句柄（0 = 已恢复原图标）。
 */
export async function setTaskbarIcon(bytes: Uint8Array | null): Promise<number> {
  if (!hasTauriRuntime()) {
    return 0;
  }
  try {
    // Tauri 的命令参数走 JSON，Uint8Array 需要转成普通数组
    const payload = bytes === null ? null : Array.from(bytes);
    return await invoke<number>("set_taskbar_icon", { pngBytes: payload });
  } catch (error) {
    console.error("[zpure] 设置任务栏图标失败：", error);
    return 0;
  }
}

/**
 * 同步缩略图「播放/暂停」按钮的图标（播放中显示暂停图标，否则显示播放图标）。
 *
 * 本机 shell 没有 `ITaskbarList3` 时 Rust 侧静默返回，不报错。
 */
export async function setTaskbarPlaying(playing: boolean): Promise<void> {
  if (!hasTauriRuntime()) {
    return;
  }
  try {
    await invoke("taskbar_set_playing", { playing });
  } catch (error) {
    console.error("[zpure] 同步任务栏播放状态失败：", error);
  }
}

/** 订阅缩略图按钮点击。 */
export async function onTaskbarButton(
  handler: (buttonId: number) => void,
): Promise<UnlistenFn | null> {
  if (!hasTauriRuntime()) {
    return null;
  }
  try {
    return await listen<number>(TASKBAR_BUTTON_EVENT, (event) => {
      handler(event.payload);
    });
  } catch (error) {
    console.error("[zpure] 订阅任务栏按钮失败：", error);
    return null;
  }
}

/** `data:image/...;base64,xxx` → 字节。 */
export function dataUrlToBytes(dataUrl: string): Uint8Array | null {
  const comma = dataUrl.indexOf(",");
  if (comma < 0) {
    return null;
  }
  try {
    const binary = atob(dataUrl.slice(comma + 1));
    const bytes = new Uint8Array(binary.length);
    for (let index = 0; index < binary.length; index += 1) {
      bytes[index] = binary.charCodeAt(index);
    }
    return bytes;
  } catch (error) {
    console.error("[zpure] 解析封面 base64 失败：", error);
    return null;
  }
}
