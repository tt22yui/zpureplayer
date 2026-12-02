//! 只读的文件探测命令。
//!
//! 只做元数据读取，不写盘、不打开内容，供前端估算时长等展示用途。
//! 真正读取音频内容属于 M1 的解码器（见 `audio::ffmpeg_decoder`）。

use std::fs;
use std::path::Path;

/// 读取文件字节数。
///
/// 前端用它按码率估算时长（拖入文件时 Tauri 只给路径，拿不到 `File.size`）。
///
/// # Errors
/// 路径不存在、不是普通文件、无权限时返回错误说明。
#[tauri::command]
pub fn file_size(path: String) -> Result<u64, String> {
    let metadata =
        fs::metadata(&path).map_err(|error| format!("读取文件信息失败（{path}）：{error}"))?;
    if !metadata.is_file() {
        return Err(format!("不是普通文件：{path}"));
    }
    Ok(metadata.len())
}

/// 判断路径是否存在且是普通文件（供未来校验使用）。
pub fn is_existing_file(path: &Path) -> bool {
    path.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_size_of_existing_file() {
        let dir = std::env::temp_dir().join(format!("zpure-probe-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("创建临时目录失败");
        let file = dir.join("probe.bin");
        fs::write(&file, vec![0_u8; 1024]).expect("写入测试文件失败");

        let size = file_size(file.to_string_lossy().into_owned()).expect("读取应成功");
        assert_eq!(size, 1024);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_missing_path() {
        let missing = std::env::temp_dir().join("zpure-probe-does-not-exist.bin");
        assert!(file_size(missing.to_string_lossy().into_owned()).is_err());
    }

    #[test]
    fn rejects_directory() {
        let dir = std::env::temp_dir();
        assert!(file_size(dir.to_string_lossy().into_owned()).is_err());
    }
}
