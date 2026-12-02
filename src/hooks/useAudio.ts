/**
 * 真实音频引擎：包一个**单例 `HTMLAudioElement`**。
 *
 * 为什么是单例且在 React 树之外：`<audio>` 一旦随组件重渲染被替换，
 * 播放就会中断、`timeupdate` 也会断流。用一个模块级的元素，
 * 组件挂载/卸载都不影响正在播放的声音。
 *
 * 本 hook 只负责"接线"（事件 → 回调）和"发令"（load/play/pause/seek/音量），
 * 播放状态机在 `usePlayer` 里，避免两处都持有状态。
 */
import { useEffect, useMemo, useRef } from "react";

/** 模块级单例；首次使用时创建。 */
let sharedAudio: HTMLAudioElement | null = null;

/** 取（或创建）单例 audio 元素。 */
function element(): HTMLAudioElement {
  if (sharedAudio === null) {
    const audio = new Audio();
    audio.preload = "auto";
    sharedAudio = audio;
  }
  return sharedAudio;
}

/** 事件回调集合。 */
export interface AudioCallbacks {
  /** 播放位置变化（秒）。 */
  onTimeUpdate: (positionSec: number) => void;
  /** 元数据就绪，拿到真实时长（秒）。 */
  onLoadedMetadata: (durationSec: number) => void;
  /** 自然播放到结尾。 */
  onEnded: () => void;
  /** 解码/加载失败。 */
  onError: () => void;
  /** 播放/暂停状态变化（来自 media 事件，是权威值）。 */
  onPlayingChange: (playing: boolean) => void;
  /** 缓冲/加载态变化。 */
  onBufferingChange: (buffering: boolean) => void;
}

/** 对外暴露的操作。 */
export interface AudioApi {
  /** 换源并重新加载（会先 pause，避免上一首的 timeupdate 污染新曲目）。 */
  load: (url: string) => void;
  play: () => Promise<void>;
  pause: () => void;
  /** 跳到指定秒数（越界自动夹住）。 */
  seek: (positionSec: number) => void;
  setVolume: (volume: number) => void;
  setMuted: (muted: boolean) => void;
  /** 停止并清空源。 */
  stop: () => void;
}

export function useAudio(callbacks: AudioCallbacks): AudioApi {
  // 用 ref 持有回调，事件监听只注册一次
  const callbacksRef = useRef(callbacks);
  useEffect(() => {
    callbacksRef.current = callbacks;
  }, [callbacks]);

  useEffect(() => {
    const audio = element();

    const handleTimeUpdate = () => {
      callbacksRef.current.onTimeUpdate(audio.currentTime);
    };
    const handleLoadedMetadata = () => {
      if (Number.isFinite(audio.duration)) {
        callbacksRef.current.onLoadedMetadata(audio.duration);
      }
    };
    const handleEnded = () => {
      callbacksRef.current.onEnded();
    };
    const handleError = () => {
      callbacksRef.current.onError();
    };
    const handlePlay = () => {
      callbacksRef.current.onPlayingChange(true);
    };
    const handlePause = () => {
      callbacksRef.current.onPlayingChange(false);
    };
    const handleWaiting = () => {
      callbacksRef.current.onBufferingChange(true);
    };
    const handleCanPlay = () => {
      callbacksRef.current.onBufferingChange(false);
    };
    const handlePlaying = () => {
      callbacksRef.current.onBufferingChange(false);
    };

    audio.addEventListener("timeupdate", handleTimeUpdate);
    audio.addEventListener("loadedmetadata", handleLoadedMetadata);
    audio.addEventListener("ended", handleEnded);
    audio.addEventListener("error", handleError);
    audio.addEventListener("play", handlePlay);
    audio.addEventListener("pause", handlePause);
    audio.addEventListener("waiting", handleWaiting);
    audio.addEventListener("canplay", handleCanPlay);
    audio.addEventListener("playing", handlePlaying);

    return () => {
      audio.removeEventListener("timeupdate", handleTimeUpdate);
      audio.removeEventListener("loadedmetadata", handleLoadedMetadata);
      audio.removeEventListener("ended", handleEnded);
      audio.removeEventListener("error", handleError);
      audio.removeEventListener("play", handlePlay);
      audio.removeEventListener("pause", handlePause);
      audio.removeEventListener("waiting", handleWaiting);
      audio.removeEventListener("canplay", handleCanPlay);
      audio.removeEventListener("playing", handlePlaying);
    };
  }, []);

  return useMemo<AudioApi>(
    () => ({
      load: (url: string) => {
        const audio = element();
        // 先停再换源：否则上一首的 timeupdate 还会推过来
        audio.pause();
        audio.src = url;
        audio.load();
      },
      play: () => element().play(),
      pause: () => {
        element().pause();
      },
      seek: (positionSec: number) => {
        const audio = element();
        if (!Number.isFinite(audio.duration) || audio.duration <= 0) {
          return;
        }
        audio.currentTime = Math.min(Math.max(positionSec, 0), audio.duration);
      },
      setVolume: (volume: number) => {
        element().volume = Math.min(Math.max(volume, 0), 1);
      },
      setMuted: (muted: boolean) => {
        element().muted = muted;
      },
      stop: () => {
        const audio = element();
        audio.pause();
        audio.removeAttribute("src");
        audio.load();
      },
    }),
    [],
  );
}
