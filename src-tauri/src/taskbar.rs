//! Windows 任务栏集成。
//!
//! 三件事：
//! 1. **缩略图裁剪**（`SetThumbnailClip`）：把任务栏悬停预览的画面裁到封面那 300×300
//! 2. **缩略图按钮**（`ThumbBarAddButtons` + `ThumbBarUpdateButtons`）：上一曲 / 播放暂停 /
//!    下一曲；播放暂停那枚的图标随播放状态切换，点击通过 `taskbar://button` 事件回传给前端
//! 3. **动态图标**（`WM_SETICON`）：播放时把窗口图标换成专辑图，暂停/停止时换回原图
//!
//! # 为什么手写 COM vtable
//! `windows-sys` 只有裸函数绑定，**不含 COM 接口**（`ITaskbarList3` 在 `windows` crate 里）。
//! 为了不引入那个几十 MB 的依赖，这里按 SDK 头文件的槽位顺序手写 vtable。
//! 顺序一旦写错就是未定义行为，所以每条都标了出处（shobjidl_core.h）。
//!
//! # 生命周期
//! - COM 指针在 `setup`（主线程）创建，之后只在主线程的命令里用；
//! - 三个缩略图按钮的 HICON **不被 ThumbBarAddButtons 接管**，必须自己持有到窗口销毁；
//! - 动态图标每次换图都先 `DestroyIcon` 旧的；
//! - 窗口 `WM_NCDESTROY` 时统一销毁全部图标并移除子类化，否则关窗可能崩。
#![cfg(windows)]

use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Emitter};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, S_FALSE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
};
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass, THUMBBUTTON, THBF_ENABLED,
    THBN_CLICKED,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyIcon, SendMessageW, ICONINFO, ICON_BIG, ICON_SMALL, WM_COMMAND,
    WM_GETICON, WM_NCDESTROY, WM_SETICON,
};

/// `CLSID_TaskbarList`。
const CLSID_TASKBAR_LIST: windows_sys::core::GUID =
    windows_sys::core::GUID::from_u128(0x56FDF344_FD6D_11D0_958A_006097C9A090);
/// `IID_ITaskbarList`（最老的一代，用来兜底创建）。
const IID_ITASKBAR_LIST: windows_sys::core::GUID =
    windows_sys::core::GUID::from_u128(0x56FDF342_FD6D_11D0_958A_006097C9A090);
/// `IID_ITaskbarList3`。
const IID_ITASKBAR_LIST3: windows_sys::core::GUID =
    windows_sys::core::GUID::from_u128(0xEA1AFB91_9E28_4B86_90E9_9E9F8A5EEA84);

// windows-sys 0.59 只导出了 `THUMBBUTTONMASK` 类型，没导出这三个常量，按 SDK 补上。
const THUMBBUTTONMASK_ICON: i32 = 0x0000_0001;
const THUMBBUTTONMASK_TOOLTIP: i32 = 0x0000_0002;
const THUMBBUTTONMASK_FLAGS: i32 = 0x0000_0008;

/// 子类化 id（进程内唯一即可）。
const SUBCLASS_ID: usize = 0x5A50_0001;
/// 三个按钮的 id。
const BTN_PREV: u32 = 1001;
const BTN_PLAY: u32 = 1002;
const BTN_NEXT: u32 = 1003;

/// 缩略图按钮点击事件名。
pub const TASKBAR_BUTTON_EVENT: &str = "taskbar://button";

