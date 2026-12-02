/**
 * 轻量 toast（仅一条，自动消失）。
 *
 * 支持一个可选操作按钮（例如"清空列表"后的"撤销"）。
 * 用 `aria-live="polite"` 让屏幕阅读器播报操作结果。
 */
interface ToastAction {
  label: string;
  onAction: () => void;
}

interface ToastProps {
  /** 文案；为 null 时不渲染。 */
  message: string | null;
  /** 可选操作按钮。 */
  action?: ToastAction;
}

export default function Toast({ message, action }: ToastProps) {
  if (message === null) {
    return null;
  }

  return (
    <div
      role="status"
      aria-live="polite"
      className="zpure-toast pointer-events-none absolute inset-x-0 bottom-[24px] z-50 flex justify-center px-4"
    >
      <div className="pointer-events-auto flex items-center gap-3 rounded-lg border border-zpure-border bg-zpure-surface px-3 py-2 text-[12px] text-zpure-text shadow-sm">
        <span className="min-w-0">{message}</span>
        {action === undefined ? null : (
          <button
            type="button"
            onClick={action.onAction}
            className="shrink-0 rounded px-1.5 py-0.5 font-medium text-zpure-accent-strong transition-colors duration-150 hover:bg-zpure-accent-soft"
          >
            {action.label}
          </button>
        )}
      </div>
    </div>
  );
}
