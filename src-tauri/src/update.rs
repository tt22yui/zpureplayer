//! 在线升级：从 GitHub Releases 取清单，**原地替换 exe**。
//!
//! # 为什么不用 `tauri-plugin-updater`
//! 它在 Windows 上的安装环节是「跑 NSIS 安装器」，安装器会按自己的默认目录装。
//! 而本程序的数据目录（`data/` 里的歌单、设置、缓存）是**跟着 exe 走**的——
//! 装到别的目录，用户下次打开就是空列表，等于「数据丢了」。这是本项目最不能接受的
//! 结果。所以这里自己做：清单 → 下载到**同目录** → 起替换器等旧进程退出 → 换位 → 重启。
//! exe 路径一个字节都不变，旁边的 `data/` 自然还在。
//!
//! # 安全边界
//! 清单里的 `sha256` 只防「传了一半」和「拿错了文件」，**不构成防篡改**：
//! 清单和载荷在同一个 Release 里，能改 Release 的人能同时改两者。
//! 真正的可信边界是「谁有那个仓库的写权限」。
//!
//! # 与参考实现（另一项目的 update.rs）的差异
//! - **只有一个载荷**：只替换 exe，从不碰 `ffmpeg.exe`，也不碰 `data/`
//! - 清单里没有多文件概念
//! - 替换完直接 `spawn` 新 exe，没有第二条 relaunch 兜底路径
//!
//! # 残留文件策略（**别改回"启动即删"**）
//! - `<主名>.new.exe`（下载半成品）：**启动即删**，它没有任何保留价值
//! - `<主名>.old.exe`（上一版备份）：**启动时不删**，而是在启动后起一个 10 秒的
//!   一次性定时器，进程活满 10 秒才删。
//!
//! 为什么不是启动即删：`.old.exe` 是"新版本起不来"时用户**唯一**的退路——
//! 把 `.old.exe` 改个名就能回滚。如果启动就删，那么一旦新版本在启动阶段崩掉
//! （WebView2 起不来、缺 DLL、清单写错了版本），用户手上就只剩一个打不开的 exe。
//! 延迟 10 秒删除刚好覆盖这个风险窗口：能正常跑满 10 秒说明新版本是好的，
//! 此时清理干净不占空间；跑不满就说明有问题，备份还在。

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::Emitter;

/// 更新通道所在仓库（`owner/repo`）。
///
/// ⚠️ 占位值：用户还没建仓库。换仓时**这里和 `scripts/make-update-manifest.mjs` 两处一起改**。
pub const UPDATE_REPO: &str = "tt22yui/zpureplayer";

/// 清单地址。`ZPURE_UPDATE_BASE` 可覆盖目录，只为两件事：本机联调、紧急换源。
pub fn manifest_url() -> String {
    match std::env::var("ZPURE_UPDATE_BASE") {
        Ok(custom) if !custom.trim().is_empty() => {
            format!("{}/latest.json", custom.trim().trim_end_matches('/'))
        }
        _ => format!("https://github.com/{UPDATE_REPO}/releases/latest/download/latest.json"),
    }
}

/// GitHub 对没有 UA 的请求会直接 403。
const USER_AGENT: &str = concat!("ZpurePlayer/", env!("CARGO_PKG_VERSION"));

/// 更新包体积上限：清单被写坏时止损，别把用户磁盘写满。
const MAX_PACKAGE_BYTES: u64 = 200 * 1024 * 1024;

/// 下载落地的临时段名。扩展名必须还是 `exe`，否则资源管理器/杀软会拒绝执行。
const STAGED_TAG: &str = "new";
/// 换位时的备份段名（用户手改回去就是回滚）。
const BACKUP_TAG: &str = "old";

/// 查清单的整体超时。
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);

/* ============================== 文件名互推 ============================== */

fn split_name(path: &Path) -> (String, Option<String>) {
    let stem = path
        .file_stem()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "zpure-player".to_string());
    let ext = path.extension().map(|name| name.to_string_lossy().to_string());
    (stem, ext)
}

fn join_name(stem: &str, tag: Option<&str>, ext: Option<&str>) -> String {
    let mut name = stem.to_string();
    if let Some(tag) = tag {
        name.push('.');
        name.push_str(tag);
    }
    if let Some(ext) = ext {
        name.push('.');
        name.push_str(ext);
    }
    name
}

