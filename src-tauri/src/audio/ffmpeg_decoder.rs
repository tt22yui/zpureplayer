//! ffmpeg 边车解码器。
//!
//! # 职责
//! 把 WebView 无法解码的容器/编码（ape / wma / dsf / dff …）交给随包分发的
//! `ffmpeg` 子进程，解码为 **f32le 交错立体声 PCM** 通过 stdout 管道回传。
//!
//! # 设计要点
//! - **零拷贝式流式读取**：管道按 32 KiB 分块读取，不存在「先落盘再读」的中间文件。
//! - **可注入 ffmpeg 路径**：`DecoderConfig.ffmpeg_path` 允许测试直接指向
//!   `src-tauri/binaries/ffmpeg-*.exe`，不依赖 Tauri 运行时。
//! - **不阻塞主线程**：本模块只提供同步阻塞 API，调用方（M1 的播放线程）负责放进独立线程。
//! - **无控制台闪窗**：Windows 下以 `CREATE_NO_WINDOW` 启动子进程。
//!
//! # 线程/进程约定
//! `stderr` 必须被消费，否则 ffmpeg 写满管道缓冲区会阻塞进而卡住 stdout。
//! 因此 [`decode_file_to_pcm`] 会另起线程抽干 stderr，只在失败时把内容拼进错误信息。

use std::ffi::OsString;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use anyhow::{Context, Result, anyhow, bail};

/// 统一输出采样率（Hz）。48 kHz 是 WASAPI 共享模式最常见的混音率。
pub const TARGET_SAMPLE_RATE: u32 = 48_000;
/// 统一输出声道数：交错立体声。
pub const TARGET_CHANNELS: u16 = 2;
/// 单个 f32 采样占用的字节数。
pub const BYTES_PER_SAMPLE: usize = 4;
/// 管道读取的块大小。
const READ_CHUNK_BYTES: usize = 32 * 1024;
/// 失败时附加的 ffmpeg stderr 最大长度（避免错误信息爆炸）。
const MAX_STDERR_CHARS: usize = 4096;

/// 当前编译目标的 triple，用于拼出 Tauri 2 的 sidecar 文件名
/// （`binaries/ffmpeg-<triple>[.exe]`）。
pub const TARGET_TRIPLE: &str = if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
    "x86_64-pc-windows-msvc"
} else if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
    "aarch64-pc-windows-msvc"
} else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
    "x86_64-apple-darwin"
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    "aarch64-apple-darwin"
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    "x86_64-unknown-linux-gnu"
} else {
    "unknown-target"
};

/// 解码器配置。
///
/// `sample_rate` / `channels` 同时决定 ffmpeg 的输出格式与调用方对 PCM 的解释方式，
/// 两者必须一致，否则采样会被解释成噪声。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecoderConfig {
    /// ffmpeg 可执行文件路径。
    pub ffmpeg_path: PathBuf,
    /// 期望的输出采样率。
    pub sample_rate: u32,
    /// 期望的输出声道数。
    pub channels: u16,
    /// 额外的输入侧参数（极少使用，留给 M1 处理特殊容器时扩展）。
    pub extra_input_args: Vec<String>,
}

impl DecoderConfig {
    /// 使用默认输出格式（48 kHz / 2ch）构造配置。
    pub fn new<P: Into<PathBuf>>(ffmpeg_path: P) -> Self {
        Self {
            ffmpeg_path: ffmpeg_path.into(),
            sample_rate: TARGET_SAMPLE_RATE,
            channels: TARGET_CHANNELS,
            extra_input_args: Vec::new(),
        }
    }
}

/// 解码结果：一段连续的交错立体声 PCM。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PcmBuffer {
    /// 交错采样数据（L,R,L,R,…）。
    pub samples: Vec<f32>,
    /// 采样率（Hz）。
    pub sample_rate: u32,
    /// 声道数。
    pub channels: u16,
}

impl PcmBuffer {
    /// 帧数（一帧 = 所有声道各一个采样）。
    pub fn frame_count(&self) -> usize {
        match self.channels {
            0 => 0,
            channels => self.samples.len() / usize::from(channels),
        }
    }

    /// 时长（秒）。
    pub fn duration_secs(&self) -> f64 {
        if self.sample_rate == 0 {
            return 0.0;
        }
        self.frame_count() as f64 / f64::from(self.sample_rate)
    }

