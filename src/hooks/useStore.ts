/**
 * 应用级状态：多歌单 + 设置，全部持久化到 exe 同级 `data/`。
 *
 * # 数据模型（v4）
 * ```
 * { version: 4, activePlaylistId, activeTrackId, playlists: [{ id, name, tracks }] }
 * ```
 * - `playlists` **永远非空**（至少有一个默认歌单，删光了会自动补回来）
 * - `activePlaylistId` 一定指向 `playlists` 里的某一项
 * - `activeTrackId` 可能**不在当前歌单里**：切歌单时正在播的歌继续播，
 *   但列表里不会有任何一行高亮（这是产品要求）
 *
 * # 读失败 = 停止写入
 * 版本过高时加载失败，必须把 `writesBlocked` 打开，否则第一次防抖落盘
 * 就会用空数据覆盖用户的新版文件。
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { loadData, saveData } from "../storage/persist";
import type {
  LibraryFile,
  PersistedSettings,
  PlayMode,
  Playlist,
  SettingsFile,
  Track,
} from "../types";
import { clamp } from "../utils/format";
import { isTrackFormat } from "../utils/placeholderTrack";

/** 写入防抖时长（毫秒）。 */
const SAVE_DEBOUNCE_MS = 300;
/** `playlists.json` 的版本号（与 Rust 侧 `PLAYLISTS_VERSION` 保持一致）。 */
const LIBRARY_VERSION = 4;
/** 默认歌单 id（与 Rust 侧 `DEFAULT_PLAYLIST_ID` 一致）。 */
export const DEFAULT_PLAYLIST_ID = "p_default";
/** 默认歌单名字。 */
export const DEFAULT_PLAYLIST_NAME = "默认歌单";

/** 默认设置。 */
export const DEFAULT_SETTINGS: PersistedSettings = {
  volume: 0.8,
  playMode: "order",
  window: { width: 300, height: 620 },
};

/** 一份空默认歌单。 */
function defaultPlaylist(): Playlist {
  return { id: DEFAULT_PLAYLIST_ID, name: DEFAULT_PLAYLIST_NAME, tracks: [] };
}

