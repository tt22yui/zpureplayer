/**
 * 单例播放进度条（贴在封面最底部的 2px 通栏）。
 *
 * 交互：
 * - 鼠标按下即跳到该位置，拖动跟随指针；
 * - 键盘：←/→ 步进 5%，Home/End 跳到两端；
 * - `role="slider"` + aria-value* 保证屏幕阅读器可用。
 *
 * 只有一种外观：2px 细条，轨道白色 22%，已播段 accent。
 * （旧的"默认/hero 双变体 + 圆形把手"随音量条一起删掉了。）
 */
import { useCallback, useRef, useState } from "react";
import type { KeyboardEvent as ReactKeyboardEvent, PointerEvent as ReactPointerEvent } from "react";

import { clamp, toPercentText } from "../utils/format";

interface ProgressBarProps {
  /** 当前值，0..1。 */
  value: number;
  /** 用户拖动 / 点击时回调，参数为 0..1。 */
  onSeek: (ratio: number) => void;
  /** 无障碍名称。 */
  ariaLabel: string;
  /** 无障碍数值文案，如 `1:23 / 4:05`。 */
  ariaValueText?: string;
  /** 只读（无当前曲目时）。 */
  disabled?: boolean;
  /** 外层额外类名（用于定位）。 */
  className?: string;
}

export default function ProgressBar({
  value,
  onSeek,
  ariaLabel,
  ariaValueText,
  disabled = false,
  className = "",
}: ProgressBarProps) {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const [isDragging, setIsDragging] = useState(false);
  const safeValue = clamp(value, 0, 1);

  /** 把指针位置换算成 0..1 的比例。 */
  const ratioFromPointer = useCallback((clientX: number): number => {
    const track = trackRef.current;
    if (track === null) {
      return 0;
    }
    const rect = track.getBoundingClientRect();
    if (rect.width <= 0) {
      return 0;
    }
    return clamp((clientX - rect.left) / rect.width, 0, 1);
  }, []);

  const handlePointerDown = useCallback(
    (event: ReactPointerEvent<HTMLDivElement>) => {
      if (disabled) {
        return;
      }
      event.preventDefault();
      event.currentTarget.setPointerCapture(event.pointerId);
      setIsDragging(true);
      onSeek(ratioFromPointer(event.clientX));
    },
    [disabled, onSeek, ratioFromPointer],
  );

  const handlePointerMove = useCallback(
    (event: ReactPointerEvent<HTMLDivElement>) => {
      if (!isDragging || disabled) {
        return;
      }
      onSeek(ratioFromPointer(event.clientX));
    },
    [disabled, isDragging, onSeek, ratioFromPointer],
  );

  const handlePointerUp = useCallback((event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    setIsDragging(false);
  }, []);

  const handleKeyDown = useCallback(
    (event: ReactKeyboardEvent<HTMLDivElement>) => {
      if (disabled) {
        return;
      }
      switch (event.key) {
        case "ArrowLeft":
          event.preventDefault();
          onSeek(clamp(safeValue - 0.05, 0, 1));
          break;
        case "ArrowRight":
          event.preventDefault();
          onSeek(clamp(safeValue + 0.05, 0, 1));
          break;
        case "Home":
          event.preventDefault();
          onSeek(0);
          break;
        case "End":
          event.preventDefault();
          onSeek(1);
          break;
        default:
          break;
      }
    },
    [disabled, onSeek, safeValue],
  );

  return (
    <div
      role="slider"
      aria-label={ariaLabel}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(safeValue * 100)}
      aria-valuetext={ariaValueText ?? toPercentText(safeValue)}
      aria-disabled={disabled}
      tabIndex={disabled ? -1 : 0}
      data-dragging={isDragging}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onPointerCancel={handlePointerUp}
      onKeyDown={handleKeyDown}
      className={[
        // 这里**不能**写死 relative：调用方传进来的定位类（例如 absolute inset-x-0 bottom-0）
        // 会和它冲突，谁生效取决于 Tailwind 生成顺序（absolute 在前，relative 在后），
        // 结果是进度条掉进普通流里、跑到封面顶部变成一条 1px 亮线。
        "group flex h-3 items-end",
        disabled ? "cursor-default" : "cursor-pointer",
        className,
      ].join(" ")}
    >
      <div
        ref={trackRef}
        className="relative h-[2px] w-full bg-white/22 transition-all duration-150 group-hover:h-[4px] group-data-[dragging=true]:h-[4px]"
      >
        <div
          className="absolute inset-y-0 left-0 bg-zpure-accent"
          style={{ width: `${safeValue * 100}%` }}
        />
      </div>
    </div>
  );
}
