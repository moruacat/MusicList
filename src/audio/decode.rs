//! 基于 symphonia 的音频解码封装：格式探测、元数据、时长、seek 与流式解码

use std::fs::File;
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CodecParameters, Decoder, DecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::{MetadataOptions, StandardTagKey, Value};
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

/// 支持扫描的音频扩展名
pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "wav", "ogg", "oga", "m4a", "mp4", "aac", "aiff", "aif", "caf", "mka", "mkv",
];

pub fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// 探测得到的音频文件信息
#[derive(Clone, Debug)]
pub struct FileMeta {
    pub duration: Option<f64>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// ReplayGain 曲目增益（dB，优先 Track 标签，回退 Album 标签）
    pub replay_gain_db: Option<f32>,
    /// ReplayGain 峰值（线性 0..1，用于峰值保护）
    pub replay_peak: Option<f32>,
    /// 年份（从 Year/Date 标签解析）
    pub year: Option<u32>,
}

/// 解析 ReplayGain 标签值：字符串如 "-6.3 dB" / "0.985"，或数值标签
fn tag_f32(v: &Value) -> Option<f32> {
    match v {
        Value::String(s) => {
            let t = s.trim();
            let t = t
                .strip_suffix("dB")
                .or_else(|| t.strip_suffix("db"))
                .unwrap_or(t)
                .trim();
            t.split(|c: char| c.is_whitespace() || c == ',')
                .next()?
                .parse::<f32>()
                .ok()
        }
        Value::Float(f) => Some(*f as f32),
        Value::SignedInt(i) => Some(*i as f32),
        Value::UnsignedInt(u) => Some(*u as f32),
        _ => None,
    }
}

fn hint_for(path: &Path) -> Hint {
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    hint
}

fn compute_duration(params: &CodecParameters) -> Option<f64> {
    let n_frames = params.n_frames?;
    if let Some(tb) = params.time_base {
        let t = tb.calc_time(n_frames);
        let secs = t.seconds as f64 + t.frac;
        if secs > 0.0 {
            return Some(secs);
        }
    }
    let sr = params.sample_rate?;
    if sr > 0 {
        Some(n_frames as f64 / sr as f64)
    } else {
        None
    }
}

/// 快速探测文件：时长与标签信息（用于音乐库扫描、添加曲目）
pub fn probe_meta(path: &Path) -> Result<FileMeta, String> {
    let file = File::open(path).map_err(|e| format!("无法打开文件：{e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());
    let format_opts = FormatOptions {
        enable_gapless: true,
        ..Default::default()
    };
    let metadata_opts = MetadataOptions::default();
    let probed = symphonia::default::get_probe()
        .format(&hint_for(path), mss, &format_opts, &metadata_opts)
        .map_err(|e| format!("无法识别音频格式：{e}"))?;
    let mut format = probed.format;
    let duration = {
        let track = format
            .default_track()
            .ok_or_else(|| "文件中没有音频轨道".to_string())?;
        compute_duration(&track.codec_params)
    };

    let mut title = None;
    let mut artist = None;
    let mut album = None;
    let mut rg_track: Option<f32> = None;
    let mut rg_album: Option<f32> = None;
    let mut rg_peak: Option<f32> = None;
    let mut year: Option<u32> = None;
    if let Some(rev) = format.metadata().current() {
        for tag in rev.tags() {
            // ReplayGain 数值标签先处理（可能以字符串或数值形式保存）
            match tag.std_key {
                Some(StandardTagKey::ReplayGainTrackGain) if rg_track.is_none() => {
                    rg_track = tag_f32(&tag.value);
                }
                Some(StandardTagKey::ReplayGainAlbumGain) if rg_album.is_none() => {
                    rg_album = tag_f32(&tag.value);
                }
                Some(StandardTagKey::ReplayGainTrackPeak) if rg_peak.is_none() => {
                    rg_peak = tag_f32(&tag.value);
                }
                Some(StandardTagKey::ReplayGainAlbumPeak) if rg_peak.is_none() => {
                    rg_peak = tag_f32(&tag.value);
                }
                _ => {}
            }
            let text = match &tag.value {
                Value::String(s) => s.trim().to_string(),
                _ => continue,
            };
            if text.is_empty() {
                continue;
            }
            match tag.std_key {
                Some(StandardTagKey::TrackTitle) if title.is_none() => title = Some(text),
                Some(StandardTagKey::Artist) if artist.is_none() => artist = Some(text),
                Some(StandardTagKey::Album) if album.is_none() => album = Some(text),
                Some(StandardTagKey::Date) | Some(StandardTagKey::OriginalDate) | Some(StandardTagKey::EncodingDate) if year.is_none() => {
                    year = text.chars().take(4).collect::<String>().parse::<u32>().ok();
                }
                _ => {}
            }
        }
    }
    Ok(FileMeta {
        duration,
        title: title.filter(|s| !s.is_empty()),
        artist: artist.filter(|s| !s.is_empty()),
        album: album.filter(|s| !s.is_empty()),
        year,
        replay_gain_db: rg_track.or(rg_album),
        replay_peak: rg_peak.filter(|p| *p > 0.0),
    })
}

/// 一块解码后的音频数据（交错 f32，源声道数）
pub struct DecodedChunk {
    pub samples: Vec<f32>,
    pub channels: u16,
}

/// 流式解码器
pub struct TrackDecoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    pub sample_rate: u32,
    pub duration: Option<f64>,
    failed_packets: u32,
}

impl TrackDecoder {
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("无法打开文件：{e}"))?;
        let mss = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());
        let format_opts = FormatOptions {
            enable_gapless: true,
            ..Default::default()
        };
        let metadata_opts = MetadataOptions::default();
        let probed = symphonia::default::get_probe()
            .format(&hint_for(path), mss, &format_opts, &metadata_opts)
            .map_err(|e| format!("无法识别音频格式：{e}"))?;
        let format = probed.format;
        let track = format
            .default_track()
            .ok_or_else(|| "文件中没有音频轨道".to_string())?;
        let track_id = track.id;
        let params = track.codec_params.clone();
        let sample_rate = params.sample_rate.unwrap_or(44100);
        let duration = compute_duration(&params);
        let decoder = symphonia::default::get_codecs()
            .make(&params, &DecoderOptions::default())
            .map_err(|e| format!("不支持的编码格式：{e}"))?;
        Ok(Self {
            format,
            decoder,
            track_id,
            sample_rate,
            duration,
            failed_packets: 0,
        })
    }

    /// 定位到指定秒数（精确 seek）
    pub fn seek(&mut self, sec: f64) -> Result<(), String> {
        let sec = sec.max(0.0);
        let seconds = sec.floor() as u64;
        let frac = sec - seconds as f64;
        let time = Time::new(seconds, frac);
        self.format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time,
                    track_id: Some(self.track_id),
                },
            )
            .map_err(|e| format!("定位失败：{e}"))?;
        self.decoder.reset();
        Ok(())
    }

    /// 解码下一包数据；返回 Ok(None) 表示到达文件结尾
    pub fn next_chunk(&mut self) -> Result<Option<DecodedChunk>, String> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    return Ok(None)
                }
                Err(SymError::ResetRequired) => return Ok(None),
                Err(SymError::IoError(_)) => return Ok(None),
                Err(e) => return Err(format!("读取音频包失败：{e}")),
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(decoded) => {
                    let spec = *decoded.spec();
                    let mut sbuf: SampleBuffer<f32> =
                        SampleBuffer::new(decoded.capacity() as u64, spec);
                    sbuf.copy_interleaved_ref(decoded);
                    let samples = sbuf.samples().to_vec();
                    if samples.is_empty() {
                        continue;
                    }
                    self.failed_packets = 0;
                    return Ok(Some(DecodedChunk {
                        samples,
                        channels: spec.channels.count() as u16,
                    }));
                }
                Err(SymError::DecodeError(_)) => {
                    // 跳过损坏帧，连续失败过多则视为文件结束
                    self.failed_packets += 1;
                    if self.failed_packets > 64 {
                        return Ok(None);
                    }
                    continue;
                }
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    return Ok(None)
                }
                Err(SymError::IoError(_)) => return Ok(None),
                Err(e) => return Err(format!("解码失败：{e}")),
            }
        }
    }
}

