/**
 * 标题栏里的「有新版本」按钮。
 *
 * 只在查到新版本时由 TitleBar 渲染；图标是「向下箭头 + 托盘」（下载语义），
 * hover 底色与相邻的最小化按钮一致（`hover:bg-white/15`）。
 */
import { DownloadIcon } from "./icons";

interface UpdateButtonProps {
  /** 新版本号，用于 aria-label 与 title。 */
  version: string;
  onClick: () => void;
}

export default function UpdateButton({ version, onClick }: UpdateButtonProps) {
  return (
    <button
      type="button"
      aria-label={`发现新版本 v${version}`}
      title={`发现新版本 v${version}`}
      onClick={onClick}
      className="flex size-7 items-center justify-center rounded-md text-white/80 transition-colors duration-150 hover:bg-white/15 hover:text-white"
    >
      <DownloadIcon size={13} />
    </button>
  );
}
