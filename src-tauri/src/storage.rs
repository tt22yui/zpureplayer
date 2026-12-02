//! 便携式数据持久化。
//!
//! # 为什么不用 %APPDATA%
//! 产品定位是"绿色软件"：把 exe 拷到 U 盘、换台机器，歌单和配置应当跟着走。
//! 因此数据文件默认写到 **exe 同级的 `data/` 目录**。
//!
//! # 回退策略
//! 装到 `C:\Program Files` 之类的位置时 exe 同级目录通常不可写，
//! 此时回退到 `%APPDATA%\ZpurePlayer\data`（其它平台用 XDG 目录），
//! 并打 `warn!` 日志说明原因——**静默回退会让用户以为便携存储失效了**。
//!
//! # 原子写
//! 先写 `xxx.json.tmp` → `sync_all()` → `rename` 覆盖。
//! 直接 `write` 覆盖原文件在断电/崩溃时会留下半个 JSON，歌单就全丢了。
//!
//! # 版本与迁移
//! `playlists.json` 的 schema 版本由**本模块**负责（它是文件格式的持有者），
//! 前端只消费"已经是当前版本"的 JSON：
//! - v1（只有 `trackIds`）→ v2（直接内嵌 `tracks`）：保留 id/name，`tracks` 置空
//! - v2 → 原样返回
//! - v>2（用户降级了程序）→ 返回错误并**绝不写入**，避免把新版本数据覆盖成旧结构

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::{Value, json};

/// 数据子目录名（exe 同级）。
const DATA_DIR_NAME: &str = "data";
/// 回退目录里的应用子目录名。
const APP_DIR_NAME: &str = "ZpurePlayer";
/// 写权限探针文件名（用完即删）。
const PROBE_FILE_NAME: &str = ".write-probe";

/// `playlists.json` 当前支持的版本。
///
/// v4 恢复"多歌单"：`{ version, activePlaylistId, activeTrackId, playlists[] }`。
/// 文件名仍是历史遗留，保持不变。
pub const PLAYLISTS_VERSION: u64 = 4;

/// 默认歌单的固定 id（v3→v4 迁移与"删光了"兜底都用它）。
pub const DEFAULT_PLAYLIST_ID: &str = "p_default";
/// 默认歌单的名字。
pub const DEFAULT_PLAYLIST_NAME: &str = "默认歌单";

/// 支持持久化的数据类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataKind {
    /// `playlists.json` —— 歌单与当前选中项（曲目本体内嵌）。
    Playlists,
    /// `settings.json` —— 主题、音量、播放模式、窗口尺寸。
    Settings,
}

impl DataKind {
    /// 从命令参数解析；只接受两个固定值，避免路径穿越。
    ///
    /// # Errors
    /// `raw` 不是 `"playlists"` / `"settings"` 时返回错误说明。
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw {
            "playlists" => Ok(Self::Playlists),
            "settings" => Ok(Self::Settings),
            other => Err(format!(
                "未知的数据类型：`{other}`（只支持 playlists / settings）"
            )),
        }
    }

    /// 对应的文件名。
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Playlists => "playlists.json",
            Self::Settings => "settings.json",
        }
    }
}

/// 返回数据目录（首次调用时解析并缓存）。
///
/// 缓存的意义：避免每次保存都做一次可写探针；也保证运行期目录不会中途改变。
pub fn ensure_data_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(resolve_data_dir).as_path()
}

/// 解析可用的数据目录。
fn resolve_data_dir() -> PathBuf {
    if let Ok(exe_path) = std::env::current_exe()
        && let Some(exe_dir) = exe_path.parent()
    {
        let portable = exe_dir.join(DATA_DIR_NAME);
        match prepare_dir(&portable) {
            Ok(()) => return portable,
            Err(error) => log::warn!(
                "exe 同级数据目录不可写（{}）：{error}；回退到 {}",
                portable.display(),
                fallback_data_dir().display()
            ),
        }
    }

    let fallback = fallback_data_dir();
    if let Err(error) = prepare_dir(&fallback) {
        log::error!(
            "回退数据目录也不可写（{}）：{error}；本次运行的数据将无法持久化",
            fallback.display()
        );
    }
    fallback
}