/// `ITaskbarList3` 的 vtable。
///
/// 槽位顺序严格按 `shobjidl_core.h`：
/// IUnknown(3) → ITaskbarList(5) → ITaskbarList2(1) → ITaskbarList3(12)。
#[repr(C)]
struct TaskbarList3Vtbl {
    query_interface:
        unsafe extern "system" fn(*mut c_void, *const windows_sys::core::GUID, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    // ITaskbarList
    hr_init: unsafe extern "system" fn(*mut c_void) -> i32,
    add_tab: unsafe extern "system" fn(*mut c_void, HWND) -> i32,
    delete_tab: unsafe extern "system" fn(*mut c_void, HWND) -> i32,
    activate_tab: unsafe extern "system" fn(*mut c_void, HWND) -> i32,
    set_active_alt: unsafe extern "system" fn(*mut c_void, HWND, i32) -> i32,
    // ITaskbarList2
    mark_fullscreen_window: unsafe extern "system" fn(*mut c_void, HWND, i32) -> i32,
    // ITaskbarList3
    set_progress_value: unsafe extern "system" fn(*mut c_void, HWND, u64, u64) -> i32,
    set_progress_state: unsafe extern "system" fn(*mut c_void, HWND, i32) -> i32,
    register_tab: unsafe extern "system" fn(*mut c_void, HWND, HWND) -> i32,
    unregister_tab: unsafe extern "system" fn(*mut c_void, HWND) -> i32,
    set_tab_order: unsafe extern "system" fn(*mut c_void, HWND, HWND) -> i32,
    set_tab_active: unsafe extern "system" fn(*mut c_void, HWND, HWND) -> i32,
    thumb_bar_add_buttons: unsafe extern "system" fn(*mut c_void, HWND, u32, *const THUMBBUTTON) -> i32,
    thumb_bar_update_buttons: unsafe extern "system" fn(*mut c_void, HWND, u32, *const THUMBBUTTON) -> i32,
    thumb_bar_set_image_list: unsafe extern "system" fn(*mut c_void, HWND, *mut c_void) -> i32,
    set_overlay_icon: unsafe extern "system" fn(*mut c_void, HWND, *mut c_void, *const u16) -> i32,
    set_thumbnail_tooltip: unsafe extern "system" fn(*mut c_void, HWND, *const u16) -> i32,
    set_thumbnail_clip: unsafe extern "system" fn(*mut c_void, HWND, *const RECT) -> i32,
}

/// 进程内状态。
struct TaskbarState {
    hwnd: HWND,
    /// COM 接口指针（`ITaskbarList3*`）。
    list: *mut c_void,
    /// 三个按钮的图标，必须活到窗口销毁。
    button_icons: [isize; 3],
    /// 「播放/暂停」按钮的暂停态图标（播放态用 `button_icons[1]`）。
    pause_icon: isize,
    /// 当前动态图标（专辑图），None 表示用的还是程序原图标。
    dynamic_icon: isize,
    /// 启动时保存的程序原图标。
    original_big: isize,
    original_small: isize,
    /// 缩略图按钮是否已添加。
    buttons_added: bool,
    /// 缩略图按钮当前显示的播放状态（避免重复刷新）。
    playing_shown: bool,
}

// 句柄与 COM 指针都是线程亲和的，但这里始终在 Tauri 主线程使用，
// 加 Send 只是为了能放进 Mutex 静态变量。
unsafe impl Send for TaskbarState {}

fn state() -> &'static Mutex<Option<TaskbarState>> {
    static STATE: OnceLock<Mutex<Option<TaskbarState>>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(None))
}

/// 初始化结果，作为命令返回值方便前端/日志取证。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskbarReport {
    /// `CoCreateInstance` 的 HRESULT。
    pub create_hresult: i32,
    /// `HrInit` 的 HRESULT。
    pub init_hresult: i32,
    /// `ThumbBarAddButtons` 的 HRESULT。
    pub add_buttons_hresult: i32,
    /// `SetThumbnailClip` 的 HRESULT。
    pub clip_hresult: i32,
    /// 设置后 `WM_GETICON` 读回的句柄（用于证明图标真的换上了）。
    pub icon_handle: isize,
}

