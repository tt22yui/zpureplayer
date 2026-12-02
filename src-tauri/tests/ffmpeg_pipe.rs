//! M0 关键技术验证：ffmpeg 边车 + f32le 管道解码。
//!
//! 用 ffmpeg 自行合成 1 秒 440 Hz 正弦波，分别封装成 **wav**（WebView 可解，作为基准）
//! 与 **wma**（WebView 不可解，M1 必须走 cpal 的格式），再用本项目的解码器读取，
//! 断言两路都能拿到非空、非静音、且帧数接近 48000 的 f32 数据。
//!
//! 找不到 ffmpeg 二进制时**跳过而不是失败**，保证离线/无二进制的环境不会误红。
//! 先执行 `pnpm fetch:ffmpeg` 即可让本测试真正生效。

use std::path::{Path, PathBuf};
use std::process::Command;

use zpure_player_lib::audio::ffmpeg_decoder::{
    DecoderConfig, TARGET_CHANNELS, TARGET_SAMPLE_RATE, decode_file_to_pcm, resolve_ffmpeg_path,
};

/// 期望帧数（1 秒 @ 48 kHz）。
const EXPECTED_FRAMES: f64 = 48_000.0;
/// 帧数容差（±10%），容忍编码器补齐/裁剪与容器尾部元数据差异。
const FRAME_TOLERANCE_RATIO: f64 = 0.10;
/// 判定「非静音」的峰值下限。
const SILENCE_PEAK_THRESHOLD: f32 = 0.01;

/// 创建（或复用）本次测试的临时工作目录。
fn prepare_workdir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("zpure-m0-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("创建临时目录失败");
    dir
}

/// 调用 ffmpeg 并断言退出成功。
fn run_ffmpeg(ffmpeg: &Path, args: &[&str]) {
    let output = Command::new(ffmpeg)
        .args(args)
        .output()
        .unwrap_or_else(|error| panic!("无法执行 ffmpeg {}：{error}", ffmpeg.display()));

    if !output.status.success() {
        panic!(
            "ffmpeg 执行失败（args={args:?}）：\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// 生成 1 秒 440 Hz 正弦 wav（48 kHz / 立体声）。
fn generate_sine_wav(ffmpeg: &Path, target: &Path) {
    let target_str = target.to_string_lossy().into_owned();
    run_ffmpeg(
        ffmpeg,
        &[
            "-y",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=1",
            "-ac",
            "2",
            "-ar",
            "48000",
            &target_str,
        ],
    );
}

/// 把 wav 转成 wma（wmav2），模拟 WebView 无法解码的输入。
fn transcode_to_wma(ffmpeg: &Path, source: &Path, target: &Path) {
    let source_str = source.to_string_lossy().into_owned();
    let target_str = target.to_string_lossy().into_owned();
    run_ffmpeg(
        ffmpeg,
        &[
            "-y",
            "-v",
            "error",
            "-i",
            &source_str,
            "-c:a",
            "wmav2",
            "-ac",
            "2",
            "-ar",
            "48000",
            &target_str,
        ],
    );
}

/// 解码并返回帧数，同时做通用断言。
fn decode_and_check(config: &DecoderConfig, path: &Path, label: &str) -> usize {
    let pcm = decode_file_to_pcm(config, path)
        .unwrap_or_else(|error| panic!("{label} 解码失败：{error:#}"));

    assert_eq!(
        pcm.sample_rate, TARGET_SAMPLE_RATE,
        "{label} 采样率应为 {TARGET_SAMPLE_RATE}"
    );
    assert_eq!(
        pcm.channels, TARGET_CHANNELS,
        "{label} 声道数应为 {TARGET_CHANNELS}"
    );
    assert!(!pcm.samples.is_empty(), "{label} 未解码出任何采样");

    let frames = pcm.frame_count();
    let lower = (EXPECTED_FRAMES * (1.0 - FRAME_TOLERANCE_RATIO)) as usize;
    let upper = (EXPECTED_FRAMES * (1.0 + FRAME_TOLERANCE_RATIO)) as usize;
    assert!(
        (lower..=upper).contains(&frames),
        "{label} 帧数 {frames} 超出容差范围 {lower}..={upper}"
    );

    assert!(
        pcm.peak() > SILENCE_PEAK_THRESHOLD,
        "{label} 数据接近全零（peak={}），解码链路可能有问题",
        pcm.peak()
    );

    println!(
        "{label} 解码成功：{frames} 帧 / {:.3}s，peak={:.4}",
        pcm.duration_secs(),
        pcm.peak()
    );

    frames
}

#[test]
fn decodes_synthetic_wav_and_wma_through_pipe() {
    let Some(ffmpeg) = resolve_ffmpeg_path() else {
        eprintln!(
            "跳过 ffmpeg 管道解码测试：未找到 ffmpeg 二进制。\
             请先执行 `pnpm fetch:ffmpeg`（约 130 MB），或设置环境变量 ZPURE_FFMPEG_PATH。"
        );
        return;
    };

    println!("使用 ffmpeg：{}", ffmpeg.display());
    let workdir = prepare_workdir("wav-wma");
    let wav_path = workdir.join("sine440.wav");
    let wma_path = workdir.join("sine440.wma");

    generate_sine_wav(&ffmpeg, &wav_path);
    transcode_to_wma(&ffmpeg, &wav_path, &wma_path);

    assert!(
        wav_path.is_file() && wma_path.is_file(),
        "测试素材生成失败：{:?}",
        workdir
    );

    let config = DecoderConfig::new(ffmpeg.clone());
    let wav_frames = decode_and_check(&config, &wav_path, "wav");
    let wma_frames = decode_and_check(&config, &wma_path, "wma");

    // wma 有编码器延迟/补齐，帧数不要求与 wav 严格相等，但量级必须一致
    let diff_ratio =
        (wav_frames as f64 - wma_frames as f64).abs() / (wav_frames as f64).max(1.0);
    assert!(
        diff_ratio <= FRAME_TOLERANCE_RATIO,
        "wav({wav_frames}) 与 wma({wma_frames}) 帧数偏差过大：{:.1}%",
        diff_ratio * 100.0
    );

    let _ = std::fs::remove_dir_all(&workdir);
}

#[test]
fn decoder_reports_error_for_garbage_input() {
    let Some(ffmpeg) = resolve_ffmpeg_path() else {
        eprintln!("跳过：未找到 ffmpeg 二进制，先执行 `pnpm fetch:ffmpeg`。");
        return;
    };

    let workdir = prepare_workdir("garbage");
    let garbage_path = workdir.join("not-audio.bin");
    std::fs::write(&garbage_path, vec![0x5a_u8; 4096]).expect("写入垃圾数据失败");

    let config = DecoderConfig::new(ffmpeg);
    let result = decode_file_to_pcm(&config, &garbage_path);
    assert!(result.is_err(), "非法输入必须返回错误而不是空数据");

    let _ = std::fs::remove_dir_all(&workdir);
}