/// `zpure-player.exe` → `zpure-player.new.exe`
fn staged_path(exe: &Path) -> PathBuf {
    let (stem, ext) = split_name(exe);
    exe.with_file_name(join_name(&stem, Some(STAGED_TAG), ext.as_deref()))
}

/// `zpure-player.new.exe` → `zpure-player.exe`
fn target_name_of(staged: &Path) -> String {
    let (stem, ext) = split_name(staged);
    let stem = stem
        .strip_suffix(&format!(".{STAGED_TAG}"))
        .unwrap_or(&stem)
        .to_string();
    join_name(&stem, None, ext.as_deref())
}

/* ============================== 清单与版本 ============================== */

#[derive(Debug, Deserialize)]
struct Manifest {
    version: String,
    /// 载荷地址：绝对地址，或相对清单所在目录（联调用）。
    url: String,
    sha256: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    pub_date: String,
}

/// 给前端看的更新信息（不含下载地址与哈希，那是实现细节）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub current: String,
    pub notes: String,
    pub size: u64,
    pub pub_date: String,
    #[serde(skip_serializing)]
    pub url: String,
    #[serde(skip_serializing)]
    pub sha256: String,
}

/// `0.1.2` / `v0.1.2` → `(0,1,2)`；预发布后缀忽略。
pub fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let text = text.trim().trim_start_matches(['v', 'V']);
    let core = text.split(['-', '+']).next().unwrap_or("");
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// 远端是否比本地新。任一侧解析失败返回 false——宁可不更新，也不要误报。
pub fn is_newer(remote: &str, local: &str) -> bool {
    match (parse_version(remote), parse_version(local)) {
        (Some(remote), Some(local)) => remote > local,
        _ => false,
    }
}

/// 解析清单，判断要不要更新。纯函数，便于测试。
pub fn parse_manifest(
    text: &str,
    current: &str,
    relative_base: &str,
) -> Result<Option<UpdateInfo>, String> {
    let manifest: Manifest =
        serde_json::from_str(text).map_err(|error| format!("更新清单格式不对：{error}"))?;
    if !is_newer(&manifest.version, current) {
        return Ok(None);
    }
    let url = manifest.url.trim();
    if url.is_empty() || manifest.sha256.trim().is_empty() {
        return Err("更新清单缺少 url / sha256".to_string());
    }
    let url = if url.starts_with("http://") || url.starts_with("https://") {
        url.to_string()
    } else {
        format!(
            "{}/{}",
            relative_base.trim_end_matches('/'),
            url.trim_start_matches('/')
        )
    };
    // 不许「https 清单 → http 载荷」的降级（本机联调 base 本身就是 http，不拦）
    if relative_base.trim_start().starts_with("https://") && url.starts_with("http://") {
        return Err(format!("更新包地址必须使用 https（清单给出的地址：{url}）"));
    }
    Ok(Some(UpdateInfo {
        version: manifest
            .version
            .trim()
            .trim_start_matches(['v', 'V'])
            .to_string(),
        current: current.to_string(),
        notes: manifest.notes,
        size: manifest.size,
        pub_date: manifest.pub_date,
        url,
        sha256: manifest.sha256.trim().to_string(),
    }))
}

/// 清单所在目录（相对地址的基准）。
fn base_of(url: &str) -> String {
    match url.rfind('/') {
        Some(index) => url[..index].to_string(),
        None => url.to_string(),
    }
}

/// 同步查清单。
fn check(current: &str) -> Result<Option<UpdateInfo>, String> {
    let url = manifest_url();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(PROBE_TIMEOUT))
        .http_status_as_error(false)
        .build()
        .into();

    let mut response = agent
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|error| format!("连不上更新通道（{url}）：{error}"))?;

    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|error| format!("读不到更新清单：{error}"))?;

    match status {
        200 => parse_manifest(&text, current, &base_of(&url)),
        404 => Err(format!("更新通道上还没有 latest.json（{url}）")),
        other => Err(format!("更新通道返回 HTTP {other}（{url}）")),
    }
}

