/**
 * 图标集合（内联 SVG）。
 *
 * 统一约定：
 * - 全部 `currentColor` 描边，跟随文字颜色（因此自动跟随主题）；
 * - 默认 `size = 16`，只传数字以免踩到字符串尺寸的类型坑；
 * - 一律 `aria-hidden`，语义交给外层按钮的 `aria-label`。
 */
import type { ReactNode, SVGProps } from "react";

/** 所有图标共用的尺寸属性。 */
export interface IconProps extends Omit<SVGProps<SVGSVGElement>, "children" | "width" | "height"> {
  /** 边长（px），同时作为宽高。 */
  size?: number;
}

interface IconBaseProps extends IconProps {
  children: ReactNode;
}

/** 统一的外壳：设置 viewBox、描边风格与无障碍属性。 */
function IconBase({ size = 16, children, ...rest }: IconBaseProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.6}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
      {...rest}
    >
      {children}
    </svg>
  );
}

/** 太阳：切换到浅色主题。 */
export function SunIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <circle cx="12" cy="12" r="4" />
      <path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />
    </IconBase>
  );
}

/** 月亮：切换到深色主题。 */
export function MoonIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M21 12.8A8.5 8.5 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8Z" />
    </IconBase>
  );
}

/** 最小化（标题栏）。 */
export function MinimizeIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M5 12h14" />
    </IconBase>
  );
}

/** 关闭（标题栏）。 */
export function CloseIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M6 6l12 12M18 6L6 18" />
    </IconBase>
  );
}

/** 新建歌单。 */
export function PlusIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M12 5v14M5 12h14" />
    </IconBase>
  );
}

/** 搜索。 */
export function SearchIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <circle cx="11" cy="11" r="7" />
      <path d="M16.5 16.5L21 21" />
    </IconBase>
  );
}

/** 清空输入。 */
export function ClearIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M7 7l10 10M17 7L7 17" />
    </IconBase>
  );
}

/** 播放（实心三角）。 */
export function PlayIcon(props: IconProps) {
  return (
    <IconBase fill="currentColor" stroke="none" {...props}>
      <path d="M8.5 5.4a1 1 0 0 1 1.5-.87l8.2 5.6a1 1 0 0 1 0 1.74l-8.2 5.6a1 1 0 0 1-1.5-.87z" />
    </IconBase>
  );
}

/** 暂停（两根圆角竖条）。 */
export function PauseIcon(props: IconProps) {
  return (
    <IconBase fill="currentColor" stroke="none" {...props}>
      <rect x="7" y="5" width="3.6" height="14" rx="1.3" />
      <rect x="13.4" y="5" width="3.6" height="14" rx="1.3" />
    </IconBase>
  );
}

/** 上一首。 */
export function PreviousIcon(props: IconProps) {
  return (
    <IconBase fill="currentColor" stroke="none" {...props}>
      <path d="M18.5 6.1v11.8a.9.9 0 0 1-1.4.75L9.6 12.7a.9.9 0 0 1 0-1.4l7.5-5.95a.9.9 0 0 1 1.4.75z" />
      <rect x="5" y="6" width="2.2" height="12" rx="1" />
    </IconBase>
  );
}

/** 下一首。 */
export function NextIcon(props: IconProps) {
  return (
    <IconBase fill="currentColor" stroke="none" {...props}>
      <path d="M5.5 6.1v11.8a.9.9 0 0 0 1.4.75l7.5-5.95a.9.9 0 0 0 0-1.4L6.9 5.35a.9.9 0 0 0-1.4.75z" />
      <rect x="16.8" y="6" width="2.2" height="12" rx="1" />
    </IconBase>
  );
}

/** 随机播放。 */
export function ShuffleIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M17 3.5 21 7l-4 3.5" />
      <path d="M3 6.5h3.2c1.4 0 2.7.7 3.4 1.9l3.8 6.2c.7 1.2 2 1.9 3.4 1.9H21" />
      <path d="M3 17.5h3.2c1.4 0 2.7-.7 3.4-1.9l.7-1.1" />
      <path d="M15.3 9.1l.6-1c.7-1.2 2-1.9 3.4-1.9H21" />
      <path d="m17 14 4 3.5-4 3.5" />
    </IconBase>
  );
}

