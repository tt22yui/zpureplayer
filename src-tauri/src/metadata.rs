//! 读取音频标签（标题 / 艺术家 / 专辑 / 时长）。
//!
//! # 为什么要单独一个模块
//! `cover.rs` 已经在用 `lofty` 解析文件了，但那是"为了拿图"。
//! 标签是另一件事：它决定列表里显示什么，生命周期也完全不同
//! （封面进 hero，标签进 store 并落盘），所以拆开、各自缓存。
//!
//! # 空值语义
//! 拿不到就是 `None`，**绝不用"未知艺术家"这类占位词填充**——
//! 占位词是 UI 层的显示兜底，不能污染数据。

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use serde::Serialize;

/// 一首曲目的标签。
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackMeta {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// 标签里记录的时长；前端仍以 `<audio>` 的 metadata 为准，这里只作补充。
    pub duration_sec: Option<f64>,
}

impl TrackMeta {
    /// 四个字段全空视为"没有标签"。
    fn is_empty(&self) -> bool {
        self.title.is_none()
            && self.artist.is_none()
            && self.album.is_none()
            && self.duration_sec.is_none()
    }
}

/// 进程内缓存：path → 结果（`None` 也缓存，避免反复解析无标签文件）。
fn cache() -> &'static Mutex<HashMap<String, Option<TrackMeta>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<TrackMeta>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 前端调用入口。
///
/// # Errors
/// 文件不存在时返回错误；"没有标签"不是错误，返回 `Ok(None)`。
#[tauri::command]
pub fn get_metadata(path: String) -> Result<Option<TrackMeta>, String> {
    get_metadata_impl(Path::new(&path))
}

/// 可注入路径的实现（测试直接用）。
pub(crate) fn get_metadata_impl(source: &Path) -> Result<Option<TrackMeta>, String> {
    if !source.is_file() {
        return Err(format!("文件不存在：{}", source.display()));
    }

    let key = source.to_string_lossy().into_owned();
    if let Some(hit) = cache().lock().ok().and_then(|guard| guard.get(&key).cloned()) {
        return Ok(hit);
    }

    let parsed = read_tags(source).filter(|meta| !meta.is_empty());
    if let Ok(mut guard) = cache().lock() {
        guard.insert(key, parsed.clone());
    }
    Ok(parsed)
}

/// 真正解析文件。
fn read_tags(source: &Path) -> Option<TrackMeta> {
    use lofty::file::{AudioFile, TaggedFileExt};
    use lofty::probe::Probe;
    use lofty::tag::Accessor;

    let tagged = Probe::open(source).ok()?.read().ok()?;

    let duration_sec = {
        let properties = tagged.properties();
        let duration = properties.duration();
        let secs = duration.as_secs_f64();
        if secs > 0.0 { Some(secs) } else { None }
    };

    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());

    let (title, artist, album) = match tag {
        Some(tag) => (
            sanitize(tag.title().map(|value| value.to_string())),
            sanitize(tag.artist().map(|value| value.to_string())),
            sanitize(tag.album().map(|value| value.to_string())),
        ),
        None => (None, None, None),
    };

    Some(TrackMeta {
        title,
        artist,
        album,
        duration_sec,
    })
}

/// 清洗标签文本。
///
/// 老 ID3v1 / GBK 编码的中文标签解出来常是一串 `\u{FFFD}`（替换字符）。
/// 这类值不如没有：宁可回退到文件名，也不要往列表里塞问号。
fn sanitize(value: Option<String>) -> Option<String> {
    let text = value?.trim().to_string();
    if text.is_empty() {
        return None;
    }

    let total = text.chars().count();
    let broken = text
        .chars()
        .filter(|ch| *ch == '\u{FFFD}' || (ch.is_control() && *ch != '\t'))
        .count();

    // 超过 1/3 是坏字符就整体丢弃
    if total > 0 && broken * 3 >= total {
        return None;
    }
    Some(text)
}