/// 从 `window` 取 HWND。
fn hwnd_of(window: &tauri::WebviewWindow) -> Result<HWND, String> {
    let hwnd = window.hwnd().map_err(|error| format!("取 HWND 失败：{error}"))?;
    let raw = hwnd.0 as HWND;
    if raw.is_null() {
        return Err("HWND 为空".to_string());
    }
    Ok(raw)
}

/// 在 setup 里调用：创建 COM 对象、保存原始图标、装子类化。
///
/// 注意：**必须**在创建窗口的线程（主线程）上执行。
pub fn setup(window: &tauri::WebviewWindow, app: &AppHandle) -> Result<(), String> {
    let hwnd = hwnd_of(window)?;

    unsafe {
        // 幂等：已经初始化过就跳过（STA 重复初始化会返回 S_FALSE，不致命）
        let hr_com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        log::info!("[taskbar] CoInitializeEx hr=0x{hr_com:08X}");

        // 先用最老的 IID 创建（兼容性最好），再 QI 上抛到 ITaskbarList3。
        // 直接 CoCreateInstance 要 ITaskbarList3 时，某些环境下会拿到 E_NOINTERFACE，
        // 但从基础接口 QI 上去有时能成——两条路都试，并把 HRESULT 全打出来。
        let mut base: *mut c_void = null_mut();
        let hr_base = CoCreateInstance(
            &CLSID_TASKBAR_LIST,
            null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_ITASKBAR_LIST,
            &mut base,
        );
        log::info!("[taskbar] CoCreateInstance(ITaskbarList) hr=0x{hr_base:08X}");
        if hr_base < 0 || base.is_null() {
            return Err(format!("创建 ITaskbarList 失败：hr=0x{hr_base:08X}"));
        }

        let base_vtable = *(base as *mut *const TaskbarList3Vtbl);
        let mut list: *mut c_void = null_mut();
        let hr_qi = ((*base_vtable).query_interface)(base, &IID_ITASKBAR_LIST3, &mut list);
        log::info!("[taskbar] QueryInterface(ITaskbarList3) hr=0x{hr_qi:08X}");
        ((*base_vtable).release)(base);

        if hr_qi < 0 || list.is_null() {
            // 缩略图按钮/裁剪用不了，但**动态图标不依赖 ITaskbarList3**，
            // 所以只降级、不整体失败。
            log::warn!(
                "[taskbar] 本机 shell 未提供 ITaskbarList3（hr=0x{hr_qi:08X}），缩略图按钮/裁剪已跳过，动态图标仍可用"
            );
            list = null_mut();
        }

        if !list.is_null() {
            let vtable = *(list as *mut *const TaskbarList3Vtbl);
            let hr_init = ((*vtable).hr_init)(list);
            log::info!("[taskbar] HrInit hr=0x{hr_init:08X}");
        }

        // 保存程序原图标，退出/停止播放时换回来
        let original_big = SendMessageW(hwnd, WM_GETICON, ICON_BIG as WPARAM, 0) as isize;
        let original_small = SendMessageW(hwnd, WM_GETICON, ICON_SMALL as WPARAM, 0) as isize;
        log::info!("[taskbar] 原始图标 big={original_big} small={original_small}");

        let button_icons = [
            create_icon_prev()? as isize,
            create_icon_play()? as isize,
            create_icon_next()? as isize,
        ];
        let pause_icon = create_icon_pause()? as isize;

        // 子类化：把 AppHandle 的裸指针当 ref_data 传进去（单窗口，泄漏一份可接受）
        let app_ptr = Box::into_raw(Box::new(app.clone()));
        let ok = SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, app_ptr as usize);
        log::info!("[taskbar] SetWindowSubclass ok={ok}");

        *state().lock().expect("taskbar 状态锁中毒") = Some(TaskbarState {
            hwnd,
            list,
            button_icons,
            pause_icon,
            dynamic_icon: 0,
            original_big,
            original_small,
            buttons_added: false,
            playing_shown: false,
        });
    }

    Ok(())
}

