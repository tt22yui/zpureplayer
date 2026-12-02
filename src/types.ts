/**
 * 全局类型定义。
 *
 * 数据模型（v4）：多歌单。`{ version, activePlaylistId, activeTrackId, playlists[] }`
 * 每个歌单自带 `tracks`（曲目本体内嵌，重启后原样恢复）。
 */

/** 音频格式标签。 */
export type TrackFormat =
  | "flac"
  | "ape"
  | "dsf"
  | "dff"
  | "wma"
  | "mp3"
  | "wav"
  | "m4a"
  | "ogg";

/** 全部受支持的格式（用于运行时校验落盘数据）。 */
export const TRACK_FORMATS: readonly TrackFormat[] = [
  "flac",
  "ape",
  "dsf",
  "dff",
  "wma",
  "mp3",
  "wav",
  "m4a",
  "ogg",
];

/** 一首曲目（随播放列表一起持久化）。 */
export interface Track {
  /** 稳定 id，用于当前行高亮与队列定位。 */
  id: string;
  /** 文件绝对路径；纯浏览器预览为空串。 */
  path: string;
  title: string;
  artist: string;
  album: string;
  /** 时长（秒）；0 表示未知，UI 显示 `--:--`。 */
  durationSec: number;
  format: TrackFormat;
}

/** 一个歌单。 */
export interface Playlist {
  id: string;
  name: string;
  tracks: Track[];
}

/** `playlists.json`（历史文件名）的结构 —— v4 起是多歌单。 */
export interface LibraryFile {
  version: number;
  /** 当前选中的歌单 id（一定指向 `playlists` 里的某一项）。 */
  activePlaylistId: string;
  /** 当前播放曲目 id；没有在播放时为 null。可能不在当前歌单里（切歌单时会这样）。 */
  activeTrackId: string | null;
  playlists: Playlist[];
}

/** 播放模式（与 `settings.json` 的 `playMode` 一一对应）。 */
export type PlayMode = "order" | "loop-all" | "loop-one" | "shuffle";

/** 落盘的设置项（浅色主题已移除，只有深色）。 */
export interface PersistedSettings {
  /** 音量 0..1。 */
  volume: number;
  /** 播放模式。 */
  playMode: PlayMode;
  /** 窗口尺寸（内容区，CSS 像素）。 */
  window: {
    width: number;
    height: number;
  };
}

/** `settings.json` 的文件结构。 */
export interface SettingsFile extends PersistedSettings {
  version: number;
}
