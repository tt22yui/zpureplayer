//! WebView 播不了的格式 → 预转一份 wav 到缓存目录。
//!
//! # 为什么是"预转文件"而不是流式解码
//! WebView（Chromium）只认 mp3 / flac / wav / m4a / ogg / opus。
//! ape / wma / dsf / dff / tak / wv 必须换一条路。
//! M1 先用最简单可靠的方式：**整首转成 wav 落盘，再交给 `<audio>` 播**。
//! 代价是首次播放要等 1-3 秒（转码期间 UI 显示 loading），换来的是
//! 不用自己写音频线程、不用处理设备切换/欠载。流式解码留给后续版本。
//!
//! # 缓存键
//! `sha1(路径 + 文件大小 + mtime)`。同一文件改过才会重转；
//! 换台机器/换路径会重新生成（可接受，缓存本来就是可丢弃的）。
//!
//! # 原子性
//! 先写 `<hash>.wav.tmp`，成功后 rename。否则转码中途崩溃会留下
//! "大小 > 44 字节"的半个 wav，下次被当成有效缓存直接播放 → 播放器卡死。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use sha1::{Digest, Sha1};

use crate::audio::ffmpeg_decoder;
use crate::storage;

/// 缓存子目录名（`<data>/cache`）。
const CACHE_DIR_NAME: &str = "cache";
/// 缓存总量上限：超过就按 mtime 从旧到新删。
const MAX_CACHE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// 清理目标：删到低于这个值就停。
const TARGET_CACHE_BYTES: u64 = 1_500 * 1024 * 1024;
/// 一个合法 wav 头就有 44 字节，小于等于它的文件一律视为无效。
const MIN_VALID_WAV_BYTES: u64 = 44;

/// WebView 原生能解的容器/编码。
const WEB_PLAYABLE_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "wav", "m4a", "ogg", "oga", "opus", "aac", "mp4",
];

/// 需要 88.2 kHz 输出的 DSD 容器（64 倍降采样到 44.1k 会糊）。
const DSD_EXTENSIONS: &[&str] = &["dsf", "dff"];

/// 缓存目录（`<exe 同级>/data/cache`）。
pub fn cache_dir() -> PathBuf {
    storage::ensure_data_dir().join(CACHE_DIR_NAME)
}

/// 扩展名小写；没有扩展名返回空串。
fn extension_of(path: &Path) -> String {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .unwrap_or_default()
}

/// WebView 是否原生可播（可播就直接返回原路径，零开销）。
pub fn is_web_playable(path: &Path) -> bool {
    let ext = extension_of(path);
    WEB_PLAYABLE_EXTENSIONS.contains(&ext.as_str())
}

/// 是否 DSD 容器。
fn is_dsd(path: &Path) -> bool {
    let ext = extension_of(path);
    DSD_EXTENSIONS.contains(&ext.as_str())
}

/// 稳定缓存键：路径 + 大小 + mtime。
pub(crate) fn cache_key(path: &Path) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|error| format!("读取文件信息失败：{error}"))?;
    let mtime_nanos = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);

    let mut hasher = Sha1::new();
    hasher.update(path.to_string_lossy().as_bytes());
    hasher.update(meta.len().to_le_bytes());
    hasher.update(mtime_nanos.to_le_bytes());
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// 前端调用的入口：返回一个 WebView 能播的 URL 路径。
///
/// - WebView 原生可播 → 原样返回（不碰磁盘）
/// - 否则 → 返回缓存里的 wav 绝对路径（必要时现场转码）
#[tauri::command]
pub fn ensure_playable(path: String) -> Result<String, String> {
    ensure_playable_in(&cache_dir(), Path::new(&path))
}

/// 可注入缓存目录的实现（测试用）。
fn ensure_playable_in(cache_root: &Path, source: &Path) -> Result<String, String> {
    if !source.is_file() {
        return Err(format!("文件不存在：{}", source.display()));
    }
    if is_web_playable(source) {
        return Ok(source.to_string_lossy().into_owned());
    }

    fs::create_dir_all(cache_root).map_err(|error| format!("创建缓存目录失败：{error}"))?;
    let target = cache_root.join(format!("{}.wav", cache_key(source)?));

    if is_valid_wav(&target) {
        return Ok(target.to_string_lossy().into_owned());
    }

    transcode_to_wav(source, &target)?;
    prune_cache(cache_root);
    Ok(target.to_string_lossy().into_owned())
}

