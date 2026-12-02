/**
 * Zpure Player —— 应用根组件（300 窄版 · 正方形封面）。
 *
 * 结构（自上而下）：
 * ```
 * ArtPanel   1:1     封面 + 悬浮标题栏 + 控制组 + 贴底 2px 进度（不含任何文字）
 * ListHead   34      歌单下拉 + 添加 + 更多
 * TrackList  flex    行高 30，只显示文件名（去扩展名）
 * Grip       8       底部拉伸把手（窗口 resizable:false，高度由它驱动）
 * ```
 *
 * 只有深色主题；浅色主题已移除。
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";

import ArtPanel from "./components/ArtPanel";
import DropOverlay from "./components/DropOverlay";
import Grip from "./components/Grip";
import ListHead from "./components/ListHead";
import Toast from "./components/Toast";
import UpdateModal from "./components/UpdateModal";
import TrackList from "./components/TrackList";
import { useCover } from "./hooks/useCover";
import { useFileDrop, type DroppedFile } from "./hooks/useFileDrop";
import { useUpdateCheck } from "./hooks/useUpdateCheck";
import { usePlayer } from "./hooks/usePlayer";
import { useStore, type StoreApi } from "./hooks/useStore";
import {
  hasTauriRuntime,
  pickAudioFiles,
  pickFolder,
  scanPaths,
} from "./storage/importer";
import { getMetadata } from "./storage/media";
import {
  dataUrlToBytes,
  onTaskbarButton,
  setTaskbarIcon,
  TASKBAR_BUTTON,
  taskbarReady,
  taskbarReset,
} from "./storage/taskbar";
import type { PlayMode, Track } from "./types";
import { createPlaceholderTrack } from "./utils/placeholderTrack";

/** toast 默认停留时长（毫秒）。 */
const TOAST_DURATION_MS = 2600;
/** 窗口尺寸记录的防抖时长（毫秒）。 */
const WINDOW_SIZE_DEBOUNCE_MS = 300;
/** 窗口固定宽度（与 tauri.conf.json 一致）。 */
const WINDOW_WIDTH = 300;

/** 应用外壳。 */
export default function App() {
  const store = useStore();

  // 窗口是 visible:false + transparent，等前端画完两帧再 show()：
  // 高度已在 Rust 侧 setup 里恢复（早于 show），这里只管显示。
  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) {
      return;
    }
    let firstFrame = 0;
    let secondFrame = 0;

    firstFrame = window.requestAnimationFrame(() => {
      secondFrame = window.requestAnimationFrame(() => {
        try {
          void getCurrentWindow()
            .show()
            .then(() => {
              // 缩略图按钮/裁剪要等窗口真的显示出来
              void taskbarReady(window.devicePixelRatio || 1);
            })
            .catch(() => {
              // 首次 show 失败不是致命问题
            });
        } catch (error) {
          console.error("显示窗口失败：", error);
        }
      });
    });

    return () => {
      window.cancelAnimationFrame(firstFrame);
      window.cancelAnimationFrame(secondFrame);
    };
  }, []);

  return <PlayerShell store={store} />;
}

interface PlayerShellProps {
  store: StoreApi;
}