/// 前端调用：查更新。取不到就 `Err`，由前端静默处理。
#[tauri::command]
pub async fn check_update(current: String) -> Result<Option<UpdateInfo>, String> {
    // 阻塞 HTTP 丢到独立线程，避免卡住 async 运行时
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(check(&current));
    });
    rx.recv_timeout(PROBE_TIMEOUT + Duration::from_secs(2))
        .map_err(|_| "检查更新超时".to_string())?
}

/* ============================== 下载与校验 ============================== */

/// 下载进度（`update:progress` 事件载荷）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    /// `download` → `verify` → `launch`
    pub phase: &'static str,
    pub copied: u64,
    pub total: u64,
}

/// 每搬多少字节发一次进度（约 20 次/秒够平滑，又不刷爆 IPC）。
const PROGRESS_STEP: u64 = 256 * 1024;

/// 程序目录是否可写：真写一个探针文件，网络盘 / ACL 都能识别。
fn exe_dir_writable() -> bool {
    let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    else {
        return false;
    };
    let probe = dir.join(format!(".zpure-write-probe-{}", std::process::id()));
    match fs::File::create(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// 把载荷下载到 `<exe 目录>/<主名>.new.exe`，边下边算 sha256。
fn download_to(
    url: &str,
    info: &UpdateInfo,
    target: &Path,
    on_progress: &mut dyn FnMut(UpdateProgress),
) -> Result<(), String> {
    if info.size > MAX_PACKAGE_BYTES {
        return Err(format!(
            "更新包过大（清单声明 {} MB，上限 {} MB），已中止",
            info.size / 1024 / 1024,
            MAX_PACKAGE_BYTES / 1024 / 1024
        ));
    }

    // 下载不能设 timeout_global（会把读 body 也算进去），只约束连接与单次读
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(15)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .build()
        .into();

    let mut response = agent
        .get(url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|error| format!("连不上更新包地址（{url}）：{error}"))?;

    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("下载更新包失败：HTTP {status}（{url}）"));
    }

    let declared = response.body().content_length().unwrap_or(0);
    let total_size = if info.size > 0 { info.size } else { declared };

    let mut output =
        fs::File::create(target).map_err(|error| format!("写不进 {}：{error}", target.display()))?;

    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    let mut total = 0u64;
    on_progress(UpdateProgress {
        phase: "download",
        copied: 0,
        total: total_size,
    });
    let mut last_reported = 0u64;

    let mut input = response.body_mut().as_reader();
    let result = (|| -> std::io::Result<()> {
        loop {
            let read = input.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            total += read as u64;
            if total > MAX_PACKAGE_BYTES {
                return Err(std::io::Error::other("更新包超过体积上限，已中止"));
            }
            hasher.update(&buffer[..read]);
            output.write_all(&buffer[..read])?;
            if total - last_reported >= PROGRESS_STEP {
                last_reported = total;
                on_progress(UpdateProgress {
                    phase: "download",
                    copied: total,
                    total: total_size.max(total),
                });
            }
        }
        output.flush()
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(target);
        return Err(format!("下载中断：{error}"));
    }
    drop(output);

    if info.size > 0 && total != info.size {
        let _ = fs::remove_file(target);
        return Err(format!(
            "更新包大小对不上（清单 {} 字节，实际 {total} 字节），可能正在上传",
            info.size
        ));
    }

    on_progress(UpdateProgress {
        phase: "verify",
        copied: total,
        total: total_size.max(total),
    });
    let actual: String = hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    if !actual.eq_ignore_ascii_case(info.sha256.trim()) {
        let _ = fs::remove_file(target);
        return Err("更新包校验失败（sha256 不符），已丢弃".to_string());
    }
    Ok(())
}

/// 前端调用：下载。进度通过 `update:progress` 推送。
///
/// 这里重新查一次清单（而不是让前端把 `UpdateInfo` 传回来）：前端手里那份可能已经
/// 过期（用户开着弹窗很久），重查一次代价很小，却能避免下到一个已被替换的包。
#[tauri::command]
pub async fn start_update(app: tauri::AppHandle, current: String) -> Result<(), String> {
    let info = check(&current)?.ok_or_else(|| "已经是最新版本".to_string())?;

    let exe = std::env::current_exe().map_err(|error| format!("取不到自身路径：{error}"))?;
    if !exe_dir_writable() {
        return Err("程序目录不可写，无法自动更新。请手动下载新版本替换".to_string());
    }
    let target = staged_path(&exe);

    let emitter = app.clone();
    let mut on_progress = move |progress: UpdateProgress| {
        if let Err(error) = emitter.emit("update:progress", progress) {
            log::warn!("推送更新进度失败：{error}");
        }
    };

    let result = download_to(&info.url, &info, &target, &mut on_progress);
    if let Err(error) = &result {
        log::warn!("下载更新失败：{error}");
        let _ = app.emit(
            "update:progress",
            UpdateProgress {
                phase: "error",
                copied: 0,
                total: 0,
            },
        );
    }
    result
}

/* ============================== 换位与重启 ============================== */

/// 等旧进程退出（阻塞）。拿不到句柄就当作已退出，交给 swap 的重试兜底。
#[cfg(windows)]
fn wait_for_exit(pid: u32) {
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject};
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const INFINITE: u32 = 0xFFFF_FFFF;

    if pid == 0 {
        return;
    }
    // SAFETY: 只取同步句柄，不碰对方内存；失败（已退出/无权限）继续往下走
    let handle = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
    if !handle.is_null() {
        // SAFETY: 句柄有效，等待对方退出
        unsafe {
            WaitForSingleObject(handle, INFINITE);
        }
    }
    std::thread::sleep(Duration::from_millis(150));
}