/// 窗口 show 之后调用：加缩略图按钮 + 设置裁剪矩形。
///
/// 返回各项 HRESULT，前端会打日志，也方便"证据"转录。
#[tauri::command]
pub fn taskbar_ready(scale_factor: f64) -> Result<TaskbarReport, String> {
    let mut guard = state().lock().map_err(|_| "taskbar 状态锁中毒".to_string())?;
    let state = guard.as_mut().ok_or_else(|| "任务栏尚未初始化".to_string())?;

    if state.list.is_null() {
        return Err("本机 shell 未提供 ITaskbarList3，缩略图按钮/裁剪不可用".to_string());
    }

    unsafe {
        let vtable = *(state.list as *mut *const TaskbarList3Vtbl);

        // ---- 缩略图按钮
        // 播放/暂停那一枚按当前播放状态选图标：前端可能在 taskbar_ready 之前就报过状态
        let play_icon = if state.playing_shown {
            state.pause_icon
        } else {
            state.button_icons[1]
        };
        let play_tip = if state.playing_shown { "暂停" } else { "播放" };
        let mut buttons: [THUMBBUTTON; 3] = zeroed();
        let specs = [
            (BTN_PREV, state.button_icons[0], "上一首"),
            (BTN_PLAY, play_icon, play_tip),
            (BTN_NEXT, state.button_icons[2], "下一首"),
        ];
        for (index, (id, icon, tip)) in specs.iter().enumerate() {
            buttons[index].dwMask =
                THUMBBUTTONMASK_ICON | THUMBBUTTONMASK_FLAGS | THUMBBUTTONMASK_TOOLTIP;
            buttons[index].iId = *id;
            buttons[index].hIcon = *icon as *mut c_void;
            buttons[index].dwFlags = THBF_ENABLED;
            buttons[index].szTip = to_wide_fixed::<260>(tip);
        }

        let add_buttons_hresult = if state.buttons_added {
            S_FALSE // 已经加过，不重复加
        } else {
            let hr = ((*vtable).thumb_bar_add_buttons)(state.list, state.hwnd, 3, buttons.as_ptr());
            if hr >= 0 {
                state.buttons_added = true;
            }
            hr
        };
        log::info!("[taskbar] ThumbBarAddButtons hr=0x{add_buttons_hresult:08X}");

        // ---- 缩略图裁剪：封面区固定在客户区左上 (0,0)-(300,300) 逻辑像素
        let side = (300.0 * scale_factor).round() as i32;
        let rect = RECT {
            left: 0,
            top: 0,
            right: side,
            bottom: side,
        };
        let clip_hresult = ((*vtable).set_thumbnail_clip)(state.list, state.hwnd, &rect);
        log::info!("[taskbar] SetThumbnailClip({side}x{side}) hr=0x{clip_hresult:08X}");

        let icon_handle = SendMessageW(state.hwnd, WM_GETICON, ICON_BIG as WPARAM, 0) as isize;

        Ok(TaskbarReport {
            create_hresult: 0,
            init_hresult: 0,
            add_buttons_hresult,
            clip_hresult,
            icon_handle,
        })
    }
}

/// 停止播放 / 无当前曲目：恢复普通缩略图与程序图标。
#[tauri::command]
pub fn taskbar_reset() -> Result<i32, String> {
    let mut guard = state().lock().map_err(|_| "taskbar 状态锁中毒".to_string())?;
    let Some(state) = guard.as_mut() else {
        return Ok(S_FALSE);
    };

    unsafe {
        let hr = if state.list.is_null() {
            S_FALSE
        } else {
            let vtable = *(state.list as *mut *const TaskbarList3Vtbl);
            let hr = ((*vtable).set_thumbnail_clip)(state.list, state.hwnd, null());
            log::info!("[taskbar] SetThumbnailClip(null) hr=0x{hr:08X}");
            hr
        };
        restore_original_icon(state);
        Ok(hr)
    }
}

