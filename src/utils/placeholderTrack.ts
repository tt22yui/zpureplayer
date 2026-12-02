/**
 * 拖入文件的占位曲目构造。
 *
 * 本轮起**不再按文件大小估算时长**：真实时长由 `<audio>` 的 `loadedmetadata`
 * 事件给出（`usePlayer` 会回写 `durationSec`）。在元数据到达之前
 * `durationSec = 0`，UI 显示 `--:--`。
 *
 * 之前那套"320 kbps 估算"会在真实播放时和 `<audio>` 的真实时长打架
 * （进度条算出来的比例是错的），所以整段删掉。
 */
import type { Track, TrackFormat } from "../types";
import { TRACK_FORMATS } from "../types";

/** 已知扩展名 → 格式。 */
const FORMAT_BY_EXTENSION: Record<string, TrackFormat> = {
  flac: "flac",
  ape: "ape",
  dsf: "dsf",
  dff: "dff",
  wma: "wma",
  mp3: "mp3",
  wav: "wav",
  m4a: "m4a",
  ogg: "ogg",
};

/** 文件名小写扩展名（不含点）；没有扩展名时返回空串。 */
function extensionOf(fileName: string): string {
  const index = fileName.lastIndexOf(".");
  if (index <= 0 || index === fileName.length - 1) {
    return "";
  }
  return fileName.slice(index + 1).toLowerCase();
}

/** 根据文件名猜格式；不认识的扩展名返回 null。 */
export function guessFormat(fileName: string): TrackFormat | null {
  return FORMAT_BY_EXTENSION[extensionOf(fileName)] ?? null;
}

/** 是否是本应用支持的音频文件。 */
export function isSupportedAudioFile(fileName: string): boolean {
  return guessFormat(fileName) !== null;
}

/** 运行时校验一个值是不是合法格式（用于读取落盘数据）。 */
export function isTrackFormat(value: unknown): value is TrackFormat {
  return typeof value === "string" && (TRACK_FORMATS as readonly string[]).includes(value);
}

/** 去掉扩展名后的标题。 */
function titleOf(fileName: string): string {
  const index = fileName.lastIndexOf(".");
  return index > 0 ? fileName.slice(0, index) : fileName;
}

/** 生成本地唯一 id。 */
function createTrackId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return `t_${crypto.randomUUID()}`;
  }
  return `t_${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`;
}

/** 构造占位曲目所需的输入。 */
export interface PlaceholderTrackInput {
  /** 文件名（带扩展名）。 */
  name: string;
  /**
   * 绝对路径。Tauri 拖放事件能拿到；纯浏览器为空串
   * （浏览器出于安全不暴露真实路径，M1 在桌面端才有意义）。
   */
  path: string;
}

/**
 * 用拖放事件拿到的元信息构造一条占位曲目。
 *
 * 时长先记 0（未知），等真正加载时由 `loadedmetadata` 覆盖。
 */
export function createPlaceholderTrack(input: PlaceholderTrackInput): Track {
  return {
    id: createTrackId(),
    path: input.path,
    title: titleOf(input.name),
    artist: "未知艺术家",
    album: "未知专辑",
    durationSec: 0,
    format: guessFormat(input.name) ?? "mp3",
  };
}