#[cfg(not(windows))]
fn wait_for_exit(_pid: u32) {}

/// 把 `xxx.new.exe` 换成 `xxx.exe`，返回正式路径。
///
/// 先备份再换位，任何一步失败都尽量还原成能用的状态。
pub fn swap(staged: &Path) -> Result<PathBuf, String> {
    let dir = staged.parent().ok_or_else(|| "取不到程序目录".to_string())?;
    let target_name = target_name_of(staged);
    let (stem, ext) = split_name(Path::new(&target_name));
    let backup = dir.join(join_name(&stem, Some(BACKUP_TAG), ext.as_deref()));
    let target = dir.join(&target_name);

    let _ = fs::remove_file(&backup);

    let had_target = target.exists();
    if had_target {
        fs::rename(&target, &backup).map_err(|error| format!("备份旧版本失败：{error}"))?;
    }

    let mut last_error = None;
    for attempt in 0..8 {
        match fs::rename(staged, &target) {
            Ok(()) => {
                // 备份留着当回滚保险，下次更新时才覆盖
                return Ok(target);
            }
            Err(error) => {
                last_error = Some(error);
                std::thread::sleep(Duration::from_millis(120 + attempt * 60));
            }
        }
    }

    if had_target {
        let _ = fs::rename(&backup, &target);
    }
    Err(format!(
        "替换失败：{}",
        last_error.map(|e| e.to_string()).unwrap_or_default()
    ))
}

/// 启动指定 exe。
pub fn relaunch(target: &Path) -> Result<(), String> {
    let mut command = std::process::Command::new(target);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("启动新版本失败：{error}"))
}

/// 起替换器：**用新 exe 自己**带 `--apply-update <pid>` 启动，然后本进程退出。
///
/// 为什么把路径编码进 argv 里传（`--apply-update=<pid>:<staged>:<target>`）？
/// Windows 路径里带盘符冒号，用冒号分隔不可靠，所以这里沿用参考实现的做法：
/// 替换器就是 `<主名>.new.exe` 本身，落地路径 = 它自己的 `current_exe()`，
/// 目标路径 = 去掉 `.new` 段反推。零参数歧义。
pub fn launch_replacer(staged: &Path) -> Result<(), String> {
    let pid = std::process::id();
    let mut command = std::process::Command::new(staged);
    command.arg("--apply-update").arg(pid.to_string());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("启动替换器失败：{error}"))
}

/// 前端调用：替换并重启（**本进程会退出**）。
#[tauri::command]
pub fn apply_update_and_restart(app: tauri::AppHandle) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| format!("取不到自身路径：{error}"))?;
    let staged = staged_path(&exe);
    if !staged.is_file() {
        return Err("还没有下载好的更新包".to_string());
    }

    let _ = app.emit(
        "update:progress",
        UpdateProgress {
            phase: "launch",
            copied: 0,
            total: 0,
        },
    );
    launch_replacer(&staged)?;
    // 给前端一点时间收到 launch 事件再退出
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(400));
        std::process::exit(0);
    });
    Ok(())
}

