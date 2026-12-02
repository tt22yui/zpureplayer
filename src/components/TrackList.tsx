/**
 * 播放列表（300 窄版）：行高 30，只显示文件名（去掉扩展名）。
 *
 * 结构照设计稿：`[8px 标记位][文件名]`——标记位固定占位，
 * 当前行在标记位画跳动条，所以切歌时文字不会被推来推去。
 */
import type { Track } from "../types";
import EmptyState from "./EmptyState";

interface TrackListProps {
  /** 当前要渲染的曲目。 */
  tracks: Track[];
  currentTrackId: string | null;
  isPlaying: boolean;
  hydrated: boolean;
  onSelect: (track: Track) => void;
}

/** 三根跳动的竖条；暂停时冻结。 */
function PlayingBars({ paused }: { paused: boolean }) {
  return (
    <span className="zpure-playing-bars" data-paused={paused} aria-hidden="true">
      <span />
      <span />
      <span />
    </span>
  );
}

/**
 * 列表里显示的名字：**文件名去掉扩展名**。
 *
 * 优先用 `path` 的 basename（那才是"文件名"）；浏览器预览没有 path 时
 * 退回 `title`（它本身就是文件名去扩展名后的结果）。
 */
export function displayName(track: Track): string {
  const source = track.path !== "" ? track.path : track.title;
  const base = source.split(/[\\/]/).pop() ?? source;
  const dot = base.lastIndexOf(".");
  // dot > 0：避免把 `.gitignore` 这种整个吃掉
  return dot > 0 ? base.slice(0, dot) : base;
}

export default function TrackList({
  tracks,
  currentTrackId,
  isPlaying,
  hydrated,
  onSelect,
}: TrackListProps) {
  if (!hydrated) {
    return <div className="min-h-0 flex-1" />;
  }

  if (tracks.length === 0) {
    return (
      <div className="flex min-h-0 flex-1 flex-col">
        <EmptyState />
      </div>
    );
  }

  return (
    <div className="min-h-0 flex-1 overflow-y-auto [scrollbar-gutter:stable]">
      <div className="flex flex-col py-0.5">
        {tracks.map((track) => {
          const isCurrent = track.id === currentTrackId;
          const name = displayName(track);
          return (
            <button
              key={track.id}
              type="button"
              aria-current={isCurrent ? "true" : undefined}
              aria-label={`播放 ${name}`}
              title={name}
              onClick={() => {
                onSelect(track);
              }}
              className={[
                "flex h-[30px] w-full items-center gap-[7px] px-2.5 text-left",
                "transition-colors duration-150 focus-visible:-outline-offset-2",
                isCurrent ? "bg-zpure-accent-soft" : "hover:bg-zpure-surface-2",
              ].join(" ")}
            >
              {/* 8px 固定标记位：当前行画跳动条，其它行留白保证文字对齐 */}
              <span className="flex w-2 shrink-0 items-center justify-center">
                {isCurrent ? <PlayingBars paused={!isPlaying} /> : null}
              </span>
              <span
                className={[
                  "truncate text-[12px]",
                  isCurrent ? "text-zpure-accent-strong" : "text-zpure-text",
                ].join(" ")}
              >
                {name}
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