/// 非便携目录：Windows 用 `%APPDATA%`，其它平台用 XDG 规范。
fn fallback_data_dir() -> PathBuf {
    if let Ok(app_data) = std::env::var("APPDATA") {
        return PathBuf::from(app_data).join(APP_DIR_NAME).join(DATA_DIR_NAME);
    }
    if let Ok(xdg_data_home) = std::env::var("XDG_DATA_HOME") {
        return PathBuf::from(xdg_data_home)
            .join(APP_DIR_NAME)
            .join(DATA_DIR_NAME);
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join(APP_DIR_NAME)
            .join(DATA_DIR_NAME);
    }
    std::env::temp_dir().join(APP_DIR_NAME).join(DATA_DIR_NAME)
}

/// 建目录并做一次「真的能写」的探针。
///
/// 只 `create_dir_all` 成功不代表可写（只读挂载、权限受限、杀软拦截都会在写入时才失败）。
fn prepare_dir(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let probe = dir.join(PROBE_FILE_NAME);
    {
        let mut file = fs::File::create(&probe)?;
        file.write_all(b"ok")?;
        file.sync_all()?;
    }
    // 探针文件删不掉不算致命，忽略错误
    let _ = fs::remove_file(&probe);
    Ok(())
}

/// 读取数据文件内容（playlists 会先迁移到当前版本）。
///
/// # Returns
/// - 文件不存在 → `Ok(None)`（首次启动的正常情况，不是错误）
/// - 版本过新 → `Err`（调用方必须停止写入，否则会覆盖新数据）
pub fn load(kind: DataKind) -> Result<Option<String>, String> {
    load_at(kind, &ensure_data_dir().join(kind.file_name()))
}

/// 写入数据文件（原子写）。
///
/// # Returns
/// 成功时返回**实际写入的绝对路径**，便于前端/日志核对落盘位置。
pub fn save(kind: DataKind, json: &str) -> Result<String, String> {
    let path = ensure_data_dir().join(kind.file_name());
    save_at(kind, &path, json)?;
    Ok(path.to_string_lossy().into_owned())
}

/// 按路径读取（测试用，不依赖 exe 位置）。
pub(crate) fn load_at(kind: DataKind, path: &Path) -> Result<Option<String>, String> {
    let raw = match read_optional(path)? {
        Some(contents) => contents,
        None => return Ok(None),
    };
    match kind {
        DataKind::Playlists => migrate_playlists(&raw).map(Some),
        DataKind::Settings => Ok(Some(raw)),
    }
}

/// 按路径写入（测试用，不依赖 exe 位置）。
fn save_at(kind: DataKind, path: &Path, json: &str) -> Result<(), String> {
    // 先校验 JSON 合法性：宁可不写，也不要把坏数据落盘
    serde_json::from_str::<Value>(json).map_err(|error| format!("拒绝写入非法 JSON：{error}"))?;

    let normalized = match kind {
        // playlists 落盘前统一成当前版本，保证文件里永远不会出现旧结构
        DataKind::Playlists => migrate_playlists(json)?,
        DataKind::Settings => json.to_string(),
    };

    write_atomic(path, &normalized).map_err(|error| format!("写入 {} 失败：{error}", path.display()))
}

/// 把 `playlists.json` 迁移到当前版本（v4：多歌单）。
///
/// 每个旧版本**直接一步跳到 v4**，绝不串联中转——否则 v2 的歌单名
/// 会在 v2→v3（合并成单一列表）那一步被彻底丢掉。
///
/// - **v2 → v4**：每个歌单原样保留（id / name / tracks），
///   `activePlaylistId` 取原值（无效则第一个）
/// - **v3 → v4**：把扁平 `tracks` 装进一个 `p_default` / 「默认歌单」
/// - **v0/v1 → v4**：只有一个空默认歌单（历史格式只有 trackIds，无法还原曲目）
/// - **v4 → 原样返回**（不重新序列化，避免无意义地改写用户文件的排版）
/// - **v>4** → 报错：用户可能用新版存过数据，必须 stop 而不是覆盖
fn migrate_playlists(raw: &str) -> Result<String, String> {
    let value: Value =
        serde_json::from_str(raw).map_err(|error| format!("playlists.json 不是合法 JSON：{error}"))?;
    let object = value
        .as_object()
        .ok_or_else(|| "playlists.json 顶层必须是对象".to_string())?;

    // 缺 version 的历史文件按 v1 处理
    let version = object.get("version").and_then(Value::as_u64).unwrap_or(1);

    if version > PLAYLISTS_VERSION {
        return Err(format!(
            "playlists.json 版本为 v{version}，高于本程序支持的 v{PLAYLISTS_VERSION}；\
             为避免覆盖新数据，已停止读取与写入"
        ));
    }
    if version == PLAYLISTS_VERSION {
        return Ok(raw.to_string());
    }

    let migrated = match version {
        2 => playlists_from_v2(object),
        3 => single_playlist_from_flat_tracks(object),
        // v0 / v1：只有 trackIds，曲目本体无从还原
        _ => default_playlist_only(),
    };

    log::info!("playlists.json 已从 v{version} 迁移到 v{PLAYLISTS_VERSION}（多歌单）");
    serde_json::to_string(&migrated).map_err(|error| format!("迁移 playlists.json 失败：{error}"))
}