/** 列表循环。 */
export function RepeatIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M17 3.5 20.5 7 17 10.5" />
      <path d="M3 11.5V10a3 3 0 0 1 3-3h14.5" />
      <path d="M7 20.5 3.5 17 7 13.5" />
      <path d="M21 12.5V14a3 3 0 0 1-3 3H3.5" />
    </IconBase>
  );
}

/** 单曲循环（在循环图标上加一个 1）。 */
export function RepeatOneIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M17 3.5 20.5 7 17 10.5" />
      <path d="M3 11.5V10a3 3 0 0 1 3-3h14.5" />
      <path d="M7 20.5 3.5 17 7 13.5" />
      <path d="M21 12.5V14a3 3 0 0 1-3 3H3.5" />
      <path d="M10.6 14.2v-3.6l-1.2.8" />
    </IconBase>
  );
}

/** 音量（有声）。 */
export function VolumeIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M11 4.8v14.4L6.4 15.6H3.2V8.4h3.2z" />
      <path d="M15.4 8.6a4.8 4.8 0 0 1 0 6.8" />
      <path d="M18.2 5.8a8.8 8.8 0 0 1 0 12.4" />
    </IconBase>
  );
}

/** 静音。 */
export function VolumeMuteIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M11 4.8v14.4L6.4 15.6H3.2V8.4h3.2z" />
      <path d="M15.5 9.5l5 5M20.5 9.5l-5 5" />
    </IconBase>
  );
}

/** 播放列表（当前队列）。 */
export function QueueIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M4 6.5h11M4 12h11M4 17.5h6" />
      <circle cx="18.5" cy="16.5" r="2.5" />
      <path d="M21 16.5V9.5l-4 1" />
    </IconBase>
  );
}

/** 清空列表（垃圾桶）。 */
export function TrashIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M4 7h16M9 7V5h6v2M6.5 7l1 13h9l1-13" />
    </IconBase>
  );
}

/** 加载中（转圈）。 */
export function SpinnerIcon({ className = "", size = 16, ...rest }: IconProps) {
  return (
    <IconBase
      size={size}
      className={`animate-spin ${className}`.trim()}
      {...rest}
    >
      <path d="M12 3a9 9 0 1 0 9 9" />
    </IconBase>
  );
}

/** 下拉箭头（实心小三角）。 */
export function ChevronDownIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M5 9.5h14l-7 8z" fill="currentColor" stroke="none" />
    </IconBase>
  );
}

/** 更多（三个点）。 */
export function MoreIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <circle cx="5" cy="12" r="1.5" fill="currentColor" stroke="none" />
      <circle cx="12" cy="12" r="1.5" fill="currentColor" stroke="none" />
      <circle cx="19" cy="12" r="1.5" fill="currentColor" stroke="none" />
    </IconBase>
  );
}

/** 水滴（空态图标）。 */
export function DropletIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M12 3.2c3.4 3.6 5.8 6.6 5.8 9.4a5.8 5.8 0 1 1-11.6 0c0-2.8 2.4-5.8 5.8-9.4z" />
      <path d="M9.6 13.4a2.6 2.6 0 0 0 2.6 2.6" />
    </IconBase>
  );
}

/** 音符（封面占位）。 */
export function MusicNoteIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M9.5 17.5V6.2l9-1.8v11.3" />
      <circle cx="6.8" cy="18" r="2.7" />
      <circle cx="15.8" cy="16.4" r="2.7" />
    </IconBase>
  );
}

/** 文件夹（拖拽提示）。 */
export function FolderIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M3.2 7.4A2 2 0 0 1 5.2 5.4h3.4l1.8 2.2h8.4a2 2 0 0 1 2 2v7.4a2 2 0 0 1-2 2H5.2a2 2 0 0 1-2-2z" />
    </IconBase>
  );
}

/** 下载（向下箭头 + 托盘）。 */
export function DownloadIcon(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M12 4v11M7.5 10.5 12 15l4.5-4.5M5 19h14" />
    </IconBase>
  );
}