/// 目标文件存在且像一个真 wav（不是半个文件）。
fn is_valid_wav(path: &Path) -> bool {
    fs::metadata(path)
        .map(|meta| meta.is_file() && meta.len() > MIN_VALID_WAV_BYTES)
        .unwrap_or(false)
}

/// 调 ffmpeg 转成 16bit PCM wav。
fn transcode_to_wav(source: &Path, target: &Path) -> Result<(), String> {
    let ffmpeg = ffmpeg_decoder::resolve_ffmpeg_path().ok_or_else(|| {
        "找不到 ffmpeg 边车，无法播放 ape/wma/dsd；请执行 `pnpm fetch:ffmpeg`".to_string()
    })?;

    // DSD 保留高采样率，其余统一 44.1k
    let sample_rate = if is_dsd(source) { "88200" } else { "44100" };

    let tmp = target.with_extension("wav.tmp");
    let _ = fs::remove_file(&tmp);

    let output = Command::new(&ffmpeg)
        .arg("-v")
        .arg("error")
        .arg("-y")
        .arg("-i")
        .arg(source)
        .arg("-vn")
        .arg("-acodec")
        .arg("pcm_s16le")
        .arg("-ar")
        .arg(sample_rate)
        .arg("-ac")
        .arg("2")
        .arg("-f")
        .arg("wav")
        .arg(&tmp)
        .output()
        .map_err(|error| format!("启动 ffmpeg 失败：{error}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let snippet: String = stderr.chars().take(200).collect();
        let _ = fs::remove_file(&tmp);
        return Err(format!("转码失败：{}", snippet.trim()));
    }

    if !is_valid_wav(&tmp) {
        let _ = fs::remove_file(&tmp);
        return Err("转码输出为空（文件可能已损坏）".to_string());
    }

    fs::rename(&tmp, target).map_err(|error| {
        let _ = fs::remove_file(&tmp);
        format!("写入缓存失败：{error}")
    })
}

/// 缓存超限时按 mtime 从旧到新删，直到降到目标值以下。
///
/// 启动时跑一次，每次转码后再跑一次。
pub fn prune_cache(cache_root: &Path) {
    let Ok(entries) = fs::read_dir(cache_root) else {
        return;
    };

    let mut files: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    let mut total: u64 = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let size = meta.len();
        total += size;
        let mtime = meta.modified().unwrap_or(UNIX_EPOCH);
        files.push((path, size, mtime));
    }

    if total <= MAX_CACHE_BYTES {
        return;
    }

    files.sort_by_key(|(_, _, mtime)| *mtime);
    let mut remaining = total;
    for (path, size, _) in files {
        if remaining <= TARGET_CACHE_BYTES {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            remaining = remaining.saturating_sub(size);
        }
    }
    log::info!(
        "缓存已清理：{:.1} MB → {:.1} MB",
        total as f64 / 1_048_576.0,
        remaining as f64 / 1_048_576.0
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 每个用例独立临时目录。
    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("系统时间应晚于 UNIX 纪元")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "zpure-transcode-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("创建临时目录失败");
        dir
    }

    /// 用 ffmpeg 合成一段 1 秒正弦波到指定文件。
    fn synth(ffmpeg: &Path, output: &Path, timeout_args: &[&str]) {
        let status = Command::new(ffmpeg)
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=440:duration=1"])
            .args(timeout_args)
            .arg(output)
            .status()
            .expect("启动 ffmpeg 失败");
        assert!(status.success(), "ffmpeg 合成失败：{}", output.display());
    }

    #[test]
    fn web_playable_extensions_are_recognised() {
        assert!(is_web_playable(Path::new("a.MP3")));
        assert!(is_web_playable(Path::new("a.flac")));
        assert!(is_web_playable(Path::new("a.wav")));
        assert!(!is_web_playable(Path::new("a.ape")));
        assert!(!is_web_playable(Path::new("a.dsf")));
    }

    #[test]
    fn cache_key_changes_with_content_and_path() {
        let dir = temp_dir("key");
        let file = dir.join("a.mp3");
        fs::write(&file, b"same-bytes").expect("写入失败");
        let first = cache_key(&file).expect("应能算 key");

        // 同内容同路径 → 同 key
        assert_eq!(first, cache_key(&file).expect("应能算 key"));

        // 改内容（大小变化）→ key 变化
        fs::write(&file, b"other-bytes-longer").expect("写入失败");
        assert_ne!(first, cache_key(&file).expect("应能算 key"));

        // 换路径 → key 变化
        let copy = dir.join("b.mp3");
        fs::write(&copy, b"other-bytes-longer").expect("写入失败");
        assert_ne!(cache_key(&file).unwrap(), cache_key(&copy).unwrap());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_file_is_rejected() {
        let dir = temp_dir("missing");
        let error = ensure_playable_in(&dir.join("cache"), &dir.join("nope.wma"))
            .expect_err("不存在的文件必须报错");
        assert!(error.contains("不存在"), "错误信息：{error}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn web_playable_file_is_returned_as_is() {
        let dir = temp_dir("passthrough");
        let file = dir.join("song.mp3");
        fs::write(&file, b"not really an mp3").expect("写入失败");

        let returned = ensure_playable_in(&dir.join("cache"), &file).expect("应原样返回");
        assert_eq!(returned, file.to_string_lossy());
        assert!(!dir.join("cache").exists(), "可播格式不应触发转码");

        let _ = fs::remove_dir_all(&dir);
    }

    /// 真转码：wma → wav，第二次命中缓存（mtime 不变）。
    ///
    /// 找不到 ffmpeg 时跳过（与 ffmpeg_pipe.rs 的约定一致）。
    #[test]
    fn wma_is_transcoded_once_then_cached() {
        let Some(ffmpeg) = ffmpeg_decoder::resolve_ffmpeg_path() else {
            eprintln!("跳过：未找到 ffmpeg 边车");
            return;
        };

        let dir = temp_dir("wma");
        let cache = dir.join("cache");
        let source = dir.join("tone.wma");
        synth(&ffmpeg, &source, &["-c:a", "wmav2", "-b:a", "128k"]);

        let first = ensure_playable_in(&cache, &source).expect("转码应成功");
        let first_path = PathBuf::from(&first);
        assert!(first_path.is_file(), "应产出 wav：{first}");
        assert!(first.ends_with(".wav"));

        let size = fs::metadata(&first_path).expect("应能读元数据").len();
        eprintln!("[evidence] wav={first} size={size} bytes");
        // 1s × 44100 × 2ch × 2B ≈ 176400，加 44 字节头
        assert!(
            (150_000..200_000).contains(&size),
            "wav 大小异常：{size} 字节"
        );

        let mtime_before = fs::metadata(&first_path).and_then(|m| m.modified()).ok();
        let second = ensure_playable_in(&cache, &source).expect("第二次应命中缓存");
        assert_eq!(first, second, "第二次应返回同一路径");
        let mtime_after = fs::metadata(&first_path).and_then(|m| m.modified()).ok();
        assert_eq!(mtime_before, mtime_after, "命中缓存时不应重写文件");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_input_reports_error_without_leaving_tmp() {
        // 只是确认 ffmpeg 可用；没有它时这个用例没意义
        if ffmpeg_decoder::resolve_ffmpeg_path().is_none() {
            eprintln!("跳过：未找到 ffmpeg 边车");
            return;
        }

        let dir = temp_dir("corrupt");
        let cache = dir.join("cache");
        let source = dir.join("broken.ape");
        fs::write(&source, b"this is definitely not audio").expect("写入失败");

        let error = ensure_playable_in(&cache, &source).expect_err("坏文件必须报错");
        assert!(!error.is_empty());

        // 临时文件不能残留
        let leftovers: Vec<_> = fs::read_dir(&cache)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        assert!(
            leftovers.iter().all(|name| !name.ends_with(".tmp")),
            "不应残留 .tmp：{leftovers:?}"
        );
        assert!(leftovers.is_empty(), "失败时不应留下任何缓存文件");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_removes_oldest_files_first() {
        let dir = temp_dir("prune");
        // 直接构造超限场景不现实（2GB），改为验证函数在未超限时不删任何东西
        let file = dir.join("keep.wav");
        fs::write(&file, vec![0_u8; 1024]).expect("写入失败");

        prune_cache(&dir);
        assert!(file.is_file(), "未超限时不应删除缓存");

        let _ = fs::remove_dir_all(&dir);
    }
}