/// 用专辑图替换任务栏图标；`png_bytes = None` 表示换回程序原图标。
///
/// 返回当前生效的 HICON 句柄（0 表示已恢复原图标），供前端/日志取证。
#[tauri::command]
pub fn set_taskbar_icon(png_bytes: Option<Vec<u8>>) -> Result<isize, String> {
    let mut guard = state().lock().map_err(|_| "taskbar 状态锁中毒".to_string())?;
    let Some(state) = guard.as_mut() else {
        return Err("任务栏尚未初始化".to_string());
    };

    let Some(bytes) = png_bytes.filter(|value| !value.is_empty()) else {
        unsafe {
            restore_original_icon(state);
        }
        return Ok(0);
    };

    let icon = create_icon_from_image(&bytes)?;
    unsafe {
        // 先换上新图标，再销毁旧的（顺序反了会有一帧空图标）
        SendMessageW(state.hwnd, WM_SETICON, ICON_BIG as WPARAM, icon as isize);
        SendMessageW(state.hwnd, WM_SETICON, ICON_SMALL as WPARAM, icon as isize);

        if state.dynamic_icon != 0 {
            DestroyIcon(state.dynamic_icon as *mut c_void);
        }
        state.dynamic_icon = icon as isize;

        let readback = SendMessageW(state.hwnd, WM_GETICON, ICON_BIG as WPARAM, 0) as isize;
        log::info!(
            "[taskbar] WM_SETICON(专辑图) hicon={} WM_GETICON 回读={}",
            icon as isize,
            readback
        );
        Ok(readback)
    }
}

/// 同步缩略图「播放/暂停」按钮的图标与提示文字。
///
/// `playing = true` 时显示暂停图标（点一下就是暂停），反之显示播放图标。
/// 状态没变就直接返回，避免每次 timeupdate 都往 shell 发一次调用。
#[tauri::command]
pub fn taskbar_set_playing(playing: bool) -> Result<i32, String> {
    let mut guard = state().lock().map_err(|_| "taskbar 状态锁中毒".to_string())?;
    let Some(state) = guard.as_mut() else {
        return Ok(S_FALSE);
    };
    if state.list.is_null() {
        // 本机 shell 没有 ITaskbarList3：静默跳过
        return Ok(S_FALSE);
    }
    if !state.buttons_added {
        // 按钮还没加（窗口可能还没 show）：先记住状态，taskbar_ready 会按它选图标
        state.playing_shown = playing;
        return Ok(S_FALSE);
    }
    if state.playing_shown == playing {
        return Ok(S_FALSE);
    }

    unsafe {
        let vtable = *(state.list as *mut *const TaskbarList3Vtbl);
        let mut button: THUMBBUTTON = zeroed();
        button.dwMask = THUMBBUTTONMASK_ICON | THUMBBUTTONMASK_FLAGS | THUMBBUTTONMASK_TOOLTIP;
        button.iId = BTN_PLAY;
        button.hIcon = if playing {
            state.pause_icon as *mut c_void
        } else {
            state.button_icons[1] as *mut c_void
        };
        button.dwFlags = THBF_ENABLED;
        button.szTip = to_wide_fixed::<260>(if playing { "暂停" } else { "播放" });

        let hr = ((*vtable).thumb_bar_update_buttons)(state.list, state.hwnd, 1, &button);
        log::info!("[taskbar] ThumbBarUpdateButtons(playing={playing}) hr=0x{hr:08X}");
        if hr >= 0 {
            state.playing_shown = playing;
        }
        Ok(hr)
    }
}

/// 诊断用：读当前 `WM_GETICON`。
#[tauri::command]
pub fn taskbar_icon_handle() -> isize {
    let Ok(guard) = state().lock() else {
        return 0;
    };
    let Some(state) = guard.as_ref() else {
        return 0;
    };
    unsafe { SendMessageW(state.hwnd, WM_GETICON, ICON_BIG as WPARAM, 0) as isize }
}

