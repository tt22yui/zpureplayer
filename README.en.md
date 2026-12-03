# Zpure Player

English · [简体中文](./README.md)

A **fully local** music player: no network access, no online lyrics, no library management —
just playlists. Restrained UI, fast startup, and friendly to lossless and uncommon formats
(APE / WMA / DSF / DFF).

> Current version **v0.1.1**: real playback (WebView audio engine + ffmpeg pre-transcode),
> multiple playlists, cover art and tag reading, file/folder import (including recursive
> folder drops), portable `data/` storage, in-app updates, and a dark-only narrow layout.

## UI map

The window is **four stacked regions plus one overlay layer**; the order matches the DOM order in
`src/App.tsx`. Use the IDs to point at a spot when describing a feature, e.g. "A3 should be disabled
while loading", "C1 row height → 32", "add an item to B3".

```
Window 300 × variable height (default 620, min 420, drag D to resize)

A ┌───────────────────────────────────────────────
  │  Cover & playback   300 × 300 (1:1, width locked, does not stretch)
  │  ├ top-right: update · minimize · close      ← A1 overlay
  │  ├ body: album art / gradient + note fallback ← A2
  │  ├ bottom: previous · play/pause · next       ← A3 overlay
  │  └ bottom edge: 2px progress bar              ← A4
B ├───────────────────────────────────────────────
  │  Playlist bar 34px   [playlist ▾]      [+]  [⋯]
C ├───────────────────────────────────────────────
  │  Track list   flexible height, scrollable
  │  ▍track name  ← 30px rows, 8px playing marker, filename without extension
  │  (empty playlist → dashed drop hint instead)
D ├───────────────────────────────────────────────
  └  Resize grip 8px   ═══   drag to change window height (ns-resize)
```

| ID | Region | Size / position | Contains | Component |
| --- | --- | --- | --- | --- |
| **A** | Cover & playback | 300 × 300, top, fixed | cover, title bar, transport, progress | `components/ArtPanel.tsx` |
| **B** | Playlist bar | 34px tall, directly under A | playlist dropdown, import, more | `components/ListHead.tsx` |
| **C** | Track list | remaining height (`flex-1`), scrolls | rows, empty state | `components/TrackList.tsx` + `EmptyState.tsx` |
| **D** | Resize grip | 8px tall, bottom edge | only way to resize height | `components/Grip.tsx` |

| ID | Element | Notes |
| --- | --- | --- |
| A1 | Title bar | update (only when a new version exists) / minimize / close; dragging anywhere blank on the cover moves the window |
| A2 | Cover | `object-cover`; gradient + note when there is no art; an 88px bottom scrim keeps white controls legible |
| A3 | Transport | previous / play-pause / next; disabled without a current track; spinner while transcoding |
| A4 | Progress bar | 2px full width at the very bottom; click or drag to seek, hover → 4px, ←/→ 5%, Home/End |
| B1 | Playlist name | opens the playlist dropdown with per-list track counts; inline input on create / rename (Enter commits, Esc cancels) |
| B2 | ＋ Import | "Add files… / Add folder…" |
| B3 | ⋯ More | rename / delete playlist / play mode (cycles) / add files / add folder |
| C1 | Track row | 30px, whole row clickable; current row highlighted with animated bars in the 8px marker slot |
| C2 | Track name | filename without extension, truncated; **no artist / album / duration** |
| C3 | Empty state | dashed box, "drop audio here" plus supported formats |
| D1 | Grip | 26 × 2 handle; live `setSize` while dragging, persisted on release (300ms debounce); max = work area − 40 |

| ID | Overlay | Trigger |
| --- | --- | --- |
| E1 | Popup menus | playlist / import / more menus anchored under B |
| E2 | Drop overlay | files dragged into the window |
| E3 | Update dialog | the update button in A1; download, verify, restart (can continue in background) |
| E4 | Toast | import / playlist results, bottom 24px, single line, 2.6s |

> **Region A carries no text** by design — no track title or artist on the player panel; track info
> lives only in C. Keep the region IDs stable, and update this section when a region changes.

## Tech stack