/// 前端调用：重启程序（更新完成后用）。
#[tauri::command]
pub fn restart_app() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| format!("取不到自身路径：{error}"))?;
    let mut command = std::process::Command::new(&exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
        .arg("--relaunch")
        .arg(std::process::id().to_string())
        .spawn()
        .map_err(|error| format!("拉起重启进程失败：{error}"))?;
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(300));
        std::process::exit(0);
    });
    Ok(())
}

/// `--relaunch <pid>`：等旧进程退出再把同一个 exe 拉起来。
pub fn run_relauncher(wait_pid: u32) {
    wait_for_exit(wait_pid);
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let _ = relaunch(&exe);
    std::process::exit(0);
}

/// `--apply-update <pid>`：替换器主流程。不初始化任何 Tauri 状态。
pub fn run_replacer(wait_pid: u32) {
    wait_for_exit(wait_pid);

    let Ok(staged) = std::env::current_exe() else {
        std::process::exit(1);
    };

    match swap(&staged) {
        Ok(target) => {
            let _ = relaunch(&target);
        }
        Err(error) => {
            log::error!("替换失败：{error}");
            #[cfg(windows)]
            {
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    MessageBoxW, MB_ICONWARNING, MB_OK,
                };
                use std::ffi::OsStr;
                use std::os::windows::ffi::OsStrExt;
                let wide = |text: &str| -> Vec<u16> {
                    OsStr::new(text).encode_wide().chain(Some(0)).collect()
                };
                let body = wide(&format!(
                    "{error}\n\n原版本没有被破坏，重新打开原来的 exe 即可。"
                ));
                let caption = wide("Zpure Player · 更新失败");
                // SAFETY: 两个宽字符串都以 NUL 结尾
                unsafe {
                    MessageBoxW(
                        std::ptr::null_mut(),
                        body.as_ptr(),
                        caption.as_ptr(),
                        MB_OK | MB_ICONWARNING,
                    );
                }
            }
        }
    }
    std::process::exit(0);
}

/// 启动时清理**下载半成品**（`.new.exe`）。
///
/// 注意：**这里不删 `.old.exe`**，见文件头「残留文件策略」。
pub fn cleanup_leftovers() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let _ = fs::remove_file(staged_path(&exe));
}

/// 备份文件路径：`zpure-player.exe` → `zpure-player.old.exe`。
fn backup_path(exe: &Path) -> PathBuf {
    let (stem, ext) = split_name(exe);
    exe.with_file_name(join_name(&stem, Some(BACKUP_TAG), ext.as_deref()))
}

