# Zpure Player 纯澈播放器

[English](./README.en.md) · 简体中文

一个**纯本地**的音乐播放器：不联网、不联网抓歌词、不做媒体库管理，只有播放列表/歌单。
界面克制、启动快、对无损与冷门格式（APE / WMA / DSF / DFF）友好。

> 当前版本 **v0.1.1**：真实播放（WebView 音频引擎 + ffmpeg 预转）、多歌单、封面与标签读取、
> 文件/文件夹导入（含拖拽目录递归）、便携式 `data/` 存储、在线升级、浅色/深色统一为深色窄版界面。

## 界面地图（UI Map）

窗口自上而下只有 **4 个竖向分区（A–D）+ 一组浮层（E）**，顺序即 `src/App.tsx` 里的 DOM 顺序。
提需求时直接用编号指位置，例如「A3 播放键加载时该禁用」「C1 行高改 32」「B3 菜单加一项」。

```
窗口 300 × 可变高（默认 620，最小 420，拖 D 区改高）

A ┌───────────────────────────────────────────────
  │  封面与播控区   300 × 300（1:1，宽度锁死，不随高度伸缩）
  │  ├ 右上：更新 · 最小化 · 关闭             ← A1
  │  ├ 主体：专辑封面 / 无图时为渐变 + 音符     ← A2
  │  ├ 底部：上一首 · 播放暂停 · 下一首         ← A3
  │  └ 贴底：2px 进度条                        ← A4
B ├───────────────────────────────────────────────
  │  歌单栏 34px     [歌单名 ▾]           [+]  [⋯]
C ├───────────────────────────────────────────────
  │  曲目列表   高度自适应、可滚动
  │  ▍曲目名   ← 行高 30px，左侧 8px 播放标记位，只显示文件名不带扩展名
  │  （空歌单时整块换成虚线拖拽提示）
D ├───────────────────────────────────────────────
  └  拉伸把手 8px   ═══   拖动改窗口高度（光标 ns-resize）
```

**分区**

| 编号 | 名称 | 尺寸 / 位置 | 内容 | 组件 |
| --- | --- | --- | --- | --- |
| **A** | 封面与播控区 | 300 × 300，窗口顶部，固定不伸缩 | 封面、标题栏、播控组、进度条 | `components/ArtPanel.tsx` |
| **B** | 歌单栏 | 高 34px，紧贴 A 下方 | 歌单名下拉、导入、更多 | `components/ListHead.tsx` |
| **C** | 曲目列表 | 剩余高度（`flex-1`），可滚动 | 曲目行、空态 | `components/TrackList.tsx` + `EmptyState.tsx` |
| **D** | 拉伸把手 | 高 8px，窗口最底 | 唯一的窗口高度入口 | `components/Grip.tsx` |

**元素**

| 编号 | 元素 | 位置 | 行为要点 |
| --- | --- | --- | --- |
| A1 | 标题栏 | 封面右上，34px 浮层 | 更新（仅有新版时出现）/ 最小化 / 关闭；按住封面任意空白处可拖动整个窗口 |
| A2 | 封面 | 铺满 300×300 | `object-cover`；无封面走蓝灰渐变 + 音符；底部 88px 渐变遮罩保证白字可读 |
| A3 | 播控组 | 封面底部上 3px，高 44px | 上一首 / 播放暂停 / 下一首；无当前曲目时整组禁用；转码加载中播放键显示转圈 |
| A4 | 进度条 | 封面最底 2px 通栏 | 点击或拖动跳转；悬停变 4px；键盘 ←→ 步进 5%、Home/End 到两端 |
| B1 | 歌单名 | B 区左端 | 点击弹出歌单下拉（含每单曲目数）；新建 / 重命名时就地变输入框，Enter 提交、Esc 取消 |
| B2 | ＋ 导入 | B 区右端 | 弹出「添加文件…／添加文件夹…」 |
| B3 | ⋯ 更多 | B 区右端 | 重命名歌单 / 删除歌单 / 播放模式（点击循环切换）/ 添加文件 / 添加文件夹 |
| C1 | 曲目行 | 高 30px，整行可点 | 点击即播放；当前行底色高亮，左侧标记位显示跳动条（暂停时冻结） |
| C2 | 曲目名 | 行内 | 文件名去扩展名，超长截断；**不显示歌手/专辑/时长** |
| C3 | 空态 | C 区居中 | 虚线框 + 「把音频拖进来」+ 支持格式提示 |
| D1 | 把手 | 底部居中 26 × 2 | 拖动过程实时 `setSize`，松手后才落盘（防抖 300ms）；高度上限 = 屏幕可用高 − 40 |

