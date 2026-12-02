//! 导入扫描：把"用户选的文件 / 文件夹"变成一份音频文件清单。
//!
//! # 为什么放在 Rust 侧
//! WebView 没有文件系统 API（浏览器安全模型），`<input type="file">` 也拿不到
//! 真实路径。而播放必须用真实路径，所以扫描、过滤、递归全部交给 Rust。
//!
//! # 规则
//! - 扩展名白名单：mp3/flac/wav/m4a/ogg/oga/opus/aac/ape/wma/dsf/dff/tak/wv
//! - 跳过隐藏目录（`.` 开头）、`$RECYCLE.BIN`、`System Volume Information`、
//!   `node_modules`、`.git` 等——扫盘时进这些目录只会拿到权限错误和垃圾
//! - 不跟随符号链接（避免环路）
//! - 结果**按文件名排序**（同一目录内稳定），资源管理器里复制过来的顺序不可靠
//! - 单次上限 5000 首，超了置 `truncated`
//! - 同一路径只出现一次（多个入口指向同一文件时）

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

/// 单次扫描的曲目上限。
const MAX_FILES: usize = 5000;

/// 受支持的音频扩展名（小写）。
const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "wav", "m4a", "ogg", "oga", "opus", "aac", "ape", "wma", "dsf", "dff", "tak",
    "wv",
];

/// 一律跳过的目录（小写比较）。
const SKIPPED_DIR_NAMES: &[&str] = &[
    "$recycle.bin",
    "system volume information",
    "node_modules",
    ".git",
    ".svn",
    "__pycache__",
    "recovery",
];

/// 扫描结果里的一个文件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScannedFile {
    /// 绝对路径（播放的唯一依据）。
    pub path: String,
    /// 文件名（含扩展名）。
    pub name: String,
}

/// 扫描结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    /// 命中的音频文件（已排序去重、已截断）。
    pub files: Vec<ScannedFile>,
    /// 是否因为超过上限被截断。
    pub truncated: bool,
    /// 实际遍历到的文件条目数（含非音频），用于诊断"扫了但没找到"的情况。
    pub scanned: usize,
}

/// 前端调用入口。
#[tauri::command]
pub fn scan_paths(paths: Vec<String>) -> ScanResult {
    scan_paths_impl(&paths)
}

/// 扩展名（小写）；没有扩展名返回空串。
fn extension_of(path: &Path) -> String {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .unwrap_or_default()
}

/// 是不是我们支持的音频文件。
fn is_audio_file(path: &Path) -> bool {
    AUDIO_EXTENSIONS.contains(&extension_of(path).as_str())
}

/// 这个目录名是否该跳过。
fn should_skip_dir(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with('.') {
        return true;
    }
    SKIPPED_DIR_NAMES.contains(&lower.as_str())
}

/// 可注入路径的实现（测试直接用）。
pub(crate) fn scan_paths_impl(raw: &[String]) -> ScanResult {
    let mut files: Vec<ScannedFile> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut scanned = 0usize;
    let mut truncated = false;

    // 显式栈而不是递归：深目录树不会把调用栈打爆
    let mut stack: Vec<PathBuf> = raw.iter().map(PathBuf::from).collect();

    while let Some(current) = stack.pop() {
        // 不跟随符号链接：一次 lstat 就能识别
        let Ok(metadata) = fs::symlink_metadata(&current) else {
            continue;
        };
        if metadata.file_type().is_symlink() {
            continue;
        }

        if metadata.is_dir() {
            let Ok(entries) = fs::read_dir(&current) else {
                continue;
            };
            for entry in entries.flatten() {
                let Ok(file_type) = entry.file_type() else {
                    continue;
                };
                let path = entry.path();
                if file_type.is_dir() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if !should_skip_dir(&name) {
                        stack.push(path);
                    }
                } else if file_type.is_file() {
                    scanned += 1;
                    if is_audio_file(&path) {
                        push_file(&mut files, &mut seen, &path);
                    }
                }
            }
            continue;
        }

        if metadata.is_file() {
            scanned += 1;
            if is_audio_file(&current) {
                push_file(&mut files, &mut seen, &current);
            }
        }

        if files.len() >= MAX_FILES {
            truncated = true;
            break;
        }
    }

    // 按文件名排序（大小写不敏感），同目录内顺序稳定
    files.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));

    if files.len() > MAX_FILES {
        files.truncate(MAX_FILES);
        truncated = true;
    }

    ScanResult {
        files,
        truncated,
        scanned,
    }
}

