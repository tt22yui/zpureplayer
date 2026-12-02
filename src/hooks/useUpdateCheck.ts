/**
 * 更新检查：启动 3 秒后查一次，之后每 6 小时一次。
 *
 * 失败**完全静默**（只 console.warn）——用户没点任何按钮，不该被 toast 打扰。
 */
import { useCallback, useEffect, useRef, useState } from "react";

import { checkUpdate, currentVersion, hasTauriRuntime, type UpdateInfo } from "../storage/update";

/** 首次检查延迟：等界面画完、音频初始化完再说。 */
const FIRST_DELAY_MS = 3000;
/** 轮询间隔：6 小时。 */
const INTERVAL_MS = 6 * 60 * 60 * 1000;

interface UseUpdateCheckResult {
  /** 有新版本时的信息；null 表示没有（或还没查到）。 */
  info: UpdateInfo | null;
  /** 手动再查一次（重试用）。 */
  recheck: () => void;
  /** 清掉提示（下载完成后用）。 */
  clear: () => void;
}

export function useUpdateCheck(): UseUpdateCheckResult {
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  const runningRef = useRef(false);

  const run = useCallback(async () => {
    if (!hasTauriRuntime() || runningRef.current) {
      return;
    }
    runningRef.current = true;
    try {
      const version = await currentVersion();
      const found = await checkUpdate(version);
      if (found !== null) {
        setInfo(found);
      }
    } catch (error) {
      // 网络不通 / 仓库还没建：静默
      console.warn("[zpure] 检查更新失败（静默）：", error);
    } finally {
      runningRef.current = false;
    }
  }, []);

  useEffect(() => {
    if (!hasTauriRuntime()) {
      return;
    }
    const first = window.setTimeout(() => {
      void run();
    }, FIRST_DELAY_MS);
    const timer = window.setInterval(() => {
      void run();
    }, INTERVAL_MS);
    return () => {
      window.clearTimeout(first);
      window.clearInterval(timer);
    };
  }, [run]);

  return { info, recheck: () => void run(), clear: () => setInfo(null) };
}