/** 新建歌单的 id。 */
function createPlaylistId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return `p_${crypto.randomUUID()}`;
  }
  return `p_${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
}

/** `useStore` 对外接口。 */
export interface StoreApi {
  hydrated: boolean;
  loadError: string | null;
  /** 全部歌单（永远非空）。 */
  playlists: Playlist[];
  /** 当前选中的歌单 id。 */
  activePlaylistId: string;
  /** 当前选中的歌单对象。 */
  activePlaylist: Playlist;
  /** 当前歌单的曲目（= activePlaylist.tracks）。 */
  tracks: Track[];
  /** 跨歌单的全部曲目，用于按 id 找"正在播放的那首"。 */
  allTracks: Track[];
  activeTrackId: string | null;
  settings: PersistedSettings;
  dataPath: string | null;

  /** 往**当前歌单**追加曲目（按 path 去重，空 path 时按 id）。 */
  addTracks: (tracks: Track[]) => void;
  setActiveTrack: (trackId: string | null) => void;
  updateTrackDuration: (trackId: string, durationSec: number) => void;
  updateTrackMeta: (
    trackId: string,
    meta: { title?: string; artist?: string; album?: string; durationSec?: number },
  ) => void;

  /** 切歌单。 */
  setActivePlaylist: (playlistId: string) => void;
  /** 新建歌单并切过去，返回新 id；空名回退成「歌单 N」。 */
  createPlaylist: (name?: string) => string;
  /** 重命名；空白名忽略。 */
  renamePlaylist: (playlistId: string, name: string) => void;
  /** 删除；删的是当前歌单就切到相邻，删光了自动补默认歌单。 */
  deletePlaylist: (playlistId: string) => void;

  setVolume: (volume: number) => void;
  setPlayMode: (playMode: PlayMode) => void;
  setWindowSize: (width: number, height: number) => void;
}

/** 运行时校验单条曲目。 */
function parseTrack(value: unknown): Track | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const record = value as Record<string, unknown>;
  if (typeof record.id !== "string" || typeof record.title !== "string") {
    return null;
  }
  const duration =
    typeof record.durationSec === "number" &&
    Number.isFinite(record.durationSec) &&
    record.durationSec > 0
      ? record.durationSec
      : 0;

  return {
    id: record.id,
    path: typeof record.path === "string" ? record.path : "",
    title: record.title,
    artist: typeof record.artist === "string" ? record.artist : "未知艺术家",
    album: typeof record.album === "string" ? record.album : "未知专辑",
    durationSec: duration,
    format: isTrackFormat(record.format) ? record.format : "mp3",
  };
}

/** 运行时校验 `playlists.json`（v4）。 */
function parseLibraryFile(value: unknown): LibraryFile | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const record = value as Record<string, unknown>;
  if (!Array.isArray(record.playlists)) {
    return null;
  }

  const playlists: Playlist[] = [];
  for (const [index, raw] of record.playlists.entries()) {
    if (typeof raw !== "object" || raw === null) {
      continue;
    }
    const entry = raw as Record<string, unknown>;
    const tracks: Track[] = [];
    if (Array.isArray(entry.tracks)) {
      for (const rawTrack of entry.tracks) {
        const track = parseTrack(rawTrack);
        if (track !== null) {
          tracks.push(track);
        }
      }
    }
    playlists.push({
      id: typeof entry.id === "string" && entry.id !== "" ? entry.id : `p_${index + 1}`,
      name: typeof entry.name === "string" && entry.name.trim() !== "" ? entry.name : `歌单 ${index + 1}`,
      tracks,
    });
  }

  if (playlists.length === 0) {
    playlists.push(defaultPlaylist());
  }

  const requestedPlaylist =
    typeof record.activePlaylistId === "string" ? record.activePlaylistId : "";
  const activePlaylistId = playlists.some((playlist) => playlist.id === requestedPlaylist)
    ? requestedPlaylist
    : playlists[0].id;

  return {
    version: LIBRARY_VERSION,
    activePlaylistId,
    activeTrackId: typeof record.activeTrackId === "string" ? record.activeTrackId : null,
    playlists,
  };
}

/** 运行时校验 `settings.json`，缺失/非法的字段回落到默认值。 */
function parseSettingsFile(value: unknown): PersistedSettings {
  if (typeof value !== "object" || value === null) {
    return DEFAULT_SETTINGS;
  }
  const record = value as Record<string, unknown>;

  const playMode: PlayMode =
    record.playMode === "order" ||
    record.playMode === "loop-all" ||
    record.playMode === "loop-one" ||
    record.playMode === "shuffle"
      ? record.playMode
      : DEFAULT_SETTINGS.playMode;

  const volume =
    typeof record.volume === "number" && Number.isFinite(record.volume)
      ? clamp(record.volume, 0, 1)
      : DEFAULT_SETTINGS.volume;

  const rawWindow = record.window;
  const windowRecord =
    typeof rawWindow === "object" && rawWindow !== null ? (rawWindow as Record<string, unknown>) : {};
  const width =
    typeof windowRecord.width === "number" && Number.isFinite(windowRecord.width)
      ? Math.round(windowRecord.width)
      : DEFAULT_SETTINGS.window.width;
  const height =
    typeof windowRecord.height === "number" && Number.isFinite(windowRecord.height)
      ? Math.round(windowRecord.height)
      : DEFAULT_SETTINGS.window.height;

  return { volume, playMode, window: { width, height } };
}

/** 去重用的 key：优先真实路径，浏览器预览没路径时退化到 id。 */
function dedupeKey(track: Track): string {
  return track.path === "" ? `id:${track.id}` : `path:${track.path.toLowerCase()}`;
}

export function useStore(): StoreApi {
  const [hydrated, setHydrated] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [playlists, setPlaylists] = useState<Playlist[]>(() => [defaultPlaylist()]);
  const [activePlaylistId, setActivePlaylistIdState] = useState<string>(DEFAULT_PLAYLIST_ID);
  const [activeTrackId, setActiveTrackIdState] = useState<string | null>(null);
  const [settings, setSettings] = useState<PersistedSettings>(DEFAULT_SETTINGS);
  const [dataPath, setDataPath] = useState<string | null>(null);
  const loggedPathRef = useRef(false);

  /** 读失败时禁止写入：否则会用空数据覆盖用户的新版文件。 */
  const writesBlocked = loadError !== null;

  const reportPath = useCallback((path: string | null) => {
    if (path === null || loggedPathRef.current) {
      return;
    }
    loggedPathRef.current = true;
    setDataPath(path);
    console.info("[zpure] 数据已落盘：", path);
  }, []);

  // ------------------------------------------------------------ 首次加载
  useEffect(() => {
    let cancelled = false;

    async function hydrate(): Promise<void> {
      const [libraryResult, settingsResult] = await Promise.all([
        loadData<unknown>("playlists"),
        loadData<unknown>("settings"),
      ]);
      if (cancelled) {
        return;
      }

      if (!libraryResult.ok) {
        console.error("[zpure] playlists.json 读取失败，已停止写入：", libraryResult.error);
        setLoadError(libraryResult.error);
      } else if (libraryResult.value !== null) {
        const library = parseLibraryFile(libraryResult.value);
        if (library !== null) {
          setPlaylists(library.playlists);
          setActivePlaylistIdState(library.activePlaylistId);
          const exists = library.playlists.some((playlist) =>
            playlist.tracks.some((track) => track.id === library.activeTrackId),
          );
          setActiveTrackIdState(exists ? library.activeTrackId : null);
        }
      }

      if (!settingsResult.ok) {
        console.error("[zpure] settings.json 读取失败：", settingsResult.error);
        setLoadError((previous) => previous ?? settingsResult.error);
      } else {
        setSettings(parseSettingsFile(settingsResult.value));
      }

      setHydrated(true);
    }

    void hydrate();
    return () => {
      cancelled = true;
    };
  }, []);

  // ------------------------------------------------------- 变更后防抖落盘
  useEffect(() => {
    if (!hydrated || writesBlocked) {
      return;
    }
    const timer = window.setTimeout(() => {
      const payload: LibraryFile = {
        version: LIBRARY_VERSION,
        activePlaylistId,
        activeTrackId,
        playlists,
      };
      void saveData("playlists", payload).then(reportPath);
    }, SAVE_DEBOUNCE_MS);
    return () => {
      window.clearTimeout(timer);
    };
  }, [hydrated, writesBlocked, activePlaylistId, activeTrackId, playlists, reportPath]);

  useEffect(() => {
    if (!hydrated || writesBlocked) {
      return;
    }
    const timer = window.setTimeout(() => {
      const payload: SettingsFile = { version: 1, ...settings };
      void saveData("settings", payload).then(reportPath);
    }, SAVE_DEBOUNCE_MS);
    return () => {
      window.clearTimeout(timer);
    };
  }, [hydrated, writesBlocked, settings, reportPath]);

  // ------------------------------------------------------------ 派生数据
  const activePlaylist = useMemo(() => {
    return playlists.find((playlist) => playlist.id === activePlaylistId) ?? playlists[0];
  }, [playlists, activePlaylistId]);

  const allTracks = useMemo(
    () => playlists.flatMap((playlist) => playlist.tracks),
    [playlists],
  );

  // ------------------------------------------------------------ 曲目动作
  const addTracks = useCallback((incoming: Track[]) => {
    if (incoming.length === 0) {
      return;
    }
    setPlaylists((previous) =>
      previous.map((playlist) => {
        if (playlist.id !== activePlaylistId) {
          return playlist;
        }
        const seen = new Set(playlist.tracks.map(dedupeKey));
        const merged = [...playlist.tracks];
        for (const track of incoming) {
          const key = dedupeKey(track);
          if (!seen.has(key)) {
            seen.add(key);
            merged.push(track);
          }
        }
        return merged.length === playlist.tracks.length ? playlist : { ...playlist, tracks: merged };
      }),
    );
  }, [activePlaylistId]);

  const setActiveTrack = useCallback((trackId: string | null) => {
    setActiveTrackIdState(trackId);
  }, []);

  /** 时长回写：跨歌单按 id 找（同一首歌可能出现在多个歌单里，id 不重复）。 */
  const updateTrackDuration = useCallback((trackId: string, durationSec: number) => {
    if (!Number.isFinite(durationSec) || durationSec <= 0) {
      return;
    }
    setPlaylists((previous) =>
      previous.map((playlist) => {
        let changed = false;
        const tracks = playlist.tracks.map((track) => {
          if (track.id !== trackId || Math.abs(track.durationSec - durationSec) <= 0.5) {
            return track;
          }
          changed = true;
          return { ...track, durationSec };
        });
        return changed ? { ...playlist, tracks } : playlist;
      }),
    );
  }, []);

  const updateTrackMeta = useCallback(
    (
      trackId: string,
      meta: { title?: string; artist?: string; album?: string; durationSec?: number },
    ) => {
      setPlaylists((previous) =>
        previous.map((playlist) => {
          let changed = false;
          const tracks = playlist.tracks.map((track) => {
            if (track.id !== trackId) {
              return track;
            }
            const title = meta.title ?? track.title;
            const artist = meta.artist ?? track.artist;
            const album = meta.album ?? track.album;

            // 标签时长只做"占位"：已有真实时长的曲目保持不动
            const shouldFillDuration =
              meta.durationSec !== undefined &&
              Number.isFinite(meta.durationSec) &&
              meta.durationSec > 0 &&
              track.durationSec === 0;
            const durationSec = shouldFillDuration ? meta.durationSec! : track.durationSec;

            if (
              title === track.title &&
              artist === track.artist &&
              album === track.album &&
              durationSec === track.durationSec
            ) {
              return track;
            }
            changed = true;
            return { ...track, title, artist, album, durationSec };
          });
          return changed ? { ...playlist, tracks } : playlist;
        }),
      );
    },
    [],
  );

  // ------------------------------------------------------------ 歌单动作
  const setActivePlaylist = useCallback((playlistId: string) => {
    setActivePlaylistIdState(playlistId);
  }, []);

  const createPlaylist = useCallback((name?: string): string => {
    const id = createPlaylistId();
    setPlaylists((previous) => [
      ...previous,
      { id, name: name?.trim() || `歌单 ${previous.length + 1}`, tracks: [] },
    ]);
    setActivePlaylistIdState(id);
    return id;
  }, []);

  const renamePlaylist = useCallback((playlistId: string, name: string) => {
    const trimmed = name.trim();
    if (trimmed === "") {
      return;
    }
    setPlaylists((previous) =>
      previous.map((playlist) =>
        playlist.id === playlistId && playlist.name !== trimmed
          ? { ...playlist, name: trimmed }
          : playlist,
      ),
    );
  }, []);

  const deletePlaylist = useCallback((playlistId: string) => {
    setPlaylists((previous) => {
      if (previous.length <= 1) {
        // 最后一个：换成新的空默认歌单，而不是"一个都不剩"
        const fresh = defaultPlaylist();
        setActivePlaylistIdState(fresh.id);
        setActiveTrackIdState(null);
        return [fresh];
      }

      const index = previous.findIndex((playlist) => playlist.id === playlistId);
      if (index < 0) {
        return previous;
      }
      const removed = previous[index];
      const remaining = previous.filter((playlist) => playlist.id !== playlistId);
      // 删的是当前歌单 → 切到相邻（优先后一个）
      const neighbour = remaining[Math.min(index, remaining.length - 1)];
      setActivePlaylistIdState((current) =>
        current === removed.id ? neighbour.id : current,
      );
      // 正在播的歌如果就在这个歌单里，停止播放
      const removedTrackIds = new Set(removed.tracks.map((track) => track.id));
      setActiveTrackIdState((current) =>
        current !== null && removedTrackIds.has(current) ? null : current,
      );
      return remaining;
    });
  }, []);

  // ------------------------------------------------------------ 设置动作
  const setVolume = useCallback((volume: number) => {
    setSettings((previous) => ({ ...previous, volume: clamp(volume, 0, 1) }));
  }, []);

  const setPlayMode = useCallback((playMode: PlayMode) => {
    setSettings((previous) => ({ ...previous, playMode }));
  }, []);

  const setWindowSize = useCallback((width: number, height: number) => {
    setSettings((previous) => {
      const nextWidth = Math.round(width);
      const nextHeight = Math.round(height);
      if (previous.window.width === nextWidth && previous.window.height === nextHeight) {
        return previous;
      }
      return { ...previous, window: { width: nextWidth, height: nextHeight } };
    });
  }, []);

  return useMemo(
    () => ({
      hydrated,
      loadError,
      playlists,
      activePlaylistId: activePlaylist.id,
      activePlaylist,
      tracks: activePlaylist.tracks,
      allTracks,
      activeTrackId,
      settings,
      dataPath,
      addTracks,
      setActiveTrack,
      updateTrackDuration,
      updateTrackMeta,
      setActivePlaylist,
      createPlaylist,
      renamePlaylist,
      deletePlaylist,
      setVolume,
      setPlayMode,
      setWindowSize,
    }),
    [
      hydrated,
      loadError,
      playlists,
      activePlaylist,
      allTracks,
      activeTrackId,
      settings,
      dataPath,
      addTracks,
      setActiveTrack,
      updateTrackDuration,
      updateTrackMeta,
      setActivePlaylist,
      createPlaylist,
      renamePlaylist,
      deletePlaylist,
      setVolume,
      setPlayMode,
      setWindowSize,
    ],
  );
}
