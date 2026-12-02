/**
 * 封面区（1:1 铺满窗口宽度，300×300）。
 *
 * 自下而上：
 * 1. 封面（有图 <img>，无图渐变 + 音符）；
 * 2. 底部 88px 渐变遮罩；
 * 3. 悬浮标题栏（最小化 / 关闭）——**不再有主题按钮**；
 * 4. 控制组（上一首 / 播放 / 下一首），浮在图上；
 * 5. 最底 2px 进度条。
 *
 * 这一区**不显示任何文字**：用户明确要求播放器上不出现文件名和其他歌曲信息。
 */
import type { Track } from "../types";
import ProgressBar from "./ProgressBar";
import TitleBar from "./TitleBar";
import { MusicNoteIcon, NextIcon, PauseIcon, PlayIcon, PreviousIcon, SpinnerIcon } from "./icons";

interface ArtPanelProps {
  track: Track | null;
  /** 有新版本时的版本号；null 表示不显示升级按钮。 */
  updateVersion: string | null;
  onOpenUpdate: () => void;
  /** 封面 data URL；null 时回退渐变 + 音符。 */
  coverUrl: string | null;
  progress: number;
  isPlaying: boolean;
  isLoading: boolean;
  onSeek: (ratio: number) => void;
  onTogglePlay: () => void;
  onNext: () => void;
  onPrevious: () => void;
}

/** 图上控制按钮：白色，hover 变亮。 */
const CTRL_BUTTON_CLASS =
  "flex size-8 items-center justify-center rounded-full text-white/80 transition-colors duration-150 hover:bg-white/12 hover:text-white disabled:cursor-default disabled:opacity-40";

export default function ArtPanel({
  track,
  updateVersion,
  onOpenUpdate,
  coverUrl,
  progress,
  isPlaying,
  isLoading,
  onSeek,
  onTogglePlay,
  onNext,
  onPrevious,
}: ArtPanelProps) {
  const disabled = track === null;

  return (
    <section
      data-tauri-drag-region
      className="relative aspect-square w-full shrink-0 overflow-hidden"
    >
      {/* 封面 */}
      {coverUrl === null ? (
        <>
          <div
            data-tauri-drag-region
            className="absolute inset-0 bg-[radial-gradient(120%_100%_at_25%_0%,#2f5678_0%,#1b3149_45%,#101a26_100%)]"
          />
          <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
            <MusicNoteIcon size={34} className="text-white/35" />
          </div>
        </>
      ) : (
        <img
          data-tauri-drag-region
          src={coverUrl}
          alt=""
          aria-hidden="true"
          className="absolute inset-0 h-full w-full object-cover"
        />
      )}

      {/* 底部遮罩：保证白色控制键在浅色封面上也看得清 */}
      <div className="pointer-events-none absolute inset-x-0 bottom-0 h-[88px] bg-[linear-gradient(transparent,rgba(8,10,14,0.82))]" />

      <TitleBar updateVersion={updateVersion} onOpenUpdate={onOpenUpdate} />

      {/* 控制组（贴底 3px 上沿） */}
      <div className="absolute inset-x-0 bottom-[3px] z-10 flex h-11 items-center justify-center gap-[26px]">
        <button
          type="button"
          aria-label="上一首"
          title="上一首"
          aria-disabled={disabled || undefined}
          onClick={onPrevious}
          disabled={disabled}
          className={CTRL_BUTTON_CLASS}
        >
          <PreviousIcon size={17} />
        </button>

        <button
          type="button"
          aria-label={isLoading ? "正在准备播放" : isPlaying ? "暂停" : "播放"}
          title={isLoading ? "正在准备播放" : isPlaying ? "暂停" : "播放"}
          aria-disabled={disabled || undefined}
          aria-busy={isLoading || undefined}
          onClick={onTogglePlay}
          disabled={disabled}
          className="flex size-9 items-center justify-center rounded-full bg-zpure-accent text-zpure-on-accent transition-opacity duration-150 hover:opacity-90 disabled:cursor-default disabled:opacity-40"
        >
          {isLoading ? (
            <SpinnerIcon size={14} />
          ) : isPlaying ? (
            <PauseIcon size={14} />
          ) : (
            <PlayIcon size={14} />
          )}
        </button>

        <button
          type="button"
          aria-label="下一首"
          title="下一首"
          aria-disabled={disabled || undefined}
          onClick={onNext}
          disabled={disabled}
          className={CTRL_BUTTON_CLASS}
        >
          <NextIcon size={17} />
        </button>
      </div>

      {/* 贴底 2px 进度条 */}
      <ProgressBar
        value={progress}
        onSeek={onSeek}
        ariaLabel="播放进度"
        disabled={disabled}
        className="absolute inset-x-0 bottom-0 z-10"
      />
    </section>
  );
}
