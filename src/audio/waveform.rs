//! 波形包络计算：解码音频并按时间桶统计 min/max 峰值（用于精确区段选取器）

use crate::audio::decode::{to_stereo, TrackDecoder};
use std::path::Path;

/// 每秒钟的桶数量（分辨率 5ms / 桶）
pub const BUCKETS_PER_SEC: u32 = 200;

/// 计算整首音频的波形包络：返回 (min, max) 序列，每桶覆盖 1 / buckets_per_sec 秒
pub fn compute_waveform(path: &Path, buckets_per_sec: u32) -> Result<Vec<(f32, f32)>, String> {
    let mut dec = TrackDecoder::open(path)?;
    let rate = dec.sample_rate.max(1) as f64;
    let bucket_frames = ((rate / buckets_per_sec.max(1) as f64).max(1.0)) as usize;
    let mut out: Vec<(f32, f32)> = Vec::new();
    let mut cur_min = 0.0f32;
    let mut cur_max = 0.0f32;
    let mut cur_frames = 0usize;
    let mut stereo: Vec<[f32; 2]> = Vec::new();
    loop {
        match dec.next_chunk() {
            Ok(None) => break,
            Ok(Some(chunk)) => {
                to_stereo(&chunk.samples, chunk.channels, &mut stereo);
                for f in &stereo {
                    let m = (f[0] + f[1]) * 0.5;
                    if m < cur_min {
                        cur_min = m;
                    }
                    if m > cur_max {
                        cur_max = m;
                    }
                    cur_frames += 1;
                    if cur_frames >= bucket_frames {
                        out.push((cur_min, cur_max));
                        cur_min = 0.0;
                        cur_max = 0.0;
                        cur_frames = 0;
                    }
                }
            }
            Err(_) => break,
        }
    }
    if cur_frames > 0 {
        out.push((cur_min, cur_max));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_wav(path: &Path, freq: f32, seconds: f32, rate: u32) {
        let frames = (seconds * rate as f32) as usize;
        let data_len = frames * 2 * 2;
        let mut buf = Vec::with_capacity(44 + data_len);
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&(36 + data_len as u32).to_le_bytes());
        buf.extend_from_slice(b"WAVEfmt ");
        buf.extend_from_slice(&16u32.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&2u16.to_le_bytes());
        buf.extend_from_slice(&rate.to_le_bytes());
        buf.extend_from_slice(&(rate * 4).to_le_bytes());
        buf.extend_from_slice(&4u16.to_le_bytes());
        buf.extend_from_slice(&16u16.to_le_bytes());
        buf.extend_from_slice(b"data");
        buf.extend_from_slice(&(data_len as u32).to_le_bytes());
        for i in 0..frames {
            let t = i as f32 / rate as f32;
            let v = (2.0 * std::f32::consts::PI * freq * t).sin() * 0.5;
            let s = (v * 32767.0) as i16;
            buf.extend_from_slice(&s.to_le_bytes());
            buf.extend_from_slice(&s.to_le_bytes());
        }
        std::fs::write(path, buf).unwrap();
    }

    #[test]
    fn waveform_buckets_and_peaks() {
        let dir = std::env::temp_dir().join("musiclist-wave-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wave.wav");
        write_wav(&path, 440.0, 0.5, 48000);
        let wave = compute_waveform(&path, BUCKETS_PER_SEC).unwrap();
        // 0.5 秒 × 200 桶/秒 = 100 桶
        assert!(
            wave.len() >= 98 && wave.len() <= 102,
            "桶数量 = {}",
            wave.len()
        );
        let max_peak = wave.iter().map(|(_, hi)| *hi).fold(0.0f32, f32::max);
        let min_peak = wave.iter().map(|(lo, _)| *lo).fold(0.0f32, f32::min);
        assert!((max_peak - 0.5).abs() < 0.05, "最大峰值 = {max_peak}");
        assert!((min_peak + 0.5).abs() < 0.05, "最小峰值 = {min_peak}");
    }
}
