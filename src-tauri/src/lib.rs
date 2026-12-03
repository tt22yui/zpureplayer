//! Zpure Player 的 Rust 侧入口。
//!
//! 负责：创建窗口（配置见 `tauri.conf.json`）、注册数据读写命令、
//! 启动时打印数据目录并做一次非致命的音频自检。
//!
//! 单实例锁必须**第一个**注册（`tauri-plugin-single-instance` 的要求）：
//! 便携模式下数据文件就在 exe 旁边，两个实例会各自 300ms 覆盖同一个
//! `data/playlists.json`，后写的赢、先写的改动直接丢。

use tauri::Manager;

pub mod audio;
pub mod cover;
pub mod metadata;
pub mod probe;
pub mod scanner;
pub mod storage;
pub mod taskbar;
pub mod transcode;
pub mod update;
pub mod window_fx;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 替身进程分流：**必须排在任何初始化之前**（尤其是数据目录与 WebView2 用户目录）。
    // 它们要做的事是「等旧进程退出」，而旧进程此刻正握着 data/ 与窗口状态。
    let args: Vec<String> = std::env::args().collect();
    if let Some(index) = args.iter().position(|arg| arg == "--apply-update") {
        let pid = args
            .get(index + 1)
            .and_then(|text| text.parse::<u32>().ok())
            .unwrap_or(0);
        update::run_replacer(pid);
        return;
    }
    if let Some(index) = args.iter().position(|arg| arg == "--relaunch") {
        let pid = args
            .get(index + 1)
            .and_then(|text| text.parse::<u32>().ok())
            .unwrap_or(0);
        update::run_relauncher(pid);
        return;
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            // 第二个实例被拦下：把已有窗口叫到前台，然后由插件负责退出自己
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .invoke_handler(tauri::generate_handler![
            storage::load_data,
            storage::save_data,
            probe::file_size,
            transcode::ensure_playable,
            cover::get_cover,
            metadata::get_metadata,
            scanner::scan_paths,
            taskbar::taskbar_ready,
            taskbar::taskbar_reset,
            taskbar::set_taskbar_icon,
            taskbar::taskbar_set_playing,
            taskbar::taskbar_icon_handle,
            update::check_update,
            update::start_update,
            update::apply_update_and_restart,
            update::restart_app
        ])
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }

            // 数据目录必须在启动时就确定并打日志：便携存储的落盘位置是产品承诺，
            // 一旦静默回退到 %APPDATA%，用户会以为绿色版失效。
            let data_dir = storage::ensure_data_dir();
            log::info!("数据目录：{}", data_dir.display());
            println!("[zpure] 数据目录：{}", data_dir.display());

            // 清理上一轮更新的下载半成品；.old.exe 由 10 秒定时器延迟清理
            update::cleanup_leftovers();
            update::schedule_backup_cleanup();

            // 启动时清一次转码缓存，避免长期使用把磁盘吃满
            transcode::prune_cache(&transcode::cache_dir());

            // 透明度/圆角由 CSS 负责，但要先关掉 Win11 自带的圆角与强调色边框，
            // 否则两套圆角会叠成"双圆角"。窗口此时还是 visible:false，
            // 等前端画完两帧再 show()，避免透明窗口闪一帧空白。
            if let Some(window) = app.get_webview_window("main") {
                window_fx::tune_main_window(&window);
                // 任务栏集成：COM 必须在主线程创建（setup 就在主线程）
                if let Err(error) = taskbar::setup(&window, app.handle()) {
                    log::warn!("任务栏集成初始化失败：{error}");
                }
                // 高度必须在 show() 之前恢复，否则用户会看到窗口跳一下
                restore_window_height(&window);
            } else {
                log::warn!("setup 阶段没找到 main 窗口，跳过 DWM 微调");
            }

            // 启动自检：ffmpeg 边车与音频输出设备。失败只记日志，不阻塞窗口。
            match audio::ffmpeg_decoder::resolve_ffmpeg_path() {
                Some(path) => log::info!("ffmpeg 边车已就绪：{}", path.display()),
                None => log::warn!(
                    "未找到 ffmpeg 边车，ape/wma/dsf/dff 格式将无法播放；请执行 `pnpm fetch:ffmpeg`"
                ),
            }
            match audio::output::default_output_info() {
                Ok(info) => log::info!(
                    "默认音频输出设备：{} ({} Hz, {} ch)",
                    info.name,
                    info.default_sample_rate,
                    info.channels
                ),
                Err(error) => log::warn!("音频输出设备探测失败：{error:#}"),
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}

/// 窗口固定宽度（逻辑像素），与 `tauri.conf.json` 保持一致。
const WINDOW_WIDTH: f64 = 300.0;
/// 默认高度。
const DEFAULT_WINDOW_HEIGHT: f64 = 620.0;
/// 最小高度。
const MIN_WINDOW_HEIGHT: f64 = 420.0;
/// 距屏幕工作区底部至少留出的逻辑像素。
const BOTTOM_MARGIN: f64 = 40.0;

/// 读回上次的窗口高度并应用。
///
/// 为什么放在 Rust 侧而不是前端：前端要等 store 异步 hydrate 才知道高度，
/// 那时窗口已经显示，用户会看到一次高度跳变。这里在 `setup` 里同步完成，
/// 早于前端两帧后的 `show()`。
fn restore_window_height(window: &tauri::WebviewWindow) {
    let settings_path = storage::ensure_data_dir().join(storage::DataKind::Settings.file_name());
    let stored_height = storage::load_at(storage::DataKind::Settings, &settings_path)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|value| {
            value
                .get("window")
                .and_then(|window| window.get("height"))
                .and_then(serde_json::Value::as_f64)
        });

    let max_height = window
        .current_monitor()
        .ok()
        .flatten()
        .map(|monitor| monitor.size().height as f64 / monitor.scale_factor() - BOTTOM_MARGIN)
        .unwrap_or(DEFAULT_WINDOW_HEIGHT)
        .max(MIN_WINDOW_HEIGHT);

    let height = stored_height
        .unwrap_or(DEFAULT_WINDOW_HEIGHT)
        .clamp(MIN_WINDOW_HEIGHT, max_height);

    match window.set_size(tauri::LogicalSize::new(WINDOW_WIDTH, height)) {
        Ok(()) => log::info!("窗口高度已恢复：{height}"),
        Err(error) => log::warn!("恢复窗口高度失败：{error}"),
    }
}
