/**
 * 升级弹窗：新版本信息 + 下载进度 + 重启入口。
 *
 * 样式沿用应用内的深色卡片，不用原生 dialog（原生弹窗在无边框窗口上很突兀）。
 * 下载中允许关闭（下载在后端继续跑），关掉后标题栏按钮变成「继续下载」入口。
 */
import { useEffect, useRef, useState } from "react";

import {
  applyUpdate,
  formatBytes,
  onUpdateProgress,
  startUpdate,
  type UpdateInfo,
  type UpdateProgress,
} from "../storage/update";

interface UpdateModalProps {
  info: UpdateInfo;
  onClose: () => void;
}

/** 下载阶段。 */
type Stage = "idle" | "downloading" | "ready" | "error";

export default function UpdateModal({ info, onClose }: UpdateModalProps) {
  const [stage, setStage] = useState<Stage>("idle");
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  const [error, setError] = useState<string>("");
  const mountedRef = useRef(true);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  // 下载开始后订阅进度
  useEffect(() => {
    if (stage !== "downloading") {
      return;
    }
    let unlisten: (() => void) | null = null;
    let disposed = false;
    void onUpdateProgress((next) => {
      if (!mountedRef.current) {
        return;
      }
      setProgress(next);
      if (next.phase === "error") {
        setStage("error");
        setError("下载失败，请检查网络后重试");
      }
    }).then((fn) => {
      if (disposed) {
        fn?.();
        return;
      }
      unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [stage]);

  const handleDownload = async () => {
    setStage("downloading");
    setError("");
    setProgress({ phase: "download", copied: 0, total: info.size });
    try {
      await startUpdate(info.current);
      if (mountedRef.current) {
        setStage("ready");
      }
    } catch (caught) {
      if (mountedRef.current) {
        setStage("error");
        setError(String(caught));
      }
    }
  };

  const percent =
    progress !== null && progress.total > 0
      ? Math.min(100, Math.round((progress.copied / progress.total) * 100))
      : 0;

  return (
    <div className="absolute inset-0 z-40 flex items-center justify-center bg-black/60 px-3">
      <div
        role="dialog"
        aria-modal="true"
        aria-label={`发现新版本 v${info.version}`}
        className="w-full rounded-xl border border-zpure-border bg-zpure-surface p-3 shadow-2xl"
      >
        <div className="flex items-baseline justify-between gap-2">
          <h2 className="text-[13px] font-medium text-zpure-text">发现新版本 v{info.version}</h2>
          <span className="shrink-0 text-[10px] text-zpure-text-2">当前 v{info.current}</span>
        </div>

        {info.notes.trim() === "" ? null : (
          <pre className="mt-2 max-h-[200px] overflow-y-auto rounded bg-zpure-bg px-2 py-1.5 font-mono text-[10px] leading-relaxed whitespace-pre-wrap text-zpure-text-2">
            {info.notes}
          </pre>
        )}

        <div className="mt-2 flex items-center gap-2 text-[10px] text-zpure-text-2">
          {info.size > 0 ? <span>更新包 {formatBytes(info.size)}</span> : null}
          {info.pubDate === "" ? null : <span>· {info.pubDate}</span>}
        </div>

        {stage === "error" ? (
          <p className="mt-2 text-[10px] leading-relaxed break-words text-zpure-danger">{error}</p>
        ) : null}

        {stage === "downloading" ? (
          <div className="mt-3">
            <div className="h-1 w-full overflow-hidden rounded-full bg-zpure-surface-2">
              <div
                className="h-full bg-zpure-accent transition-[width] duration-150"
                style={{ width: `${percent}%` }}
              />
            </div>
            <div className="mt-1 flex justify-between text-[10px] text-zpure-text-2">
              <span>{progress?.phase === "verify" ? "校验中…" : `下载中 ${percent}%`}</span>
              <span>
                {formatBytes(progress?.copied ?? 0)}
                {info.size > 0 ? ` / ${formatBytes(info.size)}` : ""}
              </span>
            </div>
          </div>
        ) : null}

        {stage === "ready" ? (
          <p className="mt-2 text-[11px] text-zpure-text">更新已就绪，重启后生效</p>
        ) : null}

        <div className="mt-3 flex items-center justify-end gap-2">
          {stage === "idle" || stage === "error" ? (
            <>
              <button
                type="button"
                onClick={onClose}
                className="rounded px-2.5 py-1 text-[11px] text-zpure-text-2 transition-colors duration-150 hover:bg-zpure-surface-2 hover:text-zpure-text"
              >
                稍后
              </button>
              <button
                type="button"
                onClick={() => {
                  void handleDownload();
                }}
                className="rounded bg-zpure-accent px-2.5 py-1 text-[11px] text-zpure-on-accent transition-opacity duration-150 hover:opacity-90"
              >
                {stage === "error" ? "重试" : "下载并重启"}
              </button>
            </>
          ) : null}

          {stage === "downloading" ? (
            <button
              type="button"
              onClick={onClose}
              className="rounded px-2.5 py-1 text-[11px] text-zpure-text-2 transition-colors duration-150 hover:bg-zpure-surface-2 hover:text-zpure-text"
            >
              后台下载
            </button>
          ) : null}

          {stage === "ready" ? (
            <button
              type="button"
              onClick={() => {
                void applyUpdate();
              }}
              className="rounded bg-zpure-accent px-2.5 py-1 text-[11px] text-zpure-on-accent transition-opacity duration-150 hover:opacity-90"
            >
              立即重启
            </button>
          ) : null}
        </div>
      </div>
    </div>
  );
}
