/**
 * 通用格式化与数值工具。
 * 保持无副作用、纯函数，方便测试与复用。
 */

/**
 * 把秒数格式化为 `m:ss`（超过 1 小时则为 `h:mm:ss`）。
 *
 * @param totalSeconds 时长（秒），非法值按 0 处理。
 */
export function formatDuration(totalSeconds: number): string {
  const safe = Number.isFinite(totalSeconds) ? Math.max(0, Math.floor(totalSeconds)) : 0;
  const hours = Math.floor(safe / 3600);
  const minutes = Math.floor((safe % 3600) / 60);
  const seconds = safe % 60;
  const paddedSeconds = seconds.toString().padStart(2, "0");

  if (hours > 0) {
    return `${hours}:${minutes.toString().padStart(2, "0")}:${paddedSeconds}`;
  }
  return `${minutes}:${paddedSeconds}`;
}

/**
 * 时长未知（`0` 或非法值）时显示 `--:--`，否则等同 [`formatDuration`]。
 *
 * 曲目时长在 M1 之前是估算值；Tauri 拖放拿不到文件大小时就是未知。
 */
export function formatDurationOrUnknown(totalSeconds: number): string {
  if (!Number.isFinite(totalSeconds) || totalSeconds <= 0) {
    return "--:--";
  }
  return formatDuration(totalSeconds);
}

/** 把 `value` 夹在 `[min, max]` 区间内；NaN 归一到 `min`。 */
export function clamp(value: number, min: number, max: number): number {
  if (Number.isNaN(value)) {
    return min;
  }
  return Math.min(Math.max(value, min), max);
}

/** 百分比字符串（用于 aria-valuetext）。 */
export function toPercentText(ratio: number): string {
  return `${Math.round(clamp(ratio, 0, 1) * 100)}%`;
}