/// 只有一份空默认歌单（v0/v1 的归宿，也是"删光了"时的兜底）。
pub(crate) fn default_playlist_only() -> Value {
    json!({
        "version": PLAYLISTS_VERSION,
        "activePlaylistId": DEFAULT_PLAYLIST_ID,
        "activeTrackId": Value::Null,
        "playlists": [{
            "id": DEFAULT_PLAYLIST_ID,
            "name": DEFAULT_PLAYLIST_NAME,
            "tracks": Vec::<Value>::new(),
        }],
    })
}

/// v3 → v4：扁平 `tracks` 装进一份默认歌单。
fn single_playlist_from_flat_tracks(object: &serde_json::Map<String, Value>) -> Value {
    let tracks = object
        .get("tracks")
        .cloned()
        .filter(Value::is_array)
        .unwrap_or_else(|| Value::Array(Vec::new()));
    let active_track_id = object.get("activeTrackId").cloned().unwrap_or(Value::Null);

    json!({
        "version": PLAYLISTS_VERSION,
        "activePlaylistId": DEFAULT_PLAYLIST_ID,
        "activeTrackId": active_track_id,
        "playlists": [{
            "id": DEFAULT_PLAYLIST_ID,
            "name": DEFAULT_PLAYLIST_NAME,
            "tracks": tracks,
        }],
    })
}

/// v2 → v4：每个歌单原样搬过来（**不合并、不重命名**）。
fn playlists_from_v2(object: &serde_json::Map<String, Value>) -> Value {
    let mut playlists: Vec<Value> = Vec::new();

    if let Some(items) = object.get("playlists").and_then(Value::as_array) {
        for (index, item) in items.iter().enumerate() {
            let fallback_id = format!("p_{}", index + 1);
            let id = item
                .get("id")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .unwrap_or(&fallback_id)
                .to_string();
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("歌单 {}", index + 1));
            let tracks = item
                .get("tracks")
                .cloned()
                .filter(Value::is_array)
                .unwrap_or_else(|| Value::Array(Vec::new()));

            playlists.push(json!({ "id": id, "name": name, "tracks": tracks }));
        }
    }

    if playlists.is_empty() {
        return default_playlist_only();
    }

    // 原来的 activePlaylistId 只在真的指向某个歌单时才有意义
    let requested = object.get("activePlaylistId").and_then(Value::as_str);
    let active_id = requested
        .filter(|candidate| {
            playlists
                .iter()
                .any(|playlist| playlist.get("id").and_then(Value::as_str) == Some(*candidate))
        })
        .map(str::to_string)
        .unwrap_or_else(|| {
            playlists[0]
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_PLAYLIST_ID)
                .to_string()
        });

    json!({
        "version": PLAYLISTS_VERSION,
        "activePlaylistId": active_id,
        "activeTrackId": Value::Null,
        "playlists": playlists,
    })
}

/// 读取文件；`NotFound` 视为「还没有数据」而不是错误。
fn read_optional(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(contents) => Ok(Some(contents)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("读取 {} 失败：{error}", path.display())),
    }
}

/// 原子写：`xxx.json.tmp` → sync → rename 覆盖。
fn write_atomic(path: &Path, contents: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let file_name = path
        .file_name()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "路径缺少文件名"))?;
    let tmp_path = path.with_file_name(format!("{}.tmp", file_name.to_string_lossy()));

    {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
    }

    // Windows 上 rename 会覆盖已存在的目标文件
    match fs::rename(&tmp_path, path) {
        Ok(()) => Ok(()),
        Err(error) => {
            // 失败时清理临时文件，避免留下垃圾
            let _ = fs::remove_file(&tmp_path);
            Err(error)
        }
    }
}

