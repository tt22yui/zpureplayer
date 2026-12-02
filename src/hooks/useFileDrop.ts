/**
 * 整窗文件拖放。
 *
 * 两条通路，按运行环境二选一：
 * - **Tauri**：必须用 `onDragDropEvent`。Tauri 默认 `dragDropEnabled: true` 会
 *   拦截原生文件拖放，WebView 里的 DOM `drop` 事件**根本不会触发**；
 *   而且只有这条通路能拿到**绝对路径**（M1 播放的唯一依据）。
 * - **纯浏览器**：退回 DOM 拖拽事件。浏览器出于安全不暴露真实路径，`path` 一律为空串。
 */
import { useEffect, useRef, useState } from "react";

/** 一个被拖入的文件。 */
export interface DroppedFile {
  /** 文件名（带扩展名）。 */
  name: string;
  /** 绝对路径；浏览器下为空串。 */
  path: string;
  /** 字节数；浏览器下直接有，Tauri 下需要额外探测（传 null）。 */
  sizeBytes: number | null;
}

interface UseFileDropOptions {
  /** 用户松开文件时回调（已按扩展名过滤由调用方负责）。 */
  onDropFiles: (files: DroppedFile[]) => void;
}

/** 是否运行在 Tauri 运行时里。 */
function hasTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** 从路径里取文件名（同时兼容 / 与 \\）。 */
function baseName(path: string): string {
  const normalized = path.replace(/\\/g, "/");
  const index = normalized.lastIndexOf("/");
  return index >= 0 ? normalized.slice(index + 1) : normalized;
}

/**
 * 监听整窗拖放。
 *
 * @returns `isDragging` 用于渲染全屏覆盖层。
 */
export function useFileDrop({ onDropFiles }: UseFileDropOptions): { isDragging: boolean } {
  const [isDragging, setIsDragging] = useState(false);

  // 用 ref 持有回调，避免每次渲染都重新注册监听
  const onDropRef = useRef(onDropFiles);
  useEffect(() => {
    onDropRef.current = onDropFiles;
  }, [onDropFiles]);

  // ------------------------------------------------ Tauri：原生拖放（带路径）
  useEffect(() => {
    if (!hasTauriRuntime()) {
      return;
    }
    let disposed = false;
    let unlisten: (() => void) | null = null;

    void (async () => {
      try {
        const { getCurrentWebview } = await import("@tauri-apps/api/webview");
        const stop = await getCurrentWebview().onDragDropEvent((event) => {
          const payload = event.payload as { type?: string; paths?: string[] };
          switch (payload.type) {
            case "enter":
            case "over":
              setIsDragging(true);
              break;
            case "leave":
              setIsDragging(false);
              break;
            case "drop": {
              setIsDragging(false);
              const paths = payload.paths ?? [];
              if (paths.length === 0) {
                return;
              }
              onDropRef.current(
                paths.map((path) => ({ path, name: baseName(path), sizeBytes: null })),
              );
              break;
            }
            default:
              break;
          }
        });
        if (disposed) {
          stop();
        } else {
          unlisten = stop;
        }
      } catch (error) {
        console.error("[zpure] 注册原生文件拖放失败，将无法通过拖拽导入：", error);
      }
    })();

    return () => {
      disposed = true;
      if (unlisten !== null) {
        unlisten();
      }
    };
  }, []);

  // -------------------------------------------- 浏览器：DOM 拖放（无路径）
  useEffect(() => {
    if (hasTauriRuntime()) {
      return;
    }

    let depth = 0;

    /** 只关心「拖的是文件」，拖选文字时不弹层。 */
    const carriesFiles = (event: DragEvent): boolean => {
      const types = event.dataTransfer?.types;
      return types !== undefined && Array.from(types).includes("Files");
    };

    const handleDragEnter = (event: DragEvent) => {
      if (!carriesFiles(event)) {
        return;
      }
      // 必须 preventDefault，否则浏览器会尝试打开文件
      event.preventDefault();
      depth += 1;
      setIsDragging(true);
    };

    const handleDragOver = (event: DragEvent) => {
      if (!carriesFiles(event)) {
        return;
      }
      event.preventDefault();
      if (event.dataTransfer !== null) {
        event.dataTransfer.dropEffect = "copy";
      }
    };

    const handleDragLeave = (event: DragEvent) => {
      if (!carriesFiles(event)) {
        return;
      }
      event.preventDefault();
      depth = Math.max(0, depth - 1);
      if (depth === 0) {
        setIsDragging(false);
      }
    };

    const handleDrop = (event: DragEvent) => {
      event.preventDefault();
      depth = 0;
      setIsDragging(false);
      const files = Array.from(event.dataTransfer?.files ?? []).map((file) => ({
        name: file.name,
        // 浏览器不暴露真实路径
        path: "",
        sizeBytes: file.size,
      }));
      if (files.length > 0) {
        onDropRef.current(files);
      }
    };

    window.addEventListener("dragenter", handleDragEnter);
    window.addEventListener("dragover", handleDragOver);
    window.addEventListener("dragleave", handleDragLeave);
    window.addEventListener("drop", handleDrop);

    return () => {
      window.removeEventListener("dragenter", handleDragEnter);
      window.removeEventListener("dragover", handleDragOver);
      window.removeEventListener("dragleave", handleDragLeave);
      window.removeEventListener("drop", handleDrop);
    };
  }, []);

  return { isDragging };
}
