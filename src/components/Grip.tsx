/**
 * 底部 8px 拉伸把手。
 *
 * 窗口本身是 `resizable: false`（避免出现任何系统边框热区、也避免拖上边缘改高度），
 * 高度完全由这里驱动：按下记起点 → 移动算高度 → rAF 节流调 `setSize`。
 *
 * 用 `screenY` 而不是 `clientY`：窗口高度变化会让 clientY 的基准跟着变，
 * 用 clientY 会形成正反馈（越拖越快/抖动）。
 */
import { useCallback, useRef } from "react";
import type { PointerEvent as ReactPointerEvent } from "react";
import { LogicalSize } from "@tauri-apps/api/dpi";
import { getCurrentWindow } from "@tauri-apps/api/window";

/** 窗口固定宽度（与 tauri.conf.json 一致）。 */
const WINDOW_WIDTH = 300;
/** 最小高度。 */
const MIN_HEIGHT = 420;
/** 距离屏幕工作区底部至少留出的像素。 */
const BOTTOM_MARGIN = 40;

interface GripProps {
  /** 拖动结束时回调一次最终高度（用于落盘）。 */
  onHeightCommitted: (height: number) => void;
}

/** 屏幕可用高度（CSS 像素）。 */
function maxHeight(): number {
  return Math.max(MIN_HEIGHT, window.screen.availHeight - BOTTOM_MARGIN);
}

/** 是否运行在 Tauri 运行时里。 */
function hasTauriRuntime(): boolean {
  return "__TAURI_INTERNALS__" in window;
}

export default function Grip({ onHeightCommitted }: GripProps) {
  const dragRef = useRef<{ startScreenY: number; startHeight: number } | null>(null);
  const heightRef = useRef(0);
  const frameRef = useRef(0);

  /** 应用新高度（rAF 节流，一帧只发一次 setSize）。 */
  const applyHeight = useCallback((rawHeight: number) => {
    const height = Math.round(
      Math.min(Math.max(rawHeight, MIN_HEIGHT), maxHeight()),
    );
    heightRef.current = height;
    if (frameRef.current !== 0) {
      return;
    }
    frameRef.current = window.requestAnimationFrame(() => {
      frameRef.current = 0;
      if (!hasTauriRuntime()) {
        return;
      }
      void getCurrentWindow()
        .setSize(new LogicalSize(WINDOW_WIDTH, heightRef.current))
        .catch((error: unknown) => {
          console.error("调整窗口高度失败：", error);
        });
    });
  }, []);

  const handlePointerDown = useCallback((event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) {
      return;
    }
    event.preventDefault();
    dragRef.current = { startScreenY: event.screenY, startHeight: window.innerHeight };
    heightRef.current = window.innerHeight;
    event.currentTarget.setPointerCapture(event.pointerId);
  }, []);

  const handlePointerMove = useCallback(
    (event: ReactPointerEvent<HTMLDivElement>) => {
      const drag = dragRef.current;
      if (drag === null) {
        return;
      }
      // 把手在底部：鼠标往下拖 → 变高
      applyHeight(drag.startHeight + (event.screenY - drag.startScreenY));
    },
    [applyHeight],
  );

  const handlePointerUp = useCallback(
    (event: ReactPointerEvent<HTMLDivElement>) => {
      if (dragRef.current === null) {
        return;
      }
      dragRef.current = null;
      if (event.currentTarget.hasPointerCapture(event.pointerId)) {
        event.currentTarget.releasePointerCapture(event.pointerId);
      }
      onHeightCommitted(heightRef.current || window.innerHeight);
    },
    [onHeightCommitted],
  );

  return (
    <div
      role="separator"
      aria-orientation="horizontal"
      aria-label="拖动调整窗口高度"
      title="拖动调整高度"
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onPointerCancel={handlePointerUp}
      className="flex h-2 shrink-0 cursor-ns-resize items-center justify-center bg-zpure-bg"
    >
      <span aria-hidden="true" className="h-0.5 w-[26px] rounded-full bg-zpure-border" />
    </div>
  );
}
