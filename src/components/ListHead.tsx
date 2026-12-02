/**
 * 列表标题行（34px）：歌单下拉 + 添加 + 更多。
 *
 * 两个浮层都挂在这一行下面（`absolute top-full`）：
 * - 歌单下拉：所有歌单（当前项 accent 高亮 + 右侧曲目数）、分隔线、「＋ 新建歌单」
 * - 更多菜单：重命名 / 删除 / 播放模式 / 添加文件… / 添加文件夹…
 *
 * 新建与重命名用**就地输入框**：Enter 提交、Esc 取消、失焦提交、空名回退。
 */
import { useEffect, useRef, useState } from "react";

import type { PlayMode } from "../types";
import { formatDuration } from "../utils/format";
import { ChevronDownIcon, MoreIcon, PlusIcon } from "./icons";

/** 菜单项：`播放模式` 的显示文案。 */
const PLAY_MODE_LABEL: Record<PlayMode, string> = {
  order: "顺序播放",
  "loop-all": "列表循环",
  "loop-one": "单曲循环",
  shuffle: "随机播放",
};

/** 一个歌单在下拉里的最小信息。 */
export interface PlaylistSummary {
  id: string;
  name: string;
  count: number;
}

interface ListHeadProps {
  playlists: PlaylistSummary[];
  activePlaylistId: string;
  playlistName: string;
  count: number;
  totalSeconds: number;
  playMode: PlayMode;
  onSelectPlaylist: (playlistId: string) => void;
  onCreatePlaylist: (name: string) => void;
  onRenamePlaylist: (name: string) => void;
  onDeletePlaylist: () => void;
  onCyclePlayMode: () => void;
  onAddFile: () => void;
  onAddFolder: () => void;
}

/** 浮层里的按钮样式。 */
const MENU_ITEM_CLASS =
  "flex w-full items-center gap-2 rounded px-2 py-[7px] text-left text-[12px] text-zpure-text transition-colors duration-150 hover:bg-zpure-surface-2";

/** 图标按钮样式。 */
const ICON_BUTTON_CLASS =
  "flex size-6 shrink-0 items-center justify-center rounded text-zpure-text-2 transition-colors duration-150 hover:bg-zpure-surface-2 hover:text-zpure-text";