/// 启动后延迟清理 `.old.exe`（10 秒，进程活不下来就不删）。
///
/// 由 `setup` 调用一次；线程 detached，失败只是留个文件，不影响任何功能。
pub fn schedule_backup_cleanup() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let backup = backup_path(&exe);
    if !backup.is_file() {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(10));
        match fs::remove_file(&backup) {
            Ok(()) => log::info!("启动满 10 秒，已清理回滚备份：{}", backup.display()),
            Err(error) => log::warn!("清理回滚备份失败（不影响使用）：{error}"),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("系统时间应晚于 UNIX 纪元")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "zpure-update-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("创建临时目录失败");
        dir
    }

    #[test]
    fn parse_version_accepts_common_forms() {
        assert_eq!(parse_version("0.1.2"), Some((0, 1, 2)));
        assert_eq!(parse_version("v0.1.2"), Some((0, 1, 2)));
        assert_eq!(parse_version(" V1.2.3 "), Some((1, 2, 3)));
        assert_eq!(parse_version("1.2"), Some((1, 2, 0)));
        assert_eq!(parse_version("1"), Some((1, 0, 0)));
        assert_eq!(parse_version("1.2.3.4"), None);
        assert_eq!(parse_version("abc"), None);
    }

    #[test]
    fn is_newer_compares_numerically() {
        assert!(is_newer("0.1.2", "0.1.1"));
        assert!(!is_newer("0.1.1", "0.1.1"));
        assert!(!is_newer("0.1.1", "0.1.2"));
        // 不能按字符串比："0.1.10" 比 "0.1.9" 新
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(!is_newer("garbage", "0.1.1"));
    }

    #[test]
    fn manifest_requires_sha256() {
        let no_hash = r#"{"version":"0.1.2","url":"ZpurePlayer.exe"}"#;
        let error = parse_manifest(no_hash, "0.1.1", "https://example.com")
            .expect_err("缺 sha256 必须报错");
        assert!(error.contains("sha256"), "错误信息：{error}");

        let no_url = r#"{"version":"0.1.2","url":"","sha256":"abc"}"#;
        assert!(parse_manifest(no_url, "0.1.1", "https://example.com").is_err());
    }

    #[test]
    fn manifest_joins_relative_url() {
        let text = r#"{"version":"0.1.2","url":"ZpurePlayer.exe","sha256":"AB","size":10}"#;
        let info = parse_manifest(text, "0.1.1", "http://127.0.0.1:8099")
            .expect("应解析成功")
            .expect("应判定有新版本");
        assert_eq!(info.url, "http://127.0.0.1:8099/ZpurePlayer.exe");
        assert_eq!(info.version, "0.1.2");
        assert_eq!(info.current, "0.1.1");
    }

    #[test]
    fn manifest_keeps_absolute_url() {
        let text = r#"{"version":"v0.1.2","url":"https://cdn.example.com/a.exe","sha256":"ab"}"#;
        let info = parse_manifest(text, "0.1.1", "https://github.com/x/y/releases/latest/download")
            .expect("应解析成功")
            .expect("应判定有新版本");
        assert_eq!(info.url, "https://cdn.example.com/a.exe");
        assert_eq!(info.version, "0.1.2");
    }

    #[test]
    fn same_version_is_not_an_update() {
        let text = r#"{"version":"0.1.1","url":"ZpurePlayer.exe","sha256":"ab"}"#;
        assert!(parse_manifest(text, "0.1.1", "http://x").expect("应成功").is_none());
    }

    #[test]
    fn rejects_https_manifest_pointing_at_http_payload() {
        let text = r#"{"version":"0.1.2","url":"http://evil.example.com/a.exe","sha256":"ab"}"#;
        let error = parse_manifest(text, "0.1.1", "https://github.com/x/y")
            .expect_err("必须拒绝 http 载荷");
        assert!(error.contains("https"), "错误信息：{error}");
    }

    /// 替换逻辑：app.exe + app.new.exe → app.exe 内容变成 new，且 .old 备份存在。
    #[test]
    fn swap_replaces_and_keeps_backup() {
        let dir = temp_dir("swap");
        let target = dir.join("app.exe");
        fs::write(&target, b"OLD-BINARY").expect("写旧版本失败");

        let staged = dir.join("app.new.exe");
        fs::write(&staged, b"NEW-BINARY").expect("写新版本失败");

        let result = swap(&staged).expect("替换应成功");
        assert_eq!(result, target);
        assert_eq!(fs::read(&target).expect("读目标失败"), b"NEW-BINARY");
        assert!(!staged.exists(), "落地文件应已被搬走");
        assert!(dir.join("app.old.exe").is_file(), "应留下 .old 备份");
        assert_eq!(
            fs::read(dir.join("app.old.exe")).expect("读备份失败"),
            b"OLD-BINARY"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// 目标不存在时也能换位（首次安装场景）。
    #[test]
    fn swap_works_without_existing_target() {
        let dir = temp_dir("swap-fresh");
        let staged = dir.join("app.new.exe");
        fs::write(&staged, b"NEW").expect("写失败");

        let result = swap(&staged).expect("替换应成功");
        assert_eq!(fs::read(&result).expect("读失败"), b"NEW");
        assert!(!dir.join("app.old.exe").exists(), "没有旧版本就不该有备份");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn staged_and_target_names_round_trip() {
        let exe = Path::new("D:/app/zpure-player.exe");
        let staged = staged_path(exe);
        assert_eq!(staged.file_name().unwrap(), "zpure-player.new.exe");
        assert_eq!(target_name_of(&staged), "zpure-player.exe");
    }
}