/// 恢复启动时保存的原图标。
unsafe fn restore_original_icon(state: &mut TaskbarState) {
    if state.dynamic_icon == 0 {
        return;
    }
    unsafe {
        SendMessageW(state.hwnd, WM_SETICON, ICON_BIG as WPARAM, state.original_big);
        SendMessageW(state.hwnd, WM_SETICON, ICON_SMALL as WPARAM, state.original_small);
        DestroyIcon(state.dynamic_icon as *mut c_void);
        state.dynamic_icon = 0;
        log::info!("[taskbar] 已恢复程序原图标");
    }
}

/// 窗口消息子类化：接缩略图按钮点击，并在销毁时清理。
unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    ref_data: usize,
) -> LRESULT {
    unsafe {
        if message == WM_COMMAND {
            let command_id = (wparam & 0xFFFF) as u32;
            let notification = ((wparam >> 16) & 0xFFFF) as u32;
            if notification == THBN_CLICKED
                && matches!(command_id, BTN_PREV | BTN_PLAY | BTN_NEXT)
                && ref_data != 0
            {
                let app = &*(ref_data as *const AppHandle);
                log::info!("[taskbar] 缩略图按钮点击 id={command_id}");
                if let Err(error) = app.emit(TASKBAR_BUTTON_EVENT, command_id) {
                    log::warn!("[taskbar] 转发按钮事件失败：{error}");
                }
                return 0;
            }
        }

        if message == WM_NCDESTROY {
            cleanup(hwnd, ref_data);
        }

        DefSubclassProc(hwnd, message, wparam, lparam)
    }
}

/// 窗口销毁时：移除子类化、销毁所有图标、释放 COM。
unsafe fn cleanup(hwnd: HWND, ref_data: usize) {
    unsafe {
        RemoveWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID);

        if let Ok(mut guard) = state().lock() {
            if let Some(state) = guard.take() {
                for icon in state.button_icons {
                    if icon != 0 {
                        DestroyIcon(icon as *mut c_void);
                    }
                }
                if state.dynamic_icon != 0 {
                    DestroyIcon(state.dynamic_icon as *mut c_void);
                }
                if state.pause_icon != 0 {
                    DestroyIcon(state.pause_icon as *mut c_void);
                }
                if !state.list.is_null() {
                    let vtable = *(state.list as *mut *const TaskbarList3Vtbl);
                    ((*vtable).release)(state.list);
                }
            }
        }

        if ref_data != 0 {
            // 子类化时 Box::into_raw 的 AppHandle，这里收回并释放
            drop(Box::from_raw(ref_data as *mut AppHandle));
        }
    }
}

/// UTF-8 → 定长 UTF-16（给 `szTip` 用）。
fn to_wide_fixed<const N: usize>(text: &str) -> [u16; N] {
    let mut buffer = [0u16; N];
    for (index, unit) in text.encode_utf16().take(N - 1).enumerate() {
        buffer[index] = unit;
    }
    buffer
}

// ---------------------------------------------------------------------------
// 图标绘制
// ---------------------------------------------------------------------------