/// 清空进程内缓存（测试用）。
#[cfg(test)]
pub(crate) fn clear_cache() {
    if let Ok(mut guard) = cache().lock() {
        guard.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::ffmpeg_decoder;
    use std::fs;
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("系统时间应晚于 UNIX 纪元")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "zpure-meta-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("创建临时目录失败");
        dir
    }

    /// 造一个带完整标签的文件。
    fn make_tagged(ffmpeg: &Path, output: &Path, codec: &[&str]) {
        let status = Command::new(ffmpeg)
            .args([
                "-v", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=440:duration=2",
            ])
            .args(codec)
            .args([
                "-metadata",
                "title=夜航西飞",
                "-metadata",
                "artist=纸鸢乐队",
                "-metadata",
                "album=候鸟纪年",
            ])
            .arg(output)
            .status()
            .expect("启动 ffmpeg 失败");
        assert!(status.success(), "生成测试文件失败：{}", output.display());
    }

    #[test]
    fn missing_file_returns_error() {
        let dir = temp_dir("missing");
        let error = get_metadata_impl(&dir.join("nope.mp3")).expect_err("必须报错");
        assert!(error.contains("不存在"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn flac_and_mp3_tags_are_read() {
        let Some(ffmpeg) = ffmpeg_decoder::resolve_ffmpeg_path() else {
            eprintln!("跳过：未找到 ffmpeg 边车");
            return;
        };
        clear_cache();

        let dir = temp_dir("tags");

        let flac = dir.join("tagged.flac");
        make_tagged(&ffmpeg, &flac, &["-c:a", "flac"]);
        let mp3 = dir.join("tagged.mp3");
        make_tagged(&ffmpeg, &mp3, &["-c:a", "libmp3lame", "-id3v2_version", "3"]);

        for (path, label) in [(&flac, "flac"), (&mp3, "mp3")] {
            let meta = get_metadata_impl(path)
                .expect("读取应成功")
                .unwrap_or_else(|| panic!("{label} 应有标签"));
            assert_eq!(meta.title.as_deref(), Some("夜航西飞"), "{label} title");
            assert_eq!(meta.artist.as_deref(), Some("纸鸢乐队"), "{label} artist");
            assert_eq!(meta.album.as_deref(), Some("候鸟纪年"), "{label} album");
            let duration = meta.duration_sec.expect("{label} 应有时长");
            assert!(
                (1.5..3.0).contains(&duration),
                "{label} 时长异常：{duration}"
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    /// 没有标签的文件必须返回 `Ok(None)`，而不是 `Err`。
    #[test]
    fn file_without_tags_returns_none() {
        let Some(ffmpeg) = ffmpeg_decoder::resolve_ffmpeg_path() else {
            eprintln!("跳过：未找到 ffmpeg 边车");
            return;
        };
        clear_cache();

        let dir = temp_dir("notags");
        let bare = dir.join("bare.flac");
        let status = Command::new(&ffmpeg)
            .args([
                "-v", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=440:duration=1",
                "-c:a", "flac",
            ])
            .arg(&bare)
            .status()
            .expect("启动 ffmpeg 失败");
        assert!(status.success());

        // 时长仍然能读出来（lofty 从流信息拿），但三个文本字段必须是 None
        let meta = get_metadata_impl(&bare).expect("读取应成功");
        match meta {
            None => {}
            Some(meta) => {
                assert!(meta.title.is_none(), "不应有 title");
                assert!(meta.artist.is_none(), "不应有 artist");
                assert!(meta.album.is_none(), "不应有 album");
            }
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn garbled_text_is_rejected() {
        // 模拟"解出来全是替换字符"的老编码标签
        let garbled = "\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}".to_string();
        assert!(sanitize(Some(garbled)).is_none());

        // 正常中文要保留
        assert_eq!(sanitize(Some(" 夜航西飞 ".to_string())).as_deref(), Some("夜航西飞"));

        // 空白丢弃
        assert!(sanitize(Some("   ".to_string())).is_none());
        assert!(sanitize(None).is_none());
    }
}