    /// 峰值绝对值，用于静音检测与 M1 的波形概览。
    pub fn peak(&self) -> f32 {
        self.samples
            .iter()
            .fold(0.0_f32, |acc, sample| acc.max(sample.abs()))
    }

    /// 是否全静音（峰值低于 1e-6）。
    pub fn is_silent(&self) -> bool {
        self.peak() < 1e-6
    }
}

/// 查找可用的 ffmpeg 可执行文件。
///
/// 查找顺序：
/// 1. 环境变量 `ZPURE_FFMPEG_PATH`（便于测试与排障时覆盖）；
/// 2. 主程序同目录下的 sidecar（生产环境由 Tauri 放到 exe 旁边）；
/// 3. `CARGO_MANIFEST_DIR/binaries/`（开发与 `cargo test` 场景）；
/// 4. 系统 `PATH` 中的 `ffmpeg`。
///
/// 找不到返回 `None`（调用方自行决定降级或报错）。
pub fn resolve_ffmpeg_path() -> Option<PathBuf> {
    if let Ok(raw) = std::env::var("ZPURE_FFMPEG_PATH") {
        let candidate = PathBuf::from(raw);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    for candidate in sidecar_candidates() {
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    if let Ok(paths) = std::env::var("PATH") {
        for dir in std::env::split_paths(&paths) {
            for name in executable_names() {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    None
}

/// 候选 sidecar 路径列表（已去重不需要，调用方只取第一个存在者）。
fn sidecar_candidates() -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    let with_triple = format!("ffmpeg-{TARGET_TRIPLE}{}", exe_suffix());
    let plain = format!("ffmpeg{}", exe_suffix());

    // 生产环境：Tauri 把 sidecar 放在主程序同目录
    if let Ok(current_exe) = std::env::current_exe()
        && let Some(dir) = current_exe.parent()
    {
        candidates.push(dir.join(&with_triple));
        candidates.push(dir.join(&plain));
    }

    // 开发 / 测试环境：仓库内的 binaries 目录
    let binaries_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries");
    candidates.push(binaries_dir.join(&with_triple));
    candidates.push(binaries_dir.join(&plain));

    candidates
}

/// 平台可执行文件后缀。
fn exe_suffix() -> &'static str {
    if cfg!(windows) { ".exe" } else { "" }
}

/// 平台下可执行文件的候选名。
fn executable_names() -> &'static [&'static str] {
    if cfg!(windows) {
        &["ffmpeg.exe", "ffmpeg"]
    } else {
        &["ffmpeg"]
    }
}

/// 用默认配置（自动探测 ffmpeg）启动解码进程。
///
/// 返回的 [`Child`] 的 `stdout` 为 PCM 管道，`stderr` 为错误输出管道；
/// 调用方**必须**同时消费两者，否则可能死锁。
pub fn spawn_decoder(input: &Path) -> Result<Child> {
    let ffmpeg_path = resolve_ffmpeg_path().ok_or_else(|| {
        anyhow!(
            "未找到 ffmpeg 可执行文件（期望 sidecar：binaries/ffmpeg-{}{}）",
            TARGET_TRIPLE,
            exe_suffix()
        )
    })?;
    spawn_decoder_with(&DecoderConfig::new(ffmpeg_path), input)
}

/// 用指定配置启动解码进程。
pub fn spawn_decoder_with(config: &DecoderConfig, input: &Path) -> Result<Child> {
    if !input.is_file() {
        bail!("输入文件不存在或不是普通文件：{}", input.display());
    }
    if config.channels == 0 || config.sample_rate == 0 {
        bail!(
            "非法的输出格式：{} Hz / {} 声道",
            config.sample_rate,
            config.channels
        );
    }
    if !config.ffmpeg_path.is_file() {
        bail!("ffmpeg 不存在：{}", config.ffmpeg_path.display());
    }

    let mut command = Command::new(&config.ffmpeg_path);
    command
        .args(build_decoder_args(config, input))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    // Windows：不要弹出控制台窗口
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    command.spawn().with_context(|| {
        format!(
            "启动 ffmpeg 失败：{}（输入 {}）",
            config.ffmpeg_path.display(),
            input.display()
        )
    })
}

/// 构造 ffmpeg 参数：`-v error -i <path> -f f32le -ac N -ar R -`。
///
/// `-nostdin` 避免 ffmpeg 抢走父进程的标准输入。
fn build_decoder_args(config: &DecoderConfig, input: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::with_capacity(16);
    args.push(OsString::from("-nostdin"));
    args.push(OsString::from("-v"));
    args.push(OsString::from("error"));
    args.push(OsString::from("-i"));
    args.push(input.as_os_str().to_os_string());
    for extra in &config.extra_input_args {
        args.push(OsString::from(extra));
    }
    args.push(OsString::from("-f"));
    args.push(OsString::from("f32le"));
    args.push(OsString::from("-ac"));
    args.push(OsString::from(config.channels.to_string()));
    args.push(OsString::from("-ar"));
    args.push(OsString::from(config.sample_rate.to_string()));
    args.push(OsString::from("-"));
    args
}

/// 把 `reader` 中所有 `f32le` 字节流转换为采样数组。
///
/// 末尾不足 4 字节的残片会被丢弃（管道被中断时的正常现象）。
pub fn read_all_samples<R: Read>(mut reader: R) -> Result<Vec<f32>> {
    let mut samples: Vec<f32> = Vec::new();
    let mut pending: Vec<u8> = Vec::with_capacity(BYTES_PER_SAMPLE);
    let mut chunk = [0_u8; READ_CHUNK_BYTES];

    loop {
        let read = reader
            .read(&mut chunk)
            .context("从 ffmpeg 管道读取 PCM 失败")?;
        if read == 0 {
            break;
        }

        let mut cursor = 0_usize;

        // 先补齐上一轮遗留的半个采样
        if !pending.is_empty() {
            let needed = BYTES_PER_SAMPLE - pending.len();
            let take = needed.min(read);
            pending.extend_from_slice(&chunk[..take]);
            cursor += take;
            if pending.len() == BYTES_PER_SAMPLE {
                samples.push(f32::from_le_bytes([
                    pending[0], pending[1], pending[2], pending[3],
                ]));
                pending.clear();
            }
        }

        // 整块批量转换
        while cursor + BYTES_PER_SAMPLE <= read {
            let mut bytes = [0_u8; BYTES_PER_SAMPLE];
            bytes.copy_from_slice(&chunk[cursor..cursor + BYTES_PER_SAMPLE]);
            samples.push(f32::from_le_bytes(bytes));
            cursor += BYTES_PER_SAMPLE;
        }

        // 尾部的不足一采样部分留到下一轮
        if cursor < read {
            pending.extend_from_slice(&chunk[cursor..read]);
        }
    }

    Ok(samples)
}

/// 读取最多 `max_frames` 帧（不足则读到流结束）。
///
/// 读取量换算成字节后交给 [`read_all_samples`]，因此返回值同样是交错立体声。
pub fn read_frames<R: Read>(reader: R, max_frames: usize, channels: u16) -> Result<Vec<f32>> {
    let channel_count = usize::from(channels.max(1));
    let max_bytes = max_frames
        .saturating_mul(channel_count)
        .saturating_mul(BYTES_PER_SAMPLE);
    read_all_samples(reader.take(max_bytes as u64))
}

/// 解码整个文件为 PCM 缓冲（阻塞直到 ffmpeg 退出）。
pub fn decode_file_to_pcm(config: &DecoderConfig, input: &Path) -> Result<PcmBuffer> {
    let mut child = spawn_decoder_with(config, input)?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow!("无法获取 ffmpeg 的 stdout 管道"))?;
    let stderr = child.stderr.take();

    // 必须并发抽干 stderr，否则管道写满后 ffmpeg 会阻塞
    let stderr_reader = stderr.map(|mut handle| {
        std::thread::spawn(move || {
            let mut buffer = String::new();
            if handle.read_to_string(&mut buffer).is_err() {
                buffer.push_str("<读取 ffmpeg stderr 失败>");
            }
            buffer
        })
    });

    let samples = read_all_samples(BufReader::with_capacity(READ_CHUNK_BYTES, stdout))
        .with_context(|| format!("读取 PCM 管道失败：{}", input.display()))?;

    let status = child.wait().context("等待 ffmpeg 进程退出失败")?;

    let stderr_text = stderr_reader
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default();
    let stderr_trimmed = truncate_stderr(&stderr_text);

    if !status.success() {
        bail!(
            "ffmpeg 解码失败（退出码 {:?}）：{}{}",
            status.code(),
            input.display(),
            if stderr_trimmed.is_empty() {
                String::new()
            } else {
                format!("\nffmpeg stderr:\n{stderr_trimmed}")
            }
        );
    }

    if !stderr_trimmed.is_empty() {
        log::warn!(
            "ffmpeg 报告了非致命信息（{}）：\n{}",
            input.display(),
            stderr_trimmed
        );
    }

    Ok(PcmBuffer {
        samples,
        sample_rate: config.sample_rate,
        channels: config.channels,
    })
}

/// 用自动探测到的 ffmpeg 解码整个文件。
pub fn decode_file(input: &Path) -> Result<PcmBuffer> {
    let ffmpeg_path = resolve_ffmpeg_path().ok_or_else(|| {
        anyhow!(
            "未找到 ffmpeg 可执行文件（期望 sidecar：binaries/ffmpeg-{}{}）",
            TARGET_TRIPLE,
            exe_suffix()
        )
    })?;
    decode_file_to_pcm(&DecoderConfig::new(ffmpeg_path), input)
}

/// 截断过长的 stderr，保留开头部分便于定位问题。
fn truncate_stderr(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= MAX_STDERR_CHARS {
        return trimmed.to_string();
    }
    let head: String = trimmed.chars().take(MAX_STDERR_CHARS).collect();
    format!("{head}\n…（已截断）")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn reads_interleaved_f32_le_samples() {
        let mut bytes = Vec::new();
        for sample in [0.0_f32, 0.5, -0.5, 1.0] {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }

        let samples = read_all_samples(Cursor::new(bytes)).expect("读取应成功");
        assert_eq!(samples, vec![0.0, 0.5, -0.5, 1.0]);
    }

    #[test]
    fn drops_trailing_partial_sample() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&0.25_f32.to_le_bytes());
        bytes.extend_from_slice(&[0x01, 0x02]); // 半个采样，应被丢弃

        let samples = read_all_samples(Cursor::new(bytes)).expect("读取应成功");
        assert_eq!(samples, vec![0.25]);
    }

    #[test]
    fn assembles_samples_across_chunk_boundaries() {
        // 构造跨越 READ_CHUNK_BYTES 边界的数据（且不是 4 的整数倍偏移）
        let sample_count = READ_CHUNK_BYTES / BYTES_PER_SAMPLE + 3;
        let mut bytes = Vec::with_capacity(sample_count * BYTES_PER_SAMPLE);
        for index in 0..sample_count {
            let value = (index as f32) / 1000.0;
            bytes.extend_from_slice(&value.to_le_bytes());
        }

        let samples = read_all_samples(Cursor::new(bytes)).expect("读取应成功");
        assert_eq!(samples.len(), sample_count);
        assert!((samples[sample_count - 1] - (sample_count - 1) as f32 / 1000.0).abs() < 1e-6);
    }

    #[test]
    fn read_frames_limits_output_length() {
        let mut bytes = Vec::new();
        for index in 0..100_i32 {
            bytes.extend_from_slice(&(index as f32).to_le_bytes());
        }

        let samples = read_frames(Cursor::new(bytes), 10, TARGET_CHANNELS).expect("读取应成功");
        assert_eq!(samples.len(), 20, "10 帧立体声 = 20 个采样");
    }

    #[test]
    fn pcm_buffer_helpers_are_consistent() {
        let buffer = PcmBuffer {
            samples: vec![0.0, 0.5, -1.0, 1.0],
            sample_rate: 48_000,
            channels: 2,
        };
        assert_eq!(buffer.frame_count(), 2);
        assert!((buffer.duration_secs() - 2.0 / 48_000.0).abs() < f64::EPSILON);
        assert!((buffer.peak() - 1.0).abs() < 1e-6);
        assert!(!buffer.is_silent());

        let silent = PcmBuffer {
            samples: vec![0.0; 8],
            sample_rate: 48_000,
            channels: 2,
        };
        assert!(silent.is_silent());
    }

    #[test]
    fn decode_rejects_missing_input_file() {
        let config = DecoderConfig::new(std::env::current_exe().expect("当前 exe 路径"));
        let error = decode_file_to_pcm(&config, Path::new("definitely-not-exists.zpuretest"))
            .expect_err("不存在的文件必须报错");
        assert!(error.to_string().contains("输入文件不存在"));
    }

    #[test]
    fn decoder_args_match_expected_shape() {
        let config = DecoderConfig::new("ffmpeg.exe");
        let args: Vec<String> = build_decoder_args(&config, Path::new("sample.ape"))
            .into_iter()
            .map(|value| value.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            vec![
                "-nostdin", "-v", "error", "-i", "sample.ape", "-f", "f32le", "-ac", "2", "-ar",
                "48000", "-",
            ]
        );
    }
}
