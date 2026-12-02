//! 音频子系统。
//!
//! 双引擎路由（M1 完整实现）：
//! - WebView 原生能力可解的格式（mp3/flac/wav/m4a/ogg）→ `<audio>` + `asset://`；
//! - WebView 解不了的格式（ape/wma/dsf/dff）→ 本模块的 ffmpeg 边车解码，PCM 交给 cpal 输出。

pub mod ffmpeg_decoder;
pub mod output;