function PlayerShell({ store }: PlayerShellProps) {
  const { playMode, volume } = store.settings;

  // ---------------------------------------------------------------- toast
  const [toast, setToast] = useState<string | null>(null);
  const toastTimerRef = useRef<number | null>(null);

  const showToast = useCallback((message: string) => {
    setToast(message);
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => {
      setToast(null);
      toastTimerRef.current = null;
    }, TOAST_DURATION_MS);
  }, []);

  useEffect(
    () => () => {
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
      }
    },
    [],
  );

  const handlePlaybackError = useCallback(
    (track: Track, message: string) => {
      showToast(`${message}：${track.title}`);
    },
    [showToast],
  );

  // -------------------------------------------------------------- 播放器
  const player = usePlayer({
    // 全部曲目用于「找到正在播的那首」，当前歌单用于「上一首/下一首」
    tracks: store.allTracks,
    queue: store.tracks,
    activeTrackId: store.activeTrackId,
    playMode,
    volume,
    onActiveTrackChange: store.setActiveTrack,
    onPlayModeChange: store.setPlayMode,
    onDurationResolved: store.updateTrackDuration,
    onPlaybackError: handlePlaybackError,
  });

  const coverUrl = useCover(player.currentTrack?.path ?? null);

  // ------------------------------------------------------------- 在线升级
  const { info: updateInfo } = useUpdateCheck();
  const [updateOpen, setUpdateOpen] = useState(false);

  // ------------------------------------------------------------- 标签补全
  const queriedPathsRef = useRef<Set<string>>(new Set());
  const updateTrackMeta = store.updateTrackMeta;

  const hydrateMetadata = useCallback(
    (track: Track) => {
      if (track.path === "" || queriedPathsRef.current.has(track.path)) {
        return;
      }
      queriedPathsRef.current.add(track.path);
      void getMetadata(track.path).then((meta) => {
        if (meta === null) {
          return;
        }
        updateTrackMeta(track.id, {
          title: meta.title ?? undefined,
          artist: meta.artist ?? undefined,
          album: meta.album ?? undefined,
          durationSec: meta.durationSec ?? undefined,
        });
      });
    },
    [updateTrackMeta],
  );

  const currentTrack = player.currentTrack;
  useEffect(() => {
    if (currentTrack !== null) {
      hydrateMetadata(currentTrack);
    }
  }, [currentTrack, hydrateMetadata]);

  // ------------------------------------------------------------- 任务栏
  const playerRef = useRef(player);
  useEffect(() => {
    playerRef.current = player;
  }, [player]);

  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let disposed = false;

    void onTaskbarButton((buttonId) => {
      const current = playerRef.current;
      if (buttonId === TASKBAR_BUTTON.previous) {
        current.playPrevious();
      } else if (buttonId === TASKBAR_BUTTON.playPause) {
        current.togglePlay();
      } else if (buttonId === TASKBAR_BUTTON.next) {
        current.playNext();
      }
    }).then((result) => {
      if (disposed) {
        result?.();
        return;
      }
      unlisten = result;
    });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  /**
   * 动态图标：只在「当前曲目变化」和「有/无当前曲目」之间切换时调用。
   * 暂停**不**恢复原图标（暂停不是停止）。
   */
  const currentTrackId = player.currentTrack?.id ?? null;
  useEffect(() => {
    if (!hasTauriRuntime()) {
      return;
    }
    if (currentTrackId === null) {
      void taskbarReset();
      return;
    }
    if (coverUrl === null) {
      // 没有封面就保持程序图标，别塞一个空图
      void setTaskbarIcon(null);
      return;
    }
    const bytes = dataUrlToBytes(coverUrl);
    if (bytes !== null) {
      void setTaskbarIcon(bytes);
    }
  }, [currentTrackId, coverUrl]);

  // --------------------------------------------------- 窗口尺寸记录（防抖）
  const setWindowSize = store.setWindowSize;
  const hydrated = store.hydrated;

  useEffect(() => {
    if (!hydrated) {
      return;
    }
    let timer: number | null = null;
    const record = () => {
      if (timer !== null) {
        window.clearTimeout(timer);
      }
      timer = window.setTimeout(() => {
        setWindowSize(WINDOW_WIDTH, window.innerHeight);
      }, WINDOW_SIZE_DEBOUNCE_MS);
    };
    record();
    window.addEventListener("resize", record);
    return () => {
      window.removeEventListener("resize", record);
      if (timer !== null) {
        window.clearTimeout(timer);
      }
    };
  }, [hydrated, setWindowSize]);

  // ------------------------------------------------------------- 整窗拖拽
  const { addTracks } = store;

  /**
   * 统一的导入入口：对话框、拖拽、文件夹都走这里。
   *
   * 扫描（递归 + 扩展名过滤 + 排序 + 上限）在 Rust 侧完成；
   * 这里只负责「去重计数 + 写入 + 提示」。
   */
  const runImport = useCallback(
    (paths: string[]) => {
      if (paths.length === 0) {
        return;
      }
      if (!hasTauriRuntime()) {
        showToast("浏览器预览拿不到真实路径，导入请用桌面版");
        return;
      }

      showToast("正在扫描…");
      void (async () => {
        try {
          const result = await scanPaths(paths);
          if (result.files.length === 0) {
            showToast(
              result.scanned > 0
                ? `扫描了 ${result.scanned} 个文件，没有可导入的音频`
                : "没有找到音频文件",
            );
            return;
          }

          // 同歌单内按 path 去重（大小写不敏感），并统计跳过了多少
          const existing = new Set(
            store.tracks.filter((track) => track.path !== "").map((track) => track.path.toLowerCase()),
          );
          const fresh = result.files.filter((file) => !existing.has(file.path.toLowerCase()));
          const skipped = result.files.length - fresh.length;

          if (fresh.length === 0) {
            showToast(`这 ${result.files.length} 个文件都已在当前歌单里`);
            return;
          }

          const wasEmpty = store.tracks.length === 0;
          const tracks = fresh.map((file) =>
            createPlaceholderTrack({ name: file.name, path: file.path }),
          );
          addTracks(tracks);
          for (const track of tracks) {
            hydrateMetadata(track);
          }

          // 空歌单 + 没有正在播的曲目 → 选中第一首（不自动播放）
          if (wasEmpty && store.activeTrackId === null && tracks[0] !== undefined) {
            store.setActiveTrack(tracks[0].id);
          }

          const parts = [`已添加 ${tracks.length} 首`];
          if (skipped > 0) {
            parts.push(`跳过 ${skipped} 个重复`);
          }
          if (result.truncated) {
            parts.push("超出 5000 首上限已截断");
          }
          showToast(parts.join("，"));
        } catch (error) {
          console.error("[zpure] 导入失败：", error);
          showToast(`导入失败：${String(error)}`);
        }
      })();
    },
    [addTracks, hydrateMetadata, showToast, store],
  );

  const handleAddFile = useCallback(() => {
    void (async () => {
      try {
        runImport(await pickAudioFiles());
      } catch (error) {
        console.error("[zpure] 打开文件对话框失败：", error);
        showToast("打开文件对话框失败");
      }
    })();
  }, [runImport, showToast]);

  const handleAddFolder = useCallback(() => {
    void (async () => {
      try {
        const folder = await pickFolder();
        if (folder !== null) {
          runImport([folder]);
        }
      } catch (error) {
        console.error("[zpure] 打开文件夹对话框失败：", error);
        showToast("打开文件夹对话框失败");
      }
    })();
  }, [runImport, showToast]);

  const handleDropFiles = useCallback(
    (dropped: DroppedFile[]) => {
      runImport(dropped.map((file) => file.path).filter((path) => path !== ""));
    },
    [runImport],
  );

  const { isDragging } = useFileDrop({ onDropFiles: handleDropFiles });

  // --------------------------------------------------------------- 数据派生
  const totalSeconds = useMemo(
    () =>
      store.tracks.reduce((sum, track) => sum + (track.durationSec > 0 ? track.durationSec : 0), 0),
    [store.tracks],
  );

  // --------------------------------------------------------------- 交互回调
  /** 播放模式四项循环：顺序 → 列表循环 → 单曲循环 → 随机。 */
  const handleCyclePlayMode = useCallback(() => {
    const order: PlayMode[] = ["order", "loop-all", "loop-one", "shuffle"];
    const next = order[(order.indexOf(playMode) + 1) % order.length];
    store.setPlayMode(next);
  }, [playMode, store]);

  const handleSelectTrack = useCallback(
    (track: Track) => {
      player.playTrack(track);
    },
    [player],
  );

  return (
    <div className="app-shell text-zpure-text">
      {store.loadError === null ? null : (
        <div
          role="alert"
          className="flex shrink-0 items-start gap-2 bg-zpure-accent-soft px-2.5 py-1.5 text-[10px] text-zpure-accent-strong"
        >
          <span className="shrink-0 font-medium">数据未加载：</span>
          <span className="min-w-0 break-words">{store.loadError}</span>
        </div>
      )}

      <ArtPanel
        track={player.currentTrack}
        updateVersion={updateInfo === null ? null : updateInfo.version}
        onOpenUpdate={() => {
          setUpdateOpen(true);
        }}
        coverUrl={coverUrl}
        progress={player.progress}
        isPlaying={player.isPlaying}
        isLoading={player.isLoading}
        onSeek={player.seekTo}
        onTogglePlay={player.togglePlay}
        onNext={player.playNext}
        onPrevious={player.playPrevious}
      />

      <ListHead
        playlists={store.playlists.map((playlist) => ({
          id: playlist.id,
          name: playlist.name,
          count: playlist.tracks.length,
        }))}
        activePlaylistId={store.activePlaylistId}
        playlistName={store.activePlaylist.name}
        count={store.tracks.length}
        totalSeconds={totalSeconds}
        playMode={playMode}
        onSelectPlaylist={store.setActivePlaylist}
        onCreatePlaylist={(name) => {
          store.createPlaylist(name);
        }}
        onRenamePlaylist={(name) => {
          store.renamePlaylist(store.activePlaylistId, name);
        }}
        onDeletePlaylist={() => {
          const removedName = store.activePlaylist.name;
          const removedCount = store.playlists.length;
          store.deletePlaylist(store.activePlaylistId);
          showToast(
            removedCount <= 1
              ? "已重置为默认歌单"
              : `已删除歌单「${removedName}」`,
          );
        }}
        onCyclePlayMode={handleCyclePlayMode}
        onAddFile={handleAddFile}
        onAddFolder={handleAddFolder}
      />

      <TrackList
        tracks={store.tracks}
        currentTrackId={player.currentTrack?.id ?? null}
        isPlaying={player.isPlaying}
        hydrated={store.hydrated}
        onSelect={handleSelectTrack}
      />

      <Grip
        onHeightCommitted={(height) => {
          setWindowSize(WINDOW_WIDTH, height);
        }}
      />

      {updateOpen && updateInfo !== null ? (
        <UpdateModal
          info={updateInfo}
          onClose={() => {
            setUpdateOpen(false);
          }}
        />
      ) : null}

      <DropOverlay visible={isDragging} />
      <Toast message={toast} />
    </div>
  );
}