/// 收一条文件（按路径去重）。
fn push_file(files: &mut Vec<ScannedFile>, seen: &mut HashSet<String>, path: &Path) {
    let key = path.to_string_lossy().to_lowercase();
    if !seen.insert(key) {
        return;
    }
    let name = path
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    files.push(ScannedFile {
        path: path.to_string_lossy().into_owned(),
        name,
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
            "zpure-scan-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("创建临时目录失败");
        dir
    }

    #[test]
    fn rejects_unknown_extensions() {
        assert!(is_audio_file(Path::new("a.FLAC")));
        assert!(is_audio_file(Path::new("a.dsf")));
        assert!(!is_audio_file(Path::new("a.txt")));
        assert!(!is_audio_file(Path::new("noext")));
    }

    #[test]
    fn skips_hidden_and_system_dirs() {
        assert!(should_skip_dir(".git"));
        assert!(should_skip_dir("$RECYCLE.BIN"));
        assert!(should_skip_dir("System Volume Information"));
        assert!(should_skip_dir("node_modules"));
        assert!(!should_skip_dir("music"));
    }

    #[test]
    fn scans_recursively_sorts_and_skips() {
        let dir = temp_dir("tree");
        let music = dir.join("music");
        let nested = music.join("nested");
        fs::create_dir_all(&nested).expect("建目录失败");

        // 正常音频
        fs::write(music.join("b-song.mp3"), b"x").expect("写文件失败");
        fs::write(music.join("a-song.flac"), b"x").expect("写文件失败");
        fs::write(nested.join("c-song.dsf"), b"x").expect("写文件失败");
        // 非音频
        fs::write(music.join("cover.jpg"), b"x").expect("写文件失败");
        fs::write(music.join("readme.txt"), b"x").expect("写文件失败");

        // 应当被跳过的目录
        let recycle = music.join("$RECYCLE.BIN");
        fs::create_dir_all(&recycle).expect("建目录失败");
        fs::write(recycle.join("junk.mp3"), b"x").expect("写文件失败");
        let hidden = music.join(".hidden");
        fs::create_dir_all(&hidden).expect("建目录失败");
        fs::write(hidden.join("secret.mp3"), b"x").expect("写文件失败");

        let result = scan_paths_impl(&[music.to_string_lossy().into_owned()]);

        let names: Vec<&str> = result.files.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["a-song.flac", "b-song.mp3", "c-song.dsf"],
            "只应有 3 个音频，且按名字排序"
        );
        assert!(!result.truncated);
        assert!(result.scanned >= 3);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn accepts_single_files_and_dedupes() {
        let dir = temp_dir("single");
        let file = dir.join("only.mp3");
        fs::write(&file, b"x").expect("写文件失败");
        let other = dir.join("note.txt");
        fs::write(&other, b"x").expect("写文件失败");

        let raw = vec![
            file.to_string_lossy().into_owned(),
            // 同一个文件传两次（比如既拖了文件又拖了它的目录）
            file.to_string_lossy().into_owned(),
            other.to_string_lossy().into_owned(),
        ];
        let result = scan_paths_impl(&raw);

        assert_eq!(result.files.len(), 1, "同一路径只应出现一次");
        assert_eq!(result.files[0].name, "only.mp3");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_paths_are_ignored() {
        let dir = temp_dir("missing");
        let raw = vec![dir.join("nope").to_string_lossy().into_owned()];
        let result = scan_paths_impl(&raw);
        assert!(result.files.is_empty());
        assert_eq!(result.scanned, 0);
        let _ = fs::remove_dir_all(&dir);
    }
}
