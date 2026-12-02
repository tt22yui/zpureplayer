/**
 * 整窗拖拽覆盖层。
 *
 * `pointer-events-none` 是刻意的：让 drag 事件继续落到 window 上，
 * 由 App 统一处理 drop，覆盖层只负责视觉反馈。
 */
import { FolderIcon } from "./icons";

interface DropOverlayProps {
  visible: boolean;
}

export default function DropOverlay({ visible }: DropOverlayProps) {
  if (!visible) {
    return null;
  }

  return (
    <div className="pointer-events-none absolute inset-0 z-40 flex items-center justify-center bg-zpure-overlay p-8">
      <div className="flex h-full w-full flex-col items-center justify-center gap-3 rounded-xl border-2 border-dashed border-zpure-accent">
        <FolderIcon size={38} className="text-zpure-accent" />
        <p className="text-[15px] font-medium text-zpure-text">松开以添加</p>
        <p className="text-[12px] text-zpure-text-2">音频文件与文件夹都会被接收</p>
      </div>
    </div>
  );
}
