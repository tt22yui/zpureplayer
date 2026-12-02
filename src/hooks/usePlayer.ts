/**
 * 播放状态机（真播放）。
 *
 * # 职责划分
 * - `useAudio`：包 `<audio>` 单例，负责"发令"与事件接线；
 * - 本 hook：决定**放什么、下一首是谁**，并把 media 事件翻译成 UI 状态；
 * - `useStore`：持有曲目列表与 `activeTrackId`（可持久化）。
 *
 * # 为什么队列从外部传入
 * 上一版把队列存在 hook 内部，清空列表后播放器还拿着过期队列继续"下一首"。
 * 现在队列恒等于外部列表，删歌/清空后自然失效。
 *
 * # 转码
 * `ensure_playable` 是异步的（ape/wma/dsd 首次要等 1-3 秒），
 * 用 `requestRef` 做请求序号，切歌太快时丢弃过期结果，避免串音。
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";

import { ensurePlayable } from "../storage/media";
import type { PlayMode, Track } from "../types";
import { clamp } from "../utils/format";
import { useAudio } from "./useAudio";

/** 上一首的「重播当前曲」阈值：播放超过 3 秒按上一首会先回到开头。 */
const RESTART_THRESHOLD_SECONDS = 3;

/** 播放器受控参数。 */
export interface PlaybackOptions {
  /**
   * **全部**曲目（跨歌单），只用于按 id 找到"正在播放的那首"。
   * 切歌单时正在播的歌可能不在新歌单里，此时它仍要能找到、继续播。
   */
  tracks: Track[];
  /** 当前歌单的曲目 —— 上一首/下一首、自动续播都基于它。 */
  queue: Track[];
  /** 当前曲目 id（真源在 store，可持久化）。 */
  activeTrackId: string | null;
  /** 当前播放模式。 */
  playMode: PlayMode;
  /** 音量 0..1。 */
  volume: number;
  /** 切歌回调（写回 store）。 */
  onActiveTrackChange: (trackId: string | null) => void;
  /** 播放模式变更回调（写回 settings）。 */
  onPlayModeChange: (playMode: PlayMode) => void;
  /** 拿到真实时长后回写曲目（覆盖按大小估算的兜底值）。 */
  onDurationResolved: (trackId: string, durationSec: number) => void;
  /** 播放失败（解码错误 / 转码失败）。 */
  onPlaybackError: (track: Track, message: string) => void;
}

/** `usePlayer` 对外暴露的接口。 */
export interface PlayerApi {
  currentTrack: Track | null;
  isPlaying: boolean;
  /** 转码 / 缓冲中（播放按钮显示 loading）。 */
  isLoading: boolean;
  positionSec: number;
  progress: number;
  playTrack: (track: Track) => void;
  togglePlay: () => void;
  playNext: () => void;
  playPrevious: () => void;
  seekTo: (ratio: number) => void;
  toggleShuffle: () => void;
  cycleRepeat: () => void;
}

/** 在 `[0, length)` 里挑一个不等于 `excludeIndex` 的随机下标。 */
function pickRandomIndex(length: number, excludeIndex: number): number {
  if (length <= 1) {
    return 0;
  }
  const candidate = Math.floor(Math.random() * length);
  return candidate === excludeIndex ? (candidate + 1) % length : candidate;
}