/// 将任意声道数的交错样本转换为立体声帧
pub fn to_stereo(samples: &[f32], channels: u16, out: &mut Vec<[f32; 2]>) {
    out.clear();
    let ch = channels.max(1) as usize;
    match ch {
        1 => {
            for &s in samples {
                out.push([s, s]);
            }
        }
        2 => {
            let frames = samples.len() / 2;
            out.reserve(frames);
            for i in 0..frames {
                out.push([samples[i * 2], samples[i * 2 + 1]]);
            }
        }
        _ => {
            let frames = samples.len() / ch;
            out.reserve(frames);
            for i in 0..frames {
                out.push([samples[i * ch], samples[i * ch + 1]]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_gain_tag_parsing() {
        assert_eq!(
            tag_f32(&Value::String("-6.3 dB".into())),
            Some(-6.3)
        );
        assert_eq!(
            tag_f32(&Value::String(" 2.5dB ".into())),
            Some(2.5)
        );
        assert_eq!(tag_f32(&Value::String("0.985".into())), Some(0.985));
        assert_eq!(tag_f32(&Value::Float(-4.5)), Some(-4.5));
        assert_eq!(tag_f32(&Value::SignedInt(3)), Some(3.0));
        assert_eq!(tag_f32(&Value::String("N/A".into())), None);
        assert_eq!(tag_f32(&Value::Flag), None);
    }

    #[test]
    fn extension_check() {
        assert!(is_audio_file(Path::new("a/b/song.MP3")));
        assert!(is_audio_file(Path::new("x.flac")));
        assert!(!is_audio_file(Path::new("readme.txt")));
        assert!(!is_audio_file(Path::new("noext")));
    }

    #[test]
    fn stereo_conversion() {
        let mut out = Vec::new();
        to_stereo(&[0.1, 0.2, 0.3, 0.4], 2, &mut out);
        assert_eq!(out.len(), 2);
        assert!((out[1][0] - 0.3).abs() < 1e-6);
        to_stereo(&[0.5, -0.5], 1, &mut out);
        assert_eq!(out.len(), 2);
        assert!((out[1][0] - (-0.5)).abs() < 1e-6);
        // 4 声道取前两声道
        to_stereo(&[0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8], 4, &mut out);
        assert_eq!(out.len(), 2);
        assert!((out[0][0] - 0.1).abs() < 1e-6);
        assert!((out[1][1] - 0.6).abs() < 1e-6);
    }
}
