---
name: release
description: "Zpure Player 的发布流程（定版）：升版本号（默认 patch +1）、只提交四个版本文件、打 annotated tag vX.Y.Z，默认不推送。触发场景：发布 / 发版 / 出个版本 / release / 升版本号 / bump 版本 / 定版。"
---

# Zpure Player · 发布（定版）

## 触发

用户说「发布」「发版」「出个版本」「release」「升版本号」「bump 版本」「定版」时启用。

## 核心认知

发布 = **定版**，不构建、不打包、不上传、不推送。
构建、上传、投递产物是流水线的下一段（本仓库的 `npm run package:win` 只负责出 zip），不属于本技能。

## 执行步骤

### 0. 前置检查（有异常就停，先问）

- `git status` 看暂存区：**非空 → 列明细让用户决定**，禁止把无关改动卷进版本提交。
- `git log --oneline -5` 确认当前分支与最近改动，并观察已有 commit 的写法。
- 版本文件固定是下面四个（**本仓库没有 `bump_version.py`，手工改**）：

| 文件 | 位置 | 说明 |
|---|---|---|
| `package.json` | `"version"` | 前端清单 |
| `src-tauri/tauri.conf.json` | `"version"` | Tauri 应用版本（决定安装包/窗口元信息） |
| `src-tauri/Cargo.toml` | `[package] version` | Rust crate 版本 |
| `src-tauri/Cargo.lock` | `[[package]] name = "zpure-player"` 下的 `version` | 必须与 Cargo.toml 同步 |

> `pnpm-lock.yaml`（lockfileVersion 9）**不含根包版本**，不需要改。若将来升到会写入版本的 lockfile 格式，先 `grep -n "0\.1\.0" pnpm-lock.yaml` 确认再说。

### 1. 定版本号

- 语义化版本，**默认 patch +1**。
- `minor` / `major` 必须由用户明确指定，不要自己推断。
- 用户给了具体版本号（如「发 0.2.5」）就以它为准。

### 2. 改版本号

四个文件逐个改，**改完 `git diff` 复核，确认只动了版本号那几行**（Cargo.lock 里可能有多处 `0.1.0`，只改 `zpure-player` 那一条，别用全局替换）。

### 3. 提交

- **只 `git add` 上面四个文件**，逐个列路径，严禁 `git add -A` / `git add .`。
- commit message：`chore(release): vX.Y.Z`。
- 若本次有 `CHANGELOG.md` 且确有实质变更，一并提交（**必须在打 tag 之前**）；本仓库当前没有 CHANGELOG，**不强制新建**。

### 4. 打 tag

```bash
git tag -l vX.Y.Z          # 先确认不存在
git tag -a vX.Y.Z -m "vX.Y.Z · <一句话标题>"
```

tag 名统一 `v` 前缀 + 版本号，用 annotated（`-a`），不要 lightweight tag。

### 5. 收尾

**默认不推送。** 用户没说「推送 / push」就停在「提交 + 打 tag」。

输出发布报告，必须包含：

- 旧版本 → 新版本
- 改了哪些文件、每个文件的改动行
- commit hash 与 tag 名
- 「下一步命令」区（供用户自己执行）：
  ```bash
  git push origin <分支> && git push origin vX.Y.Z
  ```

## 硬约束

1. 暂存区有未提交内容 → 先停下提醒，绝不顺手提交。
2. 只提交本次涉及的文件，禁止通配符 add。
3. 不构建、不打包、不上传、不推送、不改版本文件与 CHANGELOG 之外的文件。
4. CHANGELOG 有实质变更才写；写就写清「影响了哪些文件」。
5. 遇到不认识的版本文件布局 → 先查本仓库的 `scripts/`、`package.json` 的 scripts、CI 配置，别猜。

## 本仓库特别提醒

- `src-tauri/tauri.conf.json` 的 `version` 与 `package.json` **不一致会导致 exe 文件版本与界面版本对不上**，四个文件必须同批改。
- 打完 tag 后**不要**顺手跑 `package:win`——打包会改动 `src-tauri/target/` 并可能触发 `Cargo.toml` 被 CLI 写回 `features = []`，把工作区弄脏。产物属于下一段。
- `src-tauri/Cargo.toml` 里的 `tauri-build = { features = [] }` 是 Tauri CLI 每次构建自动补的，属正常噪音，**不要**在发布提交里带上它。