**浮层**（覆盖在 A–D 之上，不属于任何分区）

| 编号 | 浮层 | 触发 | 说明 |
| --- | --- | --- | --- |
| E1 | 弹出菜单 | B 区按钮 | 歌单下拉 / 导入 / 更多三个菜单，挂在 B 区下方（`inset-x-2`）；点空白或 Esc 关闭 |
| E2 | 拖拽覆盖层 | 把文件拖进窗口 | 整窗虚线提示「松开以添加」；落点走统一导入入口，按 path 去重 |
| E3 | 升级弹窗 | 点 A1 的更新按钮 | 版本说明 + 下载/校验进度 + 重启；下载中可关掉转后台继续 |
| E4 | Toast | 导入、删歌单等操作结果 | 底部 24px 居中单条，2.6s 自动消失 |
| — | 数据未加载条 | 读取歌单失败 | 压在 A 区之上的红色提示条，正常时不渲染 |

> **A 区不放任何文字**：这是刻意的设计约束——播放器面板上不出现歌名、歌手等信息，
> 曲目信息只在 C 区体现。给 A 区提需求时不要往里加文字。
>
> 改动上述任何一个区域时，请顺手更新本节；分区编号一旦对外使用就不要随意改。

## 技术栈

| 层 | 选型 |
| --- | --- |
| 桌面框架 | [Tauri 2](https://tauri.app/) |
| 前端 | React 19 + TypeScript + Vite 7 |
| 样式 | Tailwind CSS v4（`@tailwindcss/vite`） |
| 音频输出 | Rust [cpal](https://github.com/RustAudio/cpal)（WASAPI / CoreAudio） |
| 冷门格式解码 | 内置 ffmpeg 边车（GPL 全量构建），f32le 管道 → cpal |

### 播放内核设计（M1 实现，双引擎路由）

| 格式 | 引擎 |
| --- | --- |
| mp3 / flac / wav / m4a / ogg | WebView 原生 `<audio>` + Tauri `asset://` 协议 |
| ape / wma / dsf / dff | ffmpeg 子进程解码为 `f32le` 交错立体声 → cpal 输出 |

## 系统要求

- **Windows 10 / 11（x64）**
- **WebView2 运行时**（Win11 自带；Win10 若缺失需安装 Evergreen Runtime）
- **窗口宽 300 逻辑像素，高度 420–700+ 可调**（底部 8px 把手拖动，高度会被记住）
  - 宽度锁死：窗口 `resizable: false`，高度由应用自己实现，不出现系统边框热区
  - 建议屏幕分辨率 **1366 × 768** 或以上（300 宽在任何缩放下都放得下）

## 任务栏集成（Windows）

- **缩略图**：鼠标悬停任务栏图标时，预览画面被裁剪到封面区域（`SetThumbnailClip`），
  不再是一整块缩小版窗口。
- **缩略图按钮**：悬停预览下方有三个按钮（上一首 / 播放暂停 / 下一首），
  点击通过 `taskbar://button` 事件回传给前端。
  ⚠️ **这些按钮只在鼠标悬停任务栏图标、弹出预览时才可见**，这是 Windows 的行为，不是 bug。
- **动态图标**：有当前曲目时把窗口图标换成专辑图（暂停不恢复，停止/无当前曲目才恢复程序图标）。

### 已知限制
缩略图裁剪与缩略图按钮依赖 shell 提供 `ITaskbarList3`。在开发机（Win10 21H2 + ToDesk 远程会话）上实测：

```
CoInitializeEx                 hr=0x00000000   (S_OK)
CoCreateInstance(ITaskbarList) hr=0x00000000   (S_OK)
QI(ITaskbarList)               hr=0x00000000   (S_OK)
QI(ITaskbarList2)              hr=0x00000000   (S_OK)
QI(ITaskbarList3)              hr=0x80004002   (E_NOINTERFACE)
```

**这个 shell 暴露到 `ITaskbarList2`，缺 `ITaskbarList3`**，因此这两项功能在本机不可用。

已排除的因素（都做过对照实验）：
- **不是 IID/CLSID 写错**：用 Python `ctypes` 在**独立进程**里复现了同样结果（v2 成功、v3 失败）；
  依次向 v1/v2/v3 三个 IID 做 QI，只有 v3 失败
- **不是 CLSCTX 选错**：`CLSCTX_INPROC_SERVER` / `LOCAL_SERVER` / `ALL` 三种方式结论一致
- **不是进程清单缺 supportedOS**：`src-tauri/app.manifest` 已声明 Win10/11 GUID
  （`{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}`），重新编译后结果不变
- **不是提权/任务栏缺失**：进程非提权（`elevated=False`），`Shell_TrayWnd` 存在、explorer 正常运行

**降级行为**（用户无感）：初始化失败只打一条 `log::warn!`，前端不弹任何提示；
缩略图裁剪与按钮静默跳过，其它功能（含**动态图标**，它走 `WM_SETICON`，不依赖
`ITaskbarList3`）照常工作。要在普通本地会话的 Windows 上才能验证这两项。

## 在线升级

程序自己实现了升级（**不用 `tauri-plugin-updater`**）：官方插件在 Windows 上是跑 NSIS
安装器、按自己的默认目录装，而本程序的数据（`data/`）是跟着 exe 走的，装到别处等于数据丢失。

- **更新源**：`https://github.com/tt22yui/zpureplayer/releases/latest/download/latest.json`
  （改仓库时同步改 `src-tauri/src/update.rs` 的 `UPDATE_REPO`）
- **本机联调**：`ZPURE_UPDATE_BASE=http://127.0.0.1:8099 npm run tauri dev`，
  静态服务目录里放 `latest.json` + 裸 exe
- **机制**：只下载并替换 exe，**从不碰 `data/`**；下载到同目录的 `<主名>.new.exe`，
  校验 sha256 后由替换器等旧进程退出再换位
- **回滚**：旧版本备份为 `<主名>.old.exe`。启动时**不删**，进程活满 10 秒才清理——
  这样新版本若在启动阶段崩掉，用户把 `.old.exe` 改回原名即可回滚
- **安全边界**：清单里的 `sha256` 只防传输损坏与拿错文件，**不防篡改**（清单与载荷
  同源，能改 Release 的人能同时改两者）；真正的可信边界是仓库写权限
- **已知限制**：升级要求 Release 上同时存在 `latest.json` 与裸 exe；
  `ITaskbarList3` 那条限制（见上）与升级无关

## 发版流程

```bash
# 1) 定版：升版本号 → 提交 → 打 tag（走 ai/skills/release.md）
# 2) 出包
npm run package:win      # → release/ZpurePlayer-win64-vX.Y.Z.zip（便携包）
npm run package:update   # → release/ZpurePlayer.exe + release/latest.json（升级物料）
# 3) 手动上传到 GitHub Release：zip、exe、latest.json 三个文件缺一不可
```

⚠️ **`latest.json` 里的 `version` 必须等于刚打的 tag**，否则要么永远提示"已是最新"，
要么反复提示同一个版本。`package:update` 默认取 `package.json` 的版本号，也可以用
`--version 0.1.2` 覆盖。

## 开发命令

```bash
# 安装前端依赖
pnpm install

# 拉取 ffmpeg 边车二进制（Windows x64，产物不入库）
pnpm fetch:ffmpeg

# 开发（Vite 1420 + Tauri 窗口）
pnpm tauri dev

# 仅构建前端产物
pnpm build

# 打便携版 zip（build + release 编译 + 打包，约 5-10 分钟）
npm run package:win

# Rust 侧静态检查与测试
cd src-tauri && cargo check && cargo test
```

### 产物形态

**只提供便携版 zip，不提供安装包。**

- 产物：`release/ZpurePlayer-win64-vX.Y.Z.zip`
- 解压即用，内含：

  | 文件 | 说明 |
  | --- | --- |
  | `ZpurePlayer.exe` | 主程序 |
  | `ffmpeg.exe` | 边车解码器（GPL 构建），**必须与 exe 同目录** |
  | `LICENSE` | GPL-3.0 全文 |
  | `README.md` | 本文件 |

- 数据目录 `<exe 同级>/data/`，与 exe 一起拷走即完整迁移。
- macOS 的 dmg 在 M3 落地，当前不产出。

## 目录结构

```
.
├── AGENTS.md                    # AI 协作入口（三条红线 + 常用命令）
├── ai/skills/release.md         # 发布（定版）技能
├── scripts/
│   ├── fetch-ffmpeg.mjs         # 下载并放置 ffmpeg 边车
│   ├── package-portable.mjs     # 打便携 zip
│   └── make-update-manifest.mjs # 生成 latest.json + 裸 exe
├── src/                         # 前端
│   ├── App.tsx
│   ├── components/              # ArtPanel / TitleBar / ListHead / TrackList / UpdateButton / UpdateModal …
│   ├── hooks/                   # useAudio / usePlayer / useStore / useCover / useFileDrop / useUpdateCheck
│   └── storage/                 # persist / media / importer / taskbar / update
└── src-tauri/                   # Rust 侧
    ├── app.manifest             # 声明 supportedOS（Win10/11）+ PerMonitorV2
    ├── build.rs
    ├── tauri.conf.json
    ├── capabilities/default.json
    ├── binaries/                # ffmpeg 边车（git 忽略）
    └── src/
        ├── lib.rs / main.rs
        ├── audio/               # ffmpeg 解码与 cpal 输出
        ├── cover.rs / metadata.rs / scanner.rs / transcode.rs
        ├── storage.rs           # 便携存储与 schema 迁移
        ├── taskbar.rs           # 缩略图 / 按钮 / 动态图标
        ├── update.rs            # 在线升级
        └── window_fx.rs         # DWM 圆角与边框抑制
```

## 数据存放位置

Zpure Player 是**便携式**（绿色）软件：歌单与配置默认写在**程序所在目录**下，不写 `%APPDATA%`。
把 exe 目录整个拷走（U 盘 / 另一台机器），歌单和设置会一起跟过去。

| 文件 | 内容 |
| --- | --- |
| `<exe 同级>/data/playlists.json` | 歌单列表、**每个歌单的曲目本体（含文件绝对路径）**、当前选中的歌单 |
| `<exe 同级>/data/settings.json` | 音量、播放模式、窗口尺寸 |

开发环境（`pnpm tauri dev`）下，exe 位于 `src-tauri/target/debug/`，
因此数据落在 `src-tauri/target/debug/data/`。

### 不可写时回退

如果程序装在 `C:\Program Files` 等**没有写权限**的目录，启动时会自动回退到：

```
%APPDATA%\ZpurePlayer\data\
```

回退时会打一条 `warn` 日志说明原因——**不会静默回退**，避免用户误以为便携存储失效。
启动日志里的 `[zpure] 数据目录：<路径>` 就是本次实际使用的目录。

### 写入方式

所有写入都是原子的：先写 `xxx.json.tmp` → `fsync` → `rename` 覆盖。
避免断电或崩溃时留下半个 JSON 把歌单写坏。

## 许可证

本项目以 **GNU General Public License v3.0（GPL-3.0）** 发布，全文见根目录 [`LICENSE`](./LICENSE)。

选择 GPL-3.0 的原因：本产品**内置并分发 ffmpeg 的 GPL 全量构建**（包含 libx264 等以 GPL 授权的组件），
因此整个分发物必须遵循 GPL 兼容条款。

### 关于内置 ffmpeg

- 二进制来源：[BtbN/FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds) 的 `win64-gpl` 构建
  （下载地址 `https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip`）。
- 该构建以 **GPL v3** 授权分发。ffmpeg 源码可从以下地址获取：
  - 官方源码仓库：<https://git.ffmpeg.org/ffmpeg.git>
  - GitHub 镜像：<https://github.com/FFmpeg/FFmpeg>
  - 官方下载页：<https://ffmpeg.org/download.html>
- 本项目不修改 ffmpeg 源码，仅以独立子进程方式调用（sidecar），并按 GPL-3.0 要求随分发物提供
  对应的许可证文本与源码获取途径。
- ffmpeg 的构建配置可通过 `ffmpeg -version` 在发行包内查看。

## 贡献

欢迎提 issue 与 PR。提交代码即视为同意以 GPL-3.0 授权。