| Layer | Choice |
| --- | --- |
| Desktop shell | [Tauri 2](https://tauri.app/) |
| Frontend | React 19 + TypeScript + Vite 7 |
| Styling | Tailwind CSS v4 (`@tailwindcss/vite`) |
| Audio output | Rust [cpal](https://github.com/RustAudio/cpal) (WASAPI / CoreAudio) |
| Uncommon format decoding | Bundled ffmpeg sidecar (full GPL build), `f32le` pipe → cpal |

### Playback engine (dual-engine routing)

| Format | Engine |
| --- | --- |
| mp3 / flac / wav / m4a / ogg | Native WebView `<audio>` via the Tauri `asset://` protocol |
| ape / wma / dsf / dff | ffmpeg subprocess decoded to interleaved `f32le` → cpal output |

In the current build, uncommon formats are pre-transcoded to a WAV file under `data/cache/`
before playback (a few seconds on first play, instant afterwards via cache).

## System requirements

- **Windows 10 / 11 (x64)**
- **WebView2 runtime** (shipped with Windows 11; on Windows 10 install the Evergreen Runtime if missing)
- **Window width is 300 logical px; height is adjustable from 420 upward** (drag the 8 px handle at the bottom; the height is remembered)
  - Width is locked: `resizable: false`, height is implemented by the app itself, so there are no system resize hot zones
  - A screen of **1366 × 768** or larger is recommended

## Taskbar integration (Windows)

- **Thumbnail**: hovering the taskbar icon clips the preview to the cover area (`SetThumbnailClip`)
  instead of showing a shrunken window.
- **Thumbnail buttons**: three buttons under the hover preview (previous / play-pause / next),
  reported back to the frontend via the `taskbar://button` event.
  ⚠️ **These buttons only appear while the thumbnail preview is open** — that is Windows behaviour, not a bug.
- **Dynamic icon**: while a track is loaded, the window icon becomes the album art
  (pause keeps it; only "no current track" restores the program icon).

### Known limitation
Thumbnail clipping and thumbnail buttons require the shell to provide `ITaskbarList3`.
Measured on the development machine (Windows 10 21H2 + ToDesk remote session):

```
CoInitializeEx                 hr=0x00000000   (S_OK)
CoCreateInstance(ITaskbarList) hr=0x00000000   (S_OK)
QI(ITaskbarList)               hr=0x00000000   (S_OK)
QI(ITaskbarList2)              hr=0x00000000   (S_OK)
QI(ITaskbarList3)              hr=0x80004002   (E_NOINTERFACE)
```

**That shell exposes `ITaskbarList2` but not `ITaskbarList3`**, so these two features are
unavailable on that machine.

Ruled out (each verified by a separate experiment):
- **Not a wrong IID/CLSID**: reproduced in an independent process with Python `ctypes`
  (v2 succeeds, v3 fails); querying v1/v2/v3 IIDs in sequence fails only for v3
- **Not the wrong CLSCTX**: `CLSCTX_INPROC_SERVER` / `LOCAL_SERVER` / `ALL` all give the same result
- **Not a missing `supportedOS` manifest entry**: `src-tauri/app.manifest` declares the Windows
  10/11 GUID (`{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}`); rebuilding does not change the result
- **Not elevation or a missing taskbar**: the process is not elevated (`elevated=False`),
  `Shell_TrayWnd` exists and explorer is running

**Degradation is silent**: a single `log::warn!` on startup, no UI prompt; thumbnail clipping and
buttons are skipped while everything else (including the **dynamic icon**, which uses `WM_SETICON`
and does not depend on `ITaskbarList3`) keeps working. Verifying these two features requires a
normal local Windows session.

## Online update

The app implements updates itself (**it does not use `tauri-plugin-updater`**). On Windows that
plugin runs an NSIS installer targeted at its own default directory, while this app's data (`data/`)
lives next to the exe — installing elsewhere would mean data loss.

- **Update source**: `https://github.com/tt22yui/zpureplayer/releases/latest/download/latest.json`
  (change `UPDATE_REPO` in `src-tauri/src/update.rs` if the repository moves)
- **Local testing**: `ZPURE_UPDATE_BASE=http://127.0.0.1:8099 npm run tauri dev`, with `latest.json`
  plus a bare exe served from a static directory
- **Mechanism**: only the exe is downloaded and replaced; **`data/` is never touched**. The payload
  lands next to the current exe as `<name>.new.exe`, is verified by sha256, and a replacer waits for
  the old process to exit before swapping and relaunching
- **Rollback**: the previous binary is kept as `<name>.old.exe`. It is **not** deleted at startup —
  cleanup happens only after the process has been alive for 10 seconds, so if the new build crashes
  during startup the user can rename `.old.exe` back
- **Security boundary**: the `sha256` in the manifest only protects against corrupt or wrong
  downloads, **not against tampering** (manifest and payload come from the same release). The real
  trust boundary is write access to the repository
- **Known limitation**: updates require both `latest.json` and the bare exe to be attached to the
  release; the `ITaskbarList3` limitation above is unrelated

## Release process

```bash
# 1) Version bump: bump version files → commit → tag (see ai/skills/release.md)
# 2) Build artifacts
npm run package:win      # → release/ZpurePlayer-win64-vX.Y.Z.zip (portable)
npm run package:update   # → release/ZpurePlayer.exe + release/latest.json (update assets)
# 3) Upload all three files to the GitHub Release: zip, exe, latest.json
```

⚠️ **`version` in `latest.json` must equal the tag you just created**, otherwise the app either
always reports "up to date" or keeps offering the same version. `package:update` takes the version
from `package.json`; override it with `--version 0.1.2` if needed.

## Development commands

```bash
# Install frontend dependencies
pnpm install

# Fetch the ffmpeg sidecar binary (Windows x64, not committed)
pnpm fetch:ffmpeg

# Develop (Vite on 1420 + Tauri window)
pnpm tauri dev

# Build the frontend only
pnpm build

# Package the portable zip (build + release compile + zip, roughly 5–10 minutes)
npm run package:win

# Rust-side checks and tests
cd src-tauri && cargo check && cargo test
```

### Artifacts

**Only a portable zip is shipped — no installer.**

- Artifact: `release/ZpurePlayer-win64-vX.Y.Z.zip`
- Extract and run. The archive contains:

  | File | Purpose |
  | --- | --- |
  | `ZpurePlayer.exe` | Main program |
  | `ffmpeg.exe` | Sidecar decoder (GPL build), **must sit next to the exe** |
  | `LICENSE` | Full GPL-3.0 text |
  | `README.md` | This document's Chinese counterpart |

- Data lives in `<exe dir>/data/`; copying the whole directory moves your playlists with it.
- The macOS dmg is planned for a later milestone and is not produced yet.

## Directory structure

```
.
├── AGENTS.md                    # entry point for AI assistants (red lines + common commands)
├── ai/skills/release.md         # release (version-bump) skill
├── scripts/
│   ├── fetch-ffmpeg.mjs         # download and place the ffmpeg sidecar
│   ├── package-portable.mjs     # build the portable zip
│   └── make-update-manifest.mjs # produce latest.json + bare exe
├── src/                         # frontend
│   ├── App.tsx
│   ├── components/              # ArtPanel / TitleBar / ListHead / TrackList / UpdateButton / UpdateModal …
│   ├── hooks/                   # useAudio / usePlayer / useStore / useCover / useFileDrop / useUpdateCheck
│   └── storage/                 # persist / media / importer / taskbar / update
└── src-tauri/                   # Rust side
    ├── app.manifest             # declares supportedOS (Win10/11) + PerMonitorV2
    ├── build.rs
    ├── tauri.conf.json
    ├── capabilities/default.json
    ├── binaries/                # ffmpeg sidecar (git-ignored)
    └── src/
        ├── lib.rs / main.rs
        ├── audio/               # ffmpeg decoding and cpal output
        ├── cover.rs / metadata.rs / scanner.rs / transcode.rs
        ├── storage.rs           # portable storage and schema migration
        ├── taskbar.rs           # thumbnail / buttons / dynamic icon
        ├── update.rs            # in-app updates
        └── window_fx.rs         # DWM corner and border suppression
```

## Where data is stored

Zpure Player is **portable**: playlists and settings are written next to the program, not to
`%APPDATA%`. Move the exe directory to a USB stick or another machine and your playlists come along.

| File | Contents |
| --- | --- |
| `<exe dir>/data/playlists.json` | Playlists, **including each track's absolute path**, plus the active playlist |
| `<exe dir>/data/settings.json` | Volume, play mode, window height |

In development (`pnpm tauri dev`) the exe lives in `src-tauri/target/debug/`, so data lands in
`src-tauri/target/debug/data/`.

### Fallback when read-only

If the program sits in a **read-only** location such as `C:\Program Files`, it falls back to:

```
%APPDATA%\ZpurePlayer\data\
```

A `warn` log line explains the fallback — it is never silent, so portable storage failing is not
mistaken for data loss. The `[zpure] data dir: <path>` line in the startup log reports the directory
actually in use.

### Write strategy

Every write is atomic: `xxx.json.tmp` → `fsync` → `rename`. A crash or power loss can never leave a
half-written JSON that corrupts your playlists.

## License

This project is released under the **GNU General Public License v3.0 (GPL-3.0)**; the full text is in
[`LICENSE`](./LICENSE).

GPL-3.0 is required because this product **bundles and distributes ffmpeg's full GPL build**
(which includes GPL-licensed components such as libx264), so the combined distribution must follow
GPL-compatible terms.

### About the bundled ffmpeg

- Binary source: the `win64-gpl` build from
  [BtbN/FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds)
  (`https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip`).
- That build is distributed under **GPL v3**. ffmpeg sources are available at:
  - Official repository: <https://git.ffmpeg.org/ffmpeg.git>
  - GitHub mirror: <https://github.com/FFmpeg/FFmpeg>
  - Download page: <https://ffmpeg.org/download.html>
- This project does not modify ffmpeg; it is invoked as a separate process (sidecar) and the license
  text plus source locations are shipped with the distribution as GPL-3.0 requires.
- The build configuration can be inspected with `ffmpeg -version` in the release package.

## Contributing

Issues and pull requests are welcome. By contributing code you agree to license it under GPL-3.0.