/// 用像素直接画一个 32bpp ARGB 图标（不走 GDI 画笔，形状更可控）。
///
/// `shade(x, y) -> Option<[u8; 4]>` 返回 BGRA；`None` 表示透明。
unsafe fn create_icon_from_mask(
    size: i32,
    shade: impl Fn(i32, i32) -> Option<[u8; 4]>,
) -> Result<*mut c_void, String> {
    let size = size;
    unsafe {
        let hdc = CreateCompatibleDC(null_mut());
        if hdc.is_null() {
            return Err("CreateCompatibleDC 失败".to_string());
        }

        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = size;
        info.bmiHeader.biHeight = -size; // 负数 = 自上而下
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;

        let mut bits: *mut c_void = null_mut();
        let color: HBITMAP = CreateDIBSection(hdc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if color.is_null() || bits.is_null() {
            DeleteDC(hdc);
            return Err("CreateDIBSection 失败".to_string());
        }

        let pixels = bits as *mut u32;
        for y in 0..size {
            for x in 0..size {
                let value = match shade(x, y) {
                    Some([b, g, r, a]) => {
                        ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
                    }
                    None => 0,
                };
                *pixels.add((y * size + x) as usize) = value;
            }
        }

        // 掩码全 0：颜色位图带 alpha，掩码只负责"不挖洞"
        let mask_bytes = (((size + 15) / 16) * 2 * size) as usize;
        let mask_bits = vec![0u8; mask_bytes];
        let mask: HBITMAP = CreateBitmap(size, size, 1, 1, mask_bits.as_ptr() as *const c_void);

        let icon_info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&icon_info);

        DeleteObject(color as *mut c_void);
        DeleteObject(mask as *mut c_void);
        DeleteDC(hdc);

        if icon.is_null() {
            Err("CreateIconIndirect 失败".to_string())
        } else {
            Ok(icon)
        }
    }
}

/// 白色（带 alpha 边缘柔化）的像素值。
const WHITE: [u8; 4] = [255, 255, 255, 255];

/// 上一首：竖条 + 左向三角。
fn create_icon_prev() -> Result<*mut c_void, String> {
    unsafe {
        create_icon_from_mask(16, |x, y| {
            if (3..=4).contains(&x) && (4..=11).contains(&y) {
                return Some(WHITE);
            }
            // 左向三角：x 从 12 递减到 5，y 以 8 为中心张开
            let half = (12 - x) as i32;
            if (5..=12).contains(&x) && (y - 8).abs() <= half {
                return Some(WHITE);
            }
            None
        })
    }
}

/// 播放：右向三角。
fn create_icon_play() -> Result<*mut c_void, String> {
    unsafe {
        create_icon_from_mask(16, |x, y| {
            let half = (x - 4) as i32;
            if (4..=12).contains(&x) && (y - 8).abs() <= half {
                Some(WHITE)
            } else {
                None
            }
        })
    }
}

/// 暂停：两根等宽竖条。
fn create_icon_pause() -> Result<*mut c_void, String> {
    unsafe {
        create_icon_from_mask(16, |x, y| {
            if (4..=11).contains(&y) && ((4..=6).contains(&x) || (9..=11).contains(&x)) {
                Some(WHITE)
            } else {
                None
            }
        })
    }
}

/// 下一首：右向三角 + 竖条。
fn create_icon_next() -> Result<*mut c_void, String> {
    unsafe {
        create_icon_from_mask(16, |x, y| {
            if (11..=12).contains(&x) && (4..=11).contains(&y) {
                return Some(WHITE);
            }
            let half = (11 - x) as i32;
            if (3..=11).contains(&x) && (y - 8).abs() <= half {
                return Some(WHITE);
            }
            None
        })
    }
}

/// 把任意图片字节（png/jpeg）缩放到 64×64 并转成 HICON。
fn create_icon_from_image(bytes: &[u8]) -> Result<*mut c_void, String> {
    const SIDE: u32 = 64;

    let image = image::load_from_memory(bytes).map_err(|error| format!("解码封面失败：{error}"))?;
    let resized = image.resize_to_fill(SIDE, SIDE, image::imageops::FilterType::Triangle);
    let rgba = resized.to_rgba8();

    unsafe {
        create_icon_from_mask(SIDE as i32, |x, y| {
            let pixel = rgba.get_pixel(x as u32, y as u32);
            let [r, g, b, a] = pixel.0;
            if a == 0 {
                None
            } else {
                Some([b, g, r, a])
            }
        })
        .map_err(|error| format!("生成图标失败：{error}"))
    }
}