// ---------------------------------------------------------------------------
// Tauri 命令
// ---------------------------------------------------------------------------

/// 读取某个数据文件的 JSON 文本（playlists 已迁移到当前版本）。
///
/// 返回 `Ok(None)` 表示文件还不存在（首次启动），前端应使用默认值。
#[tauri::command]
pub fn load_data(kind: String) -> Result<Option<String>, String> {
    let parsed = DataKind::parse(&kind)?;
    load(parsed)
}

/// 写入某个数据文件，返回写入的绝对路径。
#[tauri::command]
pub fn save_data(kind: String, json: String) -> Result<String, String> {
    let parsed = DataKind::parse(&kind)?;
    save(parsed, &json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// 一份 v2 数据（历史格式）：2 个歌单、共 3 条曲目，其中 `t_3` 与 `t_1` 的 path 重复。
    const V2_SAMPLE: &str = r#"{"version":2,"activePlaylistId":"p_1","playlists":[{"id":"p_1","name":"深夜循环","tracks":[{"id":"t_1","path":"D:\\music\\夜航西飞.flac","title":"夜航西飞","artist":"落日飞车","album":"卡萨诺瓦","durationSec":251,"format":"flac"},{"id":"t_2","path":"D:\\music\\Blue in Green.dff","title":"Blue in Green","artist":"Miles Davis","album":"Kind of Blue","durationSec":337,"format":"dff"}]},{"id":"p_2","name":"新歌单","tracks":[{"id":"t_3","path":"D:\\music\\夜航西飞.flac","title":"夜航西飞（重复）","artist":"落日飞车","album":"卡萨诺瓦","durationSec":251,"format":"flac"}]}]}"#;

    /// 一份合法的 v3 数据：扁平曲目列表（用于 v3→v4 迁移测试）。
    const V3_SAMPLE: &str = r#"{"version":3,"activeTrackId":"t_2","tracks":[{"id":"t_1","path":"D:////music////夜航西飞.flac","title":"夜航西飞","artist":"落日飞车","album":"卡萨诺瓦","durationSec":251,"format":"flac"},{"id":"t_2","path":"D:////music////Blue in Green.dff","title":"Blue in Green","artist":"Miles Davis","album":"Kind of Blue","durationSec":337,"format":"dff"}]}"#;

    /// 一份合法的 v4 数据：两个歌单。
    const V4_SAMPLE: &str = r#"{"version":4,"activePlaylistId":"p_1","activeTrackId":"t_2","playlists":[{"id":"p_1","name":"深夜循环","tracks":[{"id":"t_1","path":"D:////music////夜航西飞.flac","title":"夜航西飞","artist":"落日飞车","album":"卡萨诺瓦","durationSec":251,"format":"flac"},{"id":"t_2","path":"D:////music////Blue in Green.dff","title":"Blue in Green","artist":"Miles Davis","album":"Kind of Blue","durationSec":337,"format":"dff"}]},{"id":"p_2","name":"无损收藏","tracks":[{"id":"t_3","path":"D:////music////a.wma","title":"a","artist":"未知艺术家","album":"未知专辑","durationSec":0,"format":"wma"}]}]}"#;

    /// 每个用例独立临时目录，避免相互干扰。
    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("系统时间应晚于 UNIX 纪元")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "zpure-storage-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("创建临时目录失败");
        dir
    }

    #[test]
    fn parses_only_supported_kinds() {
        assert_eq!(DataKind::parse("playlists"), Ok(DataKind::Playlists));
        assert_eq!(DataKind::parse("settings"), Ok(DataKind::Settings));
        assert!(DataKind::parse("songs").is_err());
        assert!(DataKind::parse("../etc/passwd").is_err());
        assert!(DataKind::parse("").is_err());
    }

    #[test]
    fn file_names_are_stable() {
        assert_eq!(DataKind::Playlists.file_name(), "playlists.json");
        assert_eq!(DataKind::Settings.file_name(), "settings.json");
    }

    #[test]
    fn missing_file_returns_none() {
        let dir = temp_dir("missing");
        let path = dir.join("playlists.json");
        assert_eq!(read_optional(&path).expect("读取应成功"), None);
        assert_eq!(
            load_at(DataKind::Playlists, &path).expect("读取应成功"),
            None
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// v4 roundtrip：曲目本体与歌单结构必须原样存取。
    #[test]
    fn v4_roundtrip_keeps_playlists_and_tracks() {
        let dir = temp_dir("v4-roundtrip");
        let path = dir.join("playlists.json");

        save_at(DataKind::Playlists, &path, V4_SAMPLE).expect("写入应成功");
        let loaded = load_at(DataKind::Playlists, &path)
            .expect("读取应成功")
            .expect("文件应存在");

        // v4 原样返回，字符串级一致（不重新排版）
        assert_eq!(loaded, V4_SAMPLE);

        let value: Value = serde_json::from_str(&loaded).expect("应是合法 JSON");
        assert_eq!(value["version"], Value::from(PLAYLISTS_VERSION));
        assert_eq!(value["activePlaylistId"], "p_1");
        assert_eq!(value["activeTrackId"], "t_2");

        let playlists = value["playlists"].as_array().expect("应有 playlists");
        assert_eq!(playlists.len(), 2);
        assert_eq!(playlists[0]["name"], "深夜循环");
        assert_eq!(playlists[1]["name"], "无损收藏");
        // Windows 路径的反斜杠不能被吃掉
        assert_eq!(playlists[0]["tracks"][0]["path"], "D:////music////夜航西飞.flac");

        let _ = fs::remove_dir_all(&dir);
    }

    /// **v2 → v4：两个歌单必须都在、名字一字不差**（本轮最容易翻车的地方）。
    #[test]
    fn v2_keeps_both_playlists_and_names() {
        let dir = temp_dir("v2-to-v4");
        let path = dir.join("playlists.json");
        fs::write(&path, V2_SAMPLE).expect("写入 v2 应成功");

        let loaded = load_at(DataKind::Playlists, &path)
            .expect("迁移应成功")
            .expect("文件应存在");
        let value: Value = serde_json::from_str(&loaded).expect("应是合法 JSON");

        assert_eq!(value["version"], Value::from(PLAYLISTS_VERSION));
        assert_eq!(value["activePlaylistId"], "p_1", "原 activePlaylistId 应保留");

        let playlists = value["playlists"].as_array().expect("应有 playlists");
        assert_eq!(playlists.len(), 2, "两个歌单不能被合并");
        assert_eq!(playlists[0]["name"], "深夜循环", "歌单名必须一字不差");
        assert_eq!(playlists[1]["name"], "新歌单");
        assert_eq!(
            playlists[0]["tracks"].as_array().map(Vec::len),
            Some(2),
            "第一份歌单的曲目数"
        );
        assert_eq!(
            playlists[1]["tracks"].as_array().map(Vec::len),
            Some(1),
            "第二份歌单的曲目数"
        );
        // 重复 path 在 v2 里本来就是两条不同歌单的曲目，v4 不做去重
        assert_eq!(playlists[1]["tracks"][0]["id"], "t_3");

        let _ = fs::remove_dir_all(&dir);
    }

    /// v3 → v4：扁平列表被装进一份默认歌单。
    #[test]
    fn v3_is_wrapped_into_default_playlist() {
        let dir = temp_dir("v3-to-v4");
        let path = dir.join("playlists.json");
        fs::write(&path, V3_SAMPLE).expect("写入 v3 应成功");

        let loaded = load_at(DataKind::Playlists, &path)
            .expect("迁移应成功")
            .expect("文件应存在");
        let value: Value = serde_json::from_str(&loaded).expect("应是合法 JSON");

        assert_eq!(value["version"], Value::from(PLAYLISTS_VERSION));
        assert_eq!(value["activePlaylistId"], DEFAULT_PLAYLIST_ID);
        assert_eq!(value["activeTrackId"], "t_2", "当前曲目应保留");

        let playlists = value["playlists"].as_array().expect("应有 playlists");
        assert_eq!(playlists.len(), 1);
        assert_eq!(playlists[0]["id"], DEFAULT_PLAYLIST_ID);
        assert_eq!(playlists[0]["name"], DEFAULT_PLAYLIST_NAME);
        assert_eq!(
            playlists[0]["tracks"].as_array().map(Vec::len),
            Some(2),
            "曲目应全部搬进默认歌单"
        );
        assert!(value.get("tracks").is_none(), "v4 不应再有顶层 tracks");

        let _ = fs::remove_dir_all(&dir);
    }

    /// v1 → v4：只有一个空默认歌单。
    #[test]
    fn v1_is_migrated_to_v4() {
        let dir = temp_dir("v1-migrate");
        let path = dir.join("playlists.json");
        let v1 = r#"{"version":1,"activePlaylistId":"p_1","playlists":[{"id":"p_1","name":"老歌单","trackIds":["t_1","t_2"]}]}"#;
        fs::write(&path, v1).expect("写入 v1 应成功");

        let loaded = load_at(DataKind::Playlists, &path)
            .expect("迁移应成功")
            .expect("文件应存在");
        let value: Value = serde_json::from_str(&loaded).expect("应是合法 JSON");

        assert_eq!(value["version"], Value::from(PLAYLISTS_VERSION));
        assert_eq!(value["activePlaylistId"], DEFAULT_PLAYLIST_ID);
        assert_eq!(value["activeTrackId"], Value::Null);
        let playlists = value["playlists"].as_array().expect("应有 playlists");
        assert_eq!(playlists.len(), 1);
        assert!(
            playlists[0]["tracks"].as_array().expect("应有 tracks").is_empty(),
            "v1 无法还原曲目，应为空"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// 未来版本（v5）必须报错，而且**一个字节都不能动**。
    #[test]
    fn future_version_is_rejected_and_file_untouched() {
        let dir = temp_dir("future");
        let path = dir.join("playlists.json");
        let v5 = r#"{"version":5,"activePlaylistId":"p_1","activeTrackId":null,"playlists":[]}"#;
        fs::write(&path, v5).expect("写入 v5 应成功");

        let error = load_at(DataKind::Playlists, &path).expect_err("v5 必须报错");
        assert!(error.contains("高于"), "错误信息应说明版本过高：{error}");

        let on_disk = fs::read_to_string(&path).expect("文件应仍可读");
        assert_eq!(on_disk, v5, "原文件必须保持原样");

        let _ = fs::remove_dir_all(&dir);
    }

    /// 保存旧版本载荷时也会被规范成 v4 落盘，文件里不再出现旧结构。
    #[test]
    fn saving_v1_payload_normalizes_to_v4() {
        let dir = temp_dir("save-v1");
        let path = dir.join("playlists.json");
        let v1 = r#"{"version":1,"activePlaylistId":null,"playlists":[{"id":"p_1","name":"老歌单","trackIds":["t_1"]}]}"#;

        save_at(DataKind::Playlists, &path, v1).expect("写入应成功");

        let on_disk = fs::read_to_string(&path).expect("文件应存在");
        let value: Value = serde_json::from_str(&on_disk).expect("应是合法 JSON");
        assert_eq!(value["version"], Value::from(PLAYLISTS_VERSION));
        assert_eq!(value["playlists"].as_array().map(Vec::len), Some(1));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn overwrite_replaces_previous_content() {
        let dir = temp_dir("overwrite");
        let path = dir.join("settings.json");

        save_at(DataKind::Settings, &path, r#"{"version":1}"#).expect("首次写入应成功");
        save_at(DataKind::Settings, &path, r#"{"version":1,"theme":"light"}"#)
            .expect("覆盖写入应成功");

        let contents = read_optional(&path)
            .expect("读取应成功")
            .expect("文件应存在");
        assert!(contents.contains("light"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_leaves_no_tmp_file() {
        let dir = temp_dir("notmp");
        let path = dir.join("playlists.json");

        save_at(DataKind::Playlists, &path, V4_SAMPLE).expect("写入应成功");

        assert!(path.is_file(), "目标文件应存在");
        assert!(
            !dir.join("playlists.json.tmp").exists(),
            "不应残留 .tmp 临时文件"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_creates_missing_parent_dir() {
        let dir = temp_dir("mkdir");
        let nested = dir.join("data");
        let path = nested.join("settings.json");

        save_at(DataKind::Settings, &path, "{}").expect("写入应自动建目录");
        assert!(path.is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_invalid_json_before_touching_disk() {
        let dir = temp_dir("invalid");
        let path = dir.join("playlists.json");

        let error = save_at(DataKind::Playlists, &path, "{not json").expect_err("非法 JSON 必须拒绝");
        assert!(error.contains("非法 JSON"));
        assert!(!path.exists(), "非法数据不应产生文件");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_non_object_root() {
        let dir = temp_dir("non-object");
        let path = dir.join("playlists.json");
        fs::write(&path, "[]").expect("写入应成功");

        let error = load_at(DataKind::Playlists, &path).expect_err("顶层非对象必须报错");
        assert!(error.contains("顶层必须是对象"), "错误信息：{error}");

        let _ = fs::remove_dir_all(&dir);
    }
}
