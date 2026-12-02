//! 窗口外观微调（仅 Windows 有意义）。
//!
//! Win11 会给每个窗口加两层"系统装饰"，和我们要的 CSS 圆角外壳直接打架：
//! 1. **DWM 自动圆角**：Win11 默认给顶层窗口加 ~8px 圆角，叠加到 CSS 的 10px 上
//!    会变成肉眼可见的"双圆角"，边缘还会出现一圈半透明毛边。
//! 2. **边框颜色**：系统会用"强调色"画一圈 1px 边框，深色界面上非常突兀。
//!
//! 两者都通过 `DwmSetWindowAttribute` 关掉，之后窗口外观完全由 CSS 决定。
//! 其它平台留空实现，保证 macOS / Linux 能编译。

/// `E_INVALIDARG`（0x80070057）：在 Win10 上调用这两个属性时会返回它。
#[cfg(windows)]
const E_INVALIDARG: i32 = -2_147_024_809;

/// 让主窗口交出圆角与边框的控制权。
///
/// 失败不致命（老系统 / 非 Win11 上这些属性本来就不生效），只记日志。
#[cfg(windows)]
pub fn tune_main_window(window: &tauri::WebviewWindow) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
        DwmSetWindowAttribute,
    };

    let Ok(raw_handle) = window.hwnd() else {
        log::warn!("拿不到窗口句柄，跳过 DWM 微调");
        return;
    };
    let hwnd = raw_handle.0 as HWND;

    // 1) 关掉系统边框颜色（DWMWA_COLOR_NONE = 0xFFFFFFFF）
    let border_color = DWMWA_COLOR_NONE;
    // 2) 关掉 DWM 自动圆角，否则会和 CSS 的 10px 圆角叠成双圆角
    let corner_preference = DWMWCP_DONOTROUND;

    unsafe {
        // windows-sys 0.59 里这两个 DWMWA_* 常量是 i32，而 API 要 u32（值都是小的正整数，直接转）
        let border_result = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            std::ptr::addr_of!(border_color).cast(),
            std::mem::size_of_val(&border_color) as u32,
        );

        let corner_result = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            std::ptr::addr_of!(corner_preference).cast(),
            std::mem::size_of_val(&corner_preference) as u32,
        );

        if border_result == 0 && corner_result == 0 {
            log::info!("已接管窗口圆角与边框（关闭 DWM 自带效果）");
        } else if border_result == E_INVALIDARG || corner_result == E_INVALIDARG {
            // Win10 及更早版本没有这两个属性。它们本来也只会画系统圆角/强调色边框，
            // 不存在这些效果，跳过是正确行为，不该刷 warn 吓人。
            log::info!("当前系统不支持 DWM 圆角/边框抑制（Win10 及更早），跳过");
        } else {
            log::warn!("DWM 微调失败：border={border_result} corner={corner_result}");
        }
    }
}

/// 非 Windows：什么都不做。
#[cfg(not(windows))]
pub fn tune_main_window(_window: &tauri::WebviewWindow) {}