export default function ListHead({
  playlists,
  activePlaylistId,
  playlistName,
  count,
  totalSeconds,
  playMode,
  onSelectPlaylist,
  onCreatePlaylist,
  onRenamePlaylist,
  onDeletePlaylist,
  onCyclePlayMode,
  onAddFile,
  onAddFolder,
}: ListHeadProps) {
  const [openMenu, setOpenMenu] = useState<"playlist" | "more" | "import" | null>(null);
  const [editing, setEditing] = useState<"create" | "rename" | null>(null);
  const [draft, setDraft] = useState("");
  const [nameTruncated, setNameTruncated] = useState(false);

  const rootRef = useRef<HTMLDivElement | null>(null);
  const nameRef = useRef<HTMLSpanElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);

  /** 名字被截断时就让位给曲目数（时长可省，曲目数优先保留）。 */
  useEffect(() => {
    const element = nameRef.current;
    if (element === null) {
      return;
    }
    const check = () => {
      setNameTruncated(element.scrollWidth > element.clientWidth + 1);
    };
    check();
    const observer = new ResizeObserver(check);
    observer.observe(element);
    return () => {
      observer.disconnect();
    };
  }, [playlistName]);

  /** 输入框出现时自动聚焦并全选。 */
  useEffect(() => {
    if (editing !== null) {
      inputRef.current?.focus();
      inputRef.current?.select();
    }
  }, [editing]);

  /** 点空白处关菜单。 */
  useEffect(() => {
    if (openMenu === null) {
      return;
    }
    const handlePointerDown = (event: PointerEvent) => {
      if (rootRef.current !== null && !rootRef.current.contains(event.target as Node)) {
        setOpenMenu(null);
      }
    };
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setOpenMenu(null);
      }
    };
    document.addEventListener("pointerdown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("pointerdown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [openMenu]);

  const beginCreate = () => {
    setOpenMenu(null);
    setDraft("");
    setEditing("create");
  };

  const beginRename = () => {
    setOpenMenu(null);
    setDraft(playlistName);
    setEditing("rename");
  };

  const commitEditing = () => {
    const value = draft.trim();
    if (editing === "create") {
      onCreatePlaylist(value);
    } else if (editing === "rename" && value !== "") {
      onRenamePlaylist(value);
    }
    setEditing(null);
    setDraft("");
  };

  return (
    <div ref={rootRef} className="relative shrink-0">
      <div className="flex h-[34px] items-center gap-1 border-y border-zpure-border bg-zpure-surface px-2.5">
        {editing === null ? (
          <button
            type="button"
            aria-label={`歌单：${playlistName}`}
            aria-expanded={openMenu === "playlist"}
            onClick={() => {
              setOpenMenu((previous) => (previous === "playlist" ? null : "playlist"));
            }}
            className="flex min-w-0 items-center gap-1.5 rounded px-1 py-0.5 text-zpure-text transition-colors duration-150 hover:bg-zpure-surface-2"
          >
            {/* 名字优先截断：给曲目数/时长让位 */}
            <span ref={nameRef} className="min-w-0 truncate text-[12px]">
              {playlistName}
            </span>
            <span className="shrink-0 text-[11px] whitespace-nowrap text-zpure-text-2">
              · {count} 首
            </span>
            {nameTruncated ? null : (
              <span className="shrink-0 text-[11px] whitespace-nowrap text-zpure-text-2">
                · {formatDuration(totalSeconds)}
              </span>
            )}
            <ChevronDownIcon size={9} className="shrink-0 text-zpure-text-2" />
          </button>
        ) : (
          <input
            ref={inputRef}
            value={draft}
            aria-label={editing === "create" ? "新歌单名" : "歌单名"}
            placeholder="歌单名"
            onChange={(event) => {
              setDraft(event.target.value);
            }}
            onBlur={commitEditing}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                commitEditing();
              } else if (event.key === "Escape") {
                event.preventDefault();
                setEditing(null);
                setDraft("");
              }
            }}
            className="h-6 min-w-0 flex-1 rounded bg-zpure-surface-2 px-2 text-[12px] text-zpure-text outline-none placeholder:text-zpure-text-2"
          />
        )}

        <span className="flex-1" />

        <button
          type="button"
          aria-label="导入"
          title="导入"
          aria-expanded={openMenu === "import"}
          onClick={() => {
            setOpenMenu((previous) => (previous === "import" ? null : "import"));
          }}
          className={ICON_BUTTON_CLASS}
        >
          <PlusIcon size={13} />
        </button>
        <button
          type="button"
          aria-label="更多操作"
          title="更多"
          aria-expanded={openMenu === "more"}
          onClick={() => {
            setOpenMenu((previous) => (previous === "more" ? null : "more"));
          }}
          className={ICON_BUTTON_CLASS}
        >
          <MoreIcon size={13} />
        </button>
      </div>

      {/* 歌单下拉 */}
      {openMenu === "playlist" ? (
        <div
          role="menu"
          className="absolute inset-x-2 top-[34px] z-30 rounded-lg border border-zpure-border bg-zpure-surface p-1 shadow-lg"
        >
          {playlists.map((playlist) => (
            <button
              key={playlist.id}
              type="button"
              role="menuitem"
              onClick={() => {
                onSelectPlaylist(playlist.id);
                setOpenMenu(null);
              }}
              className={[
                MENU_ITEM_CLASS,
                playlist.id === activePlaylistId ? "text-zpure-accent-strong" : "",
              ].join(" ")}
            >
              <span className="min-w-0 flex-1 truncate">{playlist.name}</span>
              <span className="shrink-0 text-[11px] text-zpure-text-2">{playlist.count}</span>
            </button>
          ))}

          <div className="my-1 h-px bg-zpure-border" />

          <button type="button" role="menuitem" onClick={beginCreate} className={MENU_ITEM_CLASS}>
            <PlusIcon size={12} />
            新建歌单
          </button>
        </div>
      ) : null}

      {/* 导入菜单：+ 与「更多」里的两条行为完全一致 */}
      {openMenu === "import" ? (
        <div
          role="menu"
          className="absolute inset-x-2 top-[34px] z-30 rounded-lg border border-zpure-border bg-zpure-surface p-1 shadow-lg"
        >
          <button
            type="button"
            role="menuitem"
            onClick={() => {
              onAddFile();
              setOpenMenu(null);
            }}
            className={MENU_ITEM_CLASS}
          >
            添加文件…
          </button>
          <button
            type="button"
            role="menuitem"
            onClick={() => {
              onAddFolder();
              setOpenMenu(null);
            }}
            className={MENU_ITEM_CLASS}
          >
            添加文件夹…
          </button>
        </div>
      ) : null}

      {/* 更多菜单 */}
      {openMenu === "more" ? (
        <div
          role="menu"
          className="absolute inset-x-2 top-[34px] z-30 rounded-lg border border-zpure-border bg-zpure-surface p-1 shadow-lg"
        >
          <button type="button" role="menuitem" onClick={beginRename} className={MENU_ITEM_CLASS}>
            重命名歌单
          </button>
          <button
            type="button"
            role="menuitem"
            onClick={() => {
              onDeletePlaylist();
              setOpenMenu(null);
            }}
            className={MENU_ITEM_CLASS}
          >
            删除歌单
          </button>

          <div className="my-1 h-px bg-zpure-border" />

          <button
            type="button"
            role="menuitem"
            onClick={() => {
              onCyclePlayMode();
              setOpenMenu(null);
            }}
            className={MENU_ITEM_CLASS}
          >
            <span className="flex-1">播放模式</span>
            <span className="shrink-0 text-[11px] text-zpure-text-2">
              {PLAY_MODE_LABEL[playMode]}
            </span>
          </button>

          <div className="my-1 h-px bg-zpure-border" />

          <button
            type="button"
            role="menuitem"
            onClick={() => {
              onAddFile();
              setOpenMenu(null);
            }}
            className={MENU_ITEM_CLASS}
          >
            添加文件…
          </button>
          <button
            type="button"
            role="menuitem"
            onClick={() => {
              onAddFolder();
              setOpenMenu(null);
            }}
            className={MENU_ITEM_CLASS}
          >
            添加文件夹…
          </button>
        </div>
      ) : null}
    </div>
  );
}