export function usePlayer({
  tracks,
  queue,
  activeTrackId,
  playMode,
  volume,
  onActiveTrackChange,
  onPlayModeChange,
  onDurationResolved,
  onPlaybackError,
}: PlaybackOptions): PlayerApi {
  const [isPlaying, setIsPlaying] = useState(false);
  const [isLoading, setIsLoading] = useState(false);
  const [positionSec, setPositionSec] = useState(0);

  // ---- 用 ref 保存"最新的外部值"，供事件回调读取，避免它们进依赖数组
  const tracksRef = useRef(tracks);
  const queueRef = useRef(queue);
  const activeIdRef = useRef(activeTrackId);
  const playModeRef = useRef(playMode);
  const callbacksRef = useRef({ onActiveTrackChange, onDurationResolved, onPlaybackError });

  useEffect(() => {
    tracksRef.current = tracks;
  }, [tracks]);
  useEffect(() => {
    queueRef.current = queue;
  }, [queue]);
  useEffect(() => {
    activeIdRef.current = activeTrackId;
  }, [activeTrackId]);
  useEffect(() => {
    playModeRef.current = playMode;
  }, [playMode]);
  useEffect(() => {
    callbacksRef.current = { onActiveTrackChange, onDurationResolved, onPlaybackError };
  }, [onActiveTrackChange, onDurationResolved, onPlaybackError]);

  /** 换源后是否自动开始播（用户点行/自动下一首 = true；启动恢复 = false）。 */
  const autoPlayRef = useRef(false);
  /** 加载请求序号：切歌太快时丢弃过期结果。 */
  const requestRef = useRef(0);

  /** 当前曲目：在**全部**曲目里找（可能不属于当前歌单）。 */
  const currentTrack = useMemo(() => {
    if (activeTrackId === null) {
      return null;
    }
    return tracks.find((track) => track.id === activeTrackId) ?? null;
  }, [tracks, activeTrackId]);

  /** 跳到队列里的第 index 首。 */
  const moveTo = useCallback((index: number, autoPlay: boolean) => {
    const list = queueRef.current;
    if (index < 0 || index >= list.length) {
      return;
    }
    autoPlayRef.current = autoPlay;
    callbacksRef.current.onActiveTrackChange(list[index].id);
  }, []);

  // ------------------------------------------------------------ media 回调
  const handleTimeUpdate = useCallback((nextPosition: number) => {
    setPositionSec(nextPosition);
  }, []);

  const handleLoadedMetadata = useCallback((durationSec: number) => {
    const trackId = activeIdRef.current;
    if (trackId !== null && Number.isFinite(durationSec) && durationSec > 0) {
      callbacksRef.current.onDurationResolved(trackId, durationSec);
    }
  }, []);

  const handlePlayingChange = useCallback((playing: boolean) => {
    setIsPlaying(playing);
  }, []);

  const handleBufferingChange = useCallback((buffering: boolean) => {
    setIsLoading(buffering);
  }, []);

  const handleError = useCallback(() => {
    const trackId = activeIdRef.current;
    const track = tracksRef.current.find((item) => item.id === trackId) ?? null;
    setIsPlaying(false);
    setIsLoading(false);
    // 失败就停在这一首，不自动跳下一首——否则整列表会连环失败
    if (track !== null) {
      callbacksRef.current.onPlaybackError(track, "这个文件播不了");
    }
  }, []);

  const handleEnded = useCallback(() => {
    const list = queueRef.current;
    const index = list.findIndex((item) => item.id === activeIdRef.current);
    const mode = playModeRef.current;

    if (mode === "loop-one") {
      // 单曲循环：源不动，直接回到 0 再播
      restartRef.current();
      return;
    }
    if (mode === "shuffle") {
      moveTo(pickRandomIndex(list.length, index), true);
      return;
    }
    if (index >= 0 && index + 1 < list.length) {
      moveTo(index + 1, true);
      return;
    }
    if (mode === "loop-all" && list.length > 0) {
      moveTo(0, true);
      return;
    }
    setIsPlaying(false);
  }, [moveTo]);

  const audio = useAudio({
    onTimeUpdate: handleTimeUpdate,
    onLoadedMetadata: handleLoadedMetadata,
    onEnded: handleEnded,
    onError: handleError,
    onPlayingChange: handlePlayingChange,
    onBufferingChange: handleBufferingChange,
  });

  /**
   * `handleEnded` 里要"重播当前曲"，但它定义在 `audio` 之前。
   * 用一个 ref 打通（audio 的 API 引用本身是稳定的）。
   */
  const restartRef = useRef<() => void>(() => {});
  useEffect(() => {
    restartRef.current = () => {
      audio.seek(0);
      void audio.play().catch(() => {});
    };
  }, [audio]);

  // -------------------------------------------------------- 切歌 → 换源
  useEffect(() => {
    // 用全部曲目找：切歌单后当前曲目可能已经不在新歌单里，但必须继续播
    const track = tracksRef.current.find((item) => item.id === activeTrackId) ?? null;

    if (track === null) {
      audio.stop();
      setPositionSec(0);
      setIsPlaying(false);
      setIsLoading(false);
      return;
    }

    setPositionSec(0);
    setIsLoading(true);
    const requestId = ++requestRef.current;

    void (async () => {
      try {
        // ape/wma/dsd 会在这里被预转成 wav；可播格式直接返回原路径
        const playablePath = await ensurePlayable(track.path);
        if (requestRef.current !== requestId) {
          return;
        }
        audio.load(convertFileSrc(playablePath));
        if (autoPlayRef.current) {
          autoPlayRef.current = false;
          await audio.play().catch(() => {
            // 自动播放被拦截 / 解码失败：错误由 media 的 error 事件处理
          });
        }
      } catch (error) {
        if (requestRef.current !== requestId) {
          return;
        }
        setIsLoading(false);
        callbacksRef.current.onPlaybackError(track, String(error));
      }
    })();
  }, [activeTrackId, audio]);

  // ------------------------------------------------------------ 音量同步
  useEffect(() => {
    audio.setVolume(volume);
    audio.setMuted(volume <= 0.001);
  }, [audio, volume]);

  // ------------------------------------------------------------ 外部动作
  const playTrack = useCallback(
    (track: Track) => {
      autoPlayRef.current = true;
      if (track.id === activeIdRef.current) {
        // 已经是当前曲目：重头播
        audio.seek(0);
        void audio.play().catch(() => {});
        return;
      }
      callbacksRef.current.onActiveTrackChange(track.id);
    },
    [audio],
  );

  const togglePlay = useCallback(() => {
    if (currentTrack === null) {
      const list = queueRef.current;
      if (list.length === 0) {
        return;
      }
      moveTo(0, true);
      return;
    }
    if (isPlaying) {
      audio.pause();
      return;
    }
    void audio.play().catch(() => {});
  }, [audio, currentTrack, isPlaying, moveTo]);

  const playNext = useCallback(() => {
    const list = queueRef.current;
    if (list.length === 0) {
      return;
    }
    const index = list.findIndex((item) => item.id === activeIdRef.current);
    const mode = playModeRef.current;

    if (mode === "shuffle") {
      moveTo(pickRandomIndex(list.length, index), true);
      return;
    }
    if (index >= 0 && index + 1 < list.length) {
      moveTo(index + 1, true);
      return;
    }
    if (mode === "loop-all") {
      moveTo(0, true);
      return;
    }
    // order 模式到最后一首：停
    audio.pause();
  }, [audio, moveTo]);

  const playPrevious = useCallback(() => {
    const list = queueRef.current;
    if (list.length === 0) {
      return;
    }
    // 播放超过 3 秒：先回到本曲开头
    if (positionSec > RESTART_THRESHOLD_SECONDS) {
      audio.seek(0);
      return;
    }
    const index = list.findIndex((item) => item.id === activeIdRef.current);
    const mode = playModeRef.current;

    if (mode === "shuffle") {
      moveTo(pickRandomIndex(list.length, index), true);
      return;
    }
    if (index > 0) {
      moveTo(index - 1, true);
      return;
    }
    if (mode === "loop-all" && list.length > 0) {
      moveTo(list.length - 1, true);
      return;
    }
    audio.seek(0);
  }, [audio, moveTo, positionSec]);

  const seekTo = useCallback(
    (ratio: number) => {
      const duration = currentTrack?.durationSec ?? 0;
      if (duration <= 0) {
        return;
      }
      audio.seek(clamp(ratio, 0, 1) * duration);
    },
    [audio, currentTrack],
  );

  const toggleShuffle = useCallback(() => {
    onPlayModeChange(playMode === "shuffle" ? "order" : "shuffle");
  }, [onPlayModeChange, playMode]);

  const cycleRepeat = useCallback(() => {
    const next: PlayMode =
      playMode === "loop-all" ? "loop-one" : playMode === "loop-one" ? "order" : "loop-all";
    onPlayModeChange(next);
  }, [onPlayModeChange, playMode]);

  const duration = currentTrack?.durationSec ?? 0;
  const progress = duration <= 0 ? 0 : clamp(positionSec / duration, 0, 1);

  return useMemo(
    () => ({
      currentTrack,
      isPlaying,
      isLoading,
      positionSec,
      progress,
      playTrack,
      togglePlay,
      playNext,
      playPrevious,
      seekTo,
      toggleShuffle,
      cycleRepeat,
    }),
    [
      currentTrack,
      isPlaying,
      isLoading,
      positionSec,
      progress,
      playTrack,
      togglePlay,
      playNext,
      playPrevious,
      seekTo,
      toggleShuffle,
      cycleRepeat,
    ],
  );
}
