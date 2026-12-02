//! 读取曲目封面，返回 `data:` URL。
//!
//! 四级回退（先便宜后贵）：
//! 1. `lofty` 读内嵌封面（flac/mp3/m4a/ogg/ape/wma 都试）——纯内存解析，最快；
//! 2. 内嵌读不到时让 ffmpeg 抽一帧图（对带 attached_pic 的容器有效），结果进缓存；
//! 3. 同目录找 `cover.jpg` / `folder.jpg` / `front.jpg` / `封面.jpg`（大小写不敏感）；
//! 4. 都没有 → `None`（前端回退到渐变 + 音符占位）。
//!
//! # 为什么要内存缓存
//! 切歌时前端每首都问一次，`lofty` 解析整文件标签 + base64 编码都不便宜。
//! 进程内 `HashMap<path, Option<data_url>>` 命中后直接返回，连磁盘都不碰。

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::{Mutex, OnceLock};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;

use crate::audio::ffmpeg_decoder;
use crate::transcode;

/// 超过这个大小的图直接放弃（base64 传输不值当）。
const MAX_COVER_BYTES: u64 = 4 * 1024 * 1024;

/// 同目录封面文件的候选名（比较时统一小写）。
const SIBLING_COVER_NAMES: &[&str] = &[
    "cover.jpg",
    "cover.jpeg",
    "cover.png",
    "folder.jpg",
    "folder.jpeg",
    "front.jpg",
    "album.jpg",
    "封面.jpg",
    "封面.png",
];

/// 进程内缓存：path → 结果（`None` 也缓存，避免反复尝试无封面的文件）。
fn cache() -> &'static Mutex<HashMap<String, Option<String>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 前端调用入口。
///
/// # Errors
/// 文件不存在时返回错误；"没有封面"不是错误，返回 `Ok(None)`。
#[tauri::command]
pub fn get_cover(path: String) -> Result<Option<String>, String> {
    get_cover_in(&transcode::cache_dir(), Path::new(&path))
}

/// 可注入缓存目录的实现（测试用）。
pub(crate) fn get_cover_in(cache_root: &Path, source: &Path) -> Result<Option<String>, String> {
    if !source.is_file() {
        return Err(format!("文件不存在：{}", source.display()));
    }

    let key = source.to_string_lossy().into_owned();
    if let Some(hit) = cache().lock().ok().and_then(|guard| guard.get(&key).cloned()) {
        return Ok(hit);
    }

    let resolved = read_embedded(source)
        .or_else(|| extract_with_ffmpeg(cache_root, source))
        .or_else(|| read_sibling(source));

    if let Ok(mut guard) = cache().lock() {
        guard.insert(key, resolved.clone());
    }
    Ok(resolved)
}

/// 第一级：读内嵌封面。
fn read_embedded(source: &Path) -> Option<String> {
    use lofty::file::TaggedFileExt;
    use lofty::probe::Probe;

    let tagged = Probe::open(source).ok()?.read().ok()?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
    let picture = tag.pictures().first()?;

    let data = picture.data();
    if data.is_empty() || data.len() as u64 > MAX_COVER_BYTES {
        return None;
    }

    let mime = picture
        .mime_type()
        .map(|value| value.to_string())
        .unwrap_or_else(|| "image/jpeg".to_string());
    Some(to_data_url(&mime, data))
}

/// 第二级：让 ffmpeg 把内嵌图抽成 jpg（结果落缓存，避免每次重抽）。
fn extract_with_ffmpeg(cache_root: &Path, source: &Path) -> Option<String> {
    let ffmpeg = ffmpeg_decoder::resolve_ffmpeg_path()?;
    fs::create_dir_all(cache_root).ok()?;

    let key = transcode::cache_key(source).ok()?;
    let target = cache_root.join(format!("{key}.jpg"));

    if !target.is_file() {
        let status = Command::new(&ffmpeg)
            .args(["-v", "error", "-y", "-i"])
            .arg(source)
            .args(["-an", "-vframes", "1", "-f", "image2"])
            .arg(&target)
            .status()
            .ok()?;
        if !status.success() {
            let _ = fs::remove_file(&target);
            return None;
        }
    }

    let meta = fs::metadata(&target).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_COVER_BYTES {
        return None;
    }
    let bytes = fs::read(&target).ok()?;
    Some(to_data_url("image/jpeg", &bytes))
}

/// 第三级：同目录的封面文件。
fn read_sibling(source: &Path) -> Option<String> {
    let dir = source.parent()?;
    let entries = fs::read_dir(dir).ok()?;

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = path.file_name()?.to_string_lossy().to_lowercase();
        if !SIBLING_COVER_NAMES.contains(&name.as_str()) {
            continue;
        }
        let meta = fs::metadata(&path).ok()?;
        if meta.len() == 0 || meta.len() > MAX_COVER_BYTES {
            continue;
        }
        let bytes = fs::read(&path).ok()?;
        let mime = if name.ends_with(".png") {
            "image/png"
        } else {
            "image/jpeg"
        };
        return Some(to_data_url(mime, &bytes));
    }
    None
}

