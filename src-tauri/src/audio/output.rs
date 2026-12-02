//! 音频输出设备探测（cpal）。
//!
//! M0 只验证 cpal 能在目标平台正常编译并枚举默认输出设备；
//! 真正的音频流（`build_output_stream` + 环形缓冲）在 M1 与解码器一起实现。

use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait};

/// 默认输出设备的概要信息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputDeviceInfo {
    /// 设备名。
    pub name: String,
    /// 设备默认采样率（Hz）。
    pub default_sample_rate: u32,
    /// 设备默认声道数。
    pub channels: u16,
}

/// 查询默认输出设备的信息。
///
/// 无音频设备（如 CI 容器）时返回错误，调用方按「不可播放」处理即可。
pub fn default_output_info() -> Result<OutputDeviceInfo> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .context("未找到默认音频输出设备")?;
    let name = device.name().unwrap_or_else(|_| "未知设备".to_string());
    let supported = device
        .default_output_config()
        .context("无法获取默认输出配置")?;

    Ok(OutputDeviceInfo {
        name,
        default_sample_rate: supported.sample_rate().0,
        channels: supported.channels(),
    })
}

/// 输出设备是否可用。
pub fn is_output_available() -> bool {
    default_output_info().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probing_default_output_never_panics() {
        // 无音频设备的机器（CI）上探测会失败，这是允许的；
        // 本用例只保证不 panic 且信息自洽。
        match default_output_info() {
            Ok(info) => {
                assert!(info.default_sample_rate > 0, "采样率必须为正");
                assert!(info.channels > 0, "声道数必须为正");
                println!(
                    "默认输出设备：{} ({} Hz, {} ch)",
                    info.name, info.default_sample_rate, info.channels
                );
            }
            Err(error) => {
                println!("跳过：本机无可用音频输出设备（{error:#}）");
            }
        }
        assert_eq!(is_output_available(), default_output_info().is_ok());
    }
}
