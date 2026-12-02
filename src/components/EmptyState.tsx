/**
 * 列表区空态：虚线拖拽区。
 *
 * 只有一种形态（搜索框已随窄版布局移除）。
 */
import { DropletIcon } from "./icons";

export default function EmptyState() {
  return (
    <div className="flex flex-1 items-center justify-center px-4 py-6">
      <div className="flex w-full flex-col items-center gap-1.5 rounded-xl border-2 border-dashed border-zpure-border px-4 py-8">
        <DropletIcon size={22} className="text-zpure-accent" />
        {/* 300 窄窗必须锁死不折行 */}
        <p className="mt-1 whitespace-nowrap text-[12px] font-medium text-zpure-text">
          把音频拖进来
        </p>
        <p className="whitespace-nowrap text-[10px] text-zpure-text-2">
          FLAC / APE / WMA / DSD / MP3
        </p>
      </div>
    </div>
  );
}
