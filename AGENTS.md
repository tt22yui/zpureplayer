# AGENTS.md · Zpure Player 仓库入口

本文件是给**所有 AI 编码助手**（Claude Code / Codex / Cursor / Gemini CLI / Copilot / Windsurf…）
和人的极简入口。约定与技能正文都在 `ai/`，这里只做索引，不复制正文，避免多份漂移。

## 先读这里

- **发布技能**（定版：升版本号 → 只提交版本文件 → 打 tag，默认不推送）→ [`ai/skills/release.md`](ai/skills/release.md)

## 三条最高危红线

1. **发布 = 定版**，不构建、不打包、不上传、不推送。用户没说「推送」就停在「提交 + 打 tag」。
2. **只提交本次涉及的文件**，禁止 `git add -A` / `git add .`。
3. **暂存区有未提交内容先停下提醒**，列明细让用户决定，绝不把无关改动卷进版本提交。

## 常用命令

```bash
npm run dev            # 只起 Vite（浏览器预览，无 Tauri 能力）
npm run tauri dev      # 起完整应用（改 Rust 或调窗口/任务栏必须用这个）
npm run build          # tsc + vite build
npm run package:win    # 构建 + 打绿色 zip（release/ZpurePlayer-win64-vX.Y.Z.zip）
npm run fetch:ffmpeg   # 下载 GPL 全量 ffmpeg 边车（不入库，约 196MB）
cd src-tauri && cargo test   # Rust 测试（含扫描器、转码、封面、标签、存储迁移）
```

## 项目事实（改代码前先知道）

- **Tauri 2 + React 19 + TS + Vite 7 + Tailwind v4**，前端在 `src/`，Rust 在 `src-tauri/`
- 窗口**固定宽 300**、高度可拉伸（底部自绘把手），透明 + 10px 圆角外壳（`.app-shell`）
- 数据便携存储：`<exe 同级>/data/playlists.json` + `settings.json`，不可写时回退 `%APPDATA%`
- 存储 schema 当前 **v4**（多歌单），迁移一律**一步到目标版本**，不要串联中转版本
- 播放：WebView `<audio>` 播常见格式；APE/WMA/DSD 先用 ffmpeg 预转 wav 再播
- 许可证 **GPL-3.0**（因为内置 GPL 版 ffmpeg），改动不得引入不兼容许可的依赖

## 提交约定

- Conventional Commits 前缀（`feat:` / `fix:` / `docs:` / `chore:` / `refactor:`），正文中文
- 一次改动一个提交，便于 bisect；发布提交固定 `chore(release): vX.Y.Z`