/// 二进制 → `data:` URL。
fn to_data_url(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", BASE64.encode(bytes))
}

/// 清空进程内缓存（写测试时用，避免用例间相互污染）。
#[cfg(test)]
pub(crate) fn clear_cache() {
    if let Ok(mut guard) = cache().lock() {
        guard.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("系统时间应晚于 UNIX 纪元")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "zpure-cover-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("创建临时目录失败");
        dir
    }

    /// 用 ffmpeg 造一张 320×320 的彩色测试图。
    ///
    /// 用 `testsrc2` 而不是纯色：纯色 PNG 压完只有 200 字节左右，
    /// base64 之后长度不足以验证"确实带了一张图"。
    fn make_cover_png(ffmpeg: &Path, output: &Path) {
        let status = Command::new(ffmpeg)
            .args([
                "-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=320x320", "-frames:v",
                "1",
            ])
            .arg(output)
            .status()
            .expect("启动 ffmpeg 失败");
        assert!(status.success(), "生成封面图失败");
    }

    /// 造一个带内嵌封面的 mp3。
    fn make_mp3_with_cover(ffmpeg: &Path, dir: &Path) -> PathBuf {
        let cover = dir.join("art.png");
        make_cover_png(ffmpeg, &cover);
        let output = dir.join("with-cover.mp3");

        let status = Command::new(ffmpeg)
            .args([
                "-v", "error", "-y",
                "-f", "lavfi", "-i", "sine=frequency=440:duration=1",
                "-i",
            ])
            .arg(&cover)
            .args([
                "-map", "0:a", "-map", "1", "-c:a", "libmp3lame", "-c:v", "copy",
                "-id3v2_version", "3", "-metadata:s:v", "title=Album cover",
                "-metadata:s:v", "comment=Cover (front)",
            ])
            .arg(&output)
            .status()
            .expect("启动 ffmpeg 失败");
        assert!(status.success(), "生成带封面 mp3 失败（ffmpeg 可能缺 libmp3lame）");

        output
    }

    #[test]
    fn missing_file_returns_error() {
        let dir = temp_dir("missing");
        let error =
            get_cover_in(&dir.join("cache"), &dir.join("nope.mp3")).expect_err("必须报错");
        assert!(error.contains("不存在"), "错误信息：{error}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn embedded_cover_is_returned_as_data_url() {
        let Some(ffmpeg) = ffmpeg_decoder::resolve_ffmpeg_path() else {
            eprintln!("跳过：未找到 ffmpeg 边车");
            return;
        };
        clear_cache();

        let dir = temp_dir("embedded");
        let mp3 = make_mp3_with_cover(&ffmpeg, &dir);

        let cover = get_cover_in(&dir.join("cache"), &mp3)
            .expect("读取应成功")
            .expect("应有封面");
        assert!(
            cover.starts_with("data:image/"),
            "应返回 data URL，实际：{}",
            &cover[..40.min(cover.len())]
        );
        assert!(cover.len() > 1000, "base64 长度异常：{}", cover.len());
        let head: String = cover.chars().take(40).collect();
        eprintln!("[evidence] cover_prefix={head} total_len={}", cover.len());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_without_cover_returns_none() {
        let Some(ffmpeg) = ffmpeg_decoder::resolve_ffmpeg_path() else {
            eprintln!("跳过：未找到 ffmpeg 边车");
            return;
        };
        clear_cache();

        let dir = temp_dir("nocover");
        let bare = dir.join("bare.mp3");
        let status = Command::new(&ffmpeg)
            .args([
                "-v", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=440:duration=1",
                "-c:a", "libmp3lame",
            ])
            .arg(&bare)
            .status()
            .expect("启动 ffmpeg 失败");
        assert!(status.success());

        let cover = get_cover_in(&dir.join("cache"), &bare).expect("读取应成功");
        assert!(cover.is_none(), "无封面文件应返回 None");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sibling_cover_file_is_picked_up() {
        let dir = temp_dir("sibling");
        clear_cache();

        // 先找 ffmpeg 造一个最小的"音频文件"（内容不重要，读不到内嵌图就会走同目录回退）
        let Some(ffmpeg) = ffmpeg_decoder::resolve_ffmpeg_path() else {
            eprintln!("跳过：未找到 ffmpeg 边车");
            return;
        };
        let png = dir.join("cover.png");
        make_cover_png(&ffmpeg, &png);

        // 用一个纯文本文件冒充音频：lofty/ffmpeg 都会失败，最终走同目录回退
        let fake = dir.join("song.mp3");
        fs::write(&fake, b"not audio").expect("写入失败");

        let cover = get_cover_in(&dir.join("cache"), &fake).expect("读取应成功");
        let cover = cover.expect("应命中同目录 cover.png");
        assert!(cover.starts_with("data:image/png;base64,"));

        let _ = fs::remove_dir_all(&dir);
    }
}
