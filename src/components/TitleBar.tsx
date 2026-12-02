/**
 * 浮在封面上的透明标题栏（只有最小化 / 关闭）。
 *
 * 浅色主题已移除，底衬恒为封面（深色或专辑图），所以图标固定白色。
 * 拖动由封面区上的 `data-tauri-drag-region` 承担。
 */
import { getCurrentWindow } from "@tauri-apps/api/window";

import UpdateButton from "./UpdateButton";
import { CloseIcon, MinimizeIcon } from "./icons";

/** 在 Tauri 运行时里取出当前窗口（浏览器预览下会抛错，捕获掉）。 */
async function runWindowAction(
  action: (appWindow: ReturnType<typeof getCurrentWindow>) => Promise<void>,
  failureMessage: string,
): Promise<void> {
  try {
    await action(getCurrentWindow());
  } catch (error) {
    console.error(failureMessage, error);
  }
}

const BUTTON_CLASS =
  "flex size-7 items-center justify-center rounded-md text-white/80 transition-colors duration-150 hover:bg-white/15 hover:text-white";

interface TitleBarProps {
  /** 有新版本时的版本号；null 表示不显示升级按钮。 */
  updateVersion: string | null;
  onOpenUpdate: () => void;
}

export default function TitleBar({ updateVersion, onOpenUpdate }: TitleBarProps) {
  return (
    <div
      data-tauri-drag-region
      className="absolute inset-x-0 top-0 z-20 flex h-[34px] items-center justify-end pr-1.5"
    >
      <div className="flex items-center gap-0.5">
        {updateVersion === null ? null : (
          <UpdateButton version={updateVersion} onClick={onOpenUpdate} />
        )}

        <button
          type="button"
          aria-label="最小化"
          title="最小化"
          onClick={() => {
            void runWindowAction(
              (appWindow) => appWindow.minimize(),
              "最小化窗口失败（非 Tauri 环境下属预期）：",
            );
          }}
          className={BUTTON_CLASS}
        >
          <MinimizeIcon size={12} />
        </button>

        <button
          type="button"
          aria-label="关闭"
          title="关闭"
          onClick={() => {
            void runWindowAction(
              (appWindow) => appWindow.close(),
              "关闭窗口失败（非 Tauri 环境下属预期）：",
            );
          }}
          className={`${BUTTON_CLASS} hover:bg-zpure-danger hover:text-white`}
        >
          <CloseIcon size={12} />
        </button>
      </div>
    </div>
  );
}
