//! 流式立体声重采样器：Catmull-Rom 三次插值

/// 将源采样率音频流重采样到目标采样率（立体声帧）
pub struct StereoResampler {
    step: f64,
    pos: f64,
    hist: [[f32; 2]; 3],
    bypass: bool,
}

impl StereoResampler {
    pub fn new(src_rate: u32, dst_rate: u32) -> Self {
        let bypass = src_rate == dst_rate;
        Self {
            step: src_rate as f64 / dst_rate.max(1) as f64,
            pos: 0.0,
            hist: [[0.0; 2]; 3],
            bypass,
        }
    }

    pub fn reset(&mut self) {
        self.pos = 0.0;
        self.hist = [[0.0; 2]; 3];
    }

    /// 处理一块输入帧，输出交织立体声样本追加到 `out`
    pub fn process(&mut self, input: &[[f32; 2]], out: &mut Vec<f32>) {
        if input.is_empty() {
            return;
        }
        if self.bypass {
            for f in input {
                out.push(f[0]);
                out.push(f[1]);
            }
            return;
        }
        let n = input.len() as i64;
        // 逻辑序列：[-3, -1] 为历史帧，[0, n-1] 为当前输入块
        let get = |idx: i64, hist: &[[f32; 2]; 3], input: &[[f32; 2]]| -> [f32; 2] {
            if idx < 0 {
                hist[(idx + 3).clamp(0, 2) as usize]
            } else {
                input[idx as usize]
            }
        };
        loop {
            let p = self.pos;
            let i = p.floor() as i64;
            // 需要 x[i-1] .. x[i+2]，其中 i+2 必须落在当前输入块内
            if i + 2 > n - 1 {
                break;
            }
            if i - 1 < -3 {
                self.pos += self.step;
                continue;
            }
            let frac = (p - i as f64) as f32;
            let x0 = get(i - 1, &self.hist, input);
            let x1 = get(i, &self.hist, input);
            let x2 = get(i + 1, &self.hist, input);
            let x3 = get(i + 2, &self.hist, input);
            out.push(cubic(x0[0], x1[0], x2[0], x3[0], frac));
            out.push(cubic(x0[1], x1[1], x2[1], x3[1], frac));
            self.pos += self.step;
        }
        // 更新历史：输入块最后 3 帧
        for f in input {
            self.hist[0] = self.hist[1];
            self.hist[1] = self.hist[2];
            self.hist[2] = *f;
        }
        self.pos -= n as f64;
    }
}

#[inline]
fn cubic(x0: f32, x1: f32, x2: f32, x3: f32, t: f32) -> f32 {
    let c0 = x1;
    let c1 = 0.5 * (x2 - x0);
    let c2 = x0 - 2.5 * x1 + 2.0 * x2 - 0.5 * x3;
    let c3 = 0.5 * (x3 - x0) + 1.5 * (x1 - x2);
    ((c3 * t + c2) * t + c1) * t + c0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gen_sine(freq: f32, sr: u32, frames: usize) -> Vec<[f32; 2]> {
        (0..frames)
            .map(|i| {
                let t = i as f32 / sr as f32;
                let v = (2.0 * std::f32::consts::PI * freq * t).sin() * 0.5;
                [v, v]
            })
            .collect()
    }

    #[test]
    fn bypass_same_rate() {
        let mut r = StereoResampler::new(48000, 48000);
        let input = gen_sine(440.0, 48000, 1000);
        let mut out = Vec::new();
        r.process(&input, &mut out);
        assert_eq!(out.len(), 2000);
        for (i, f) in input.iter().enumerate() {
            assert!((out[i * 2] - f[0]).abs() < 1e-6);
        }
    }

    #[test]
    fn upsample_44100_to_48000_length() {
        let mut r = StereoResampler::new(44100, 48000);
        let input = gen_sine(1000.0, 44100, 44100);
        let mut out = Vec::new();
        // 分块处理模拟流式
        for chunk in input.chunks(1024) {
            r.process(chunk, &mut out);
        }
        let frames = out.len() / 2;
        // 输出帧数应接近 48000（允许因前瞻保留少量尾帧）
        assert!(frames > 47400 && frames <= 48000, "frames = {frames}");
    }

    #[test]
    fn downsample_96000_to_48000_length() {
        let mut r = StereoResampler::new(96000, 48000);
        let input = gen_sine(1000.0, 96000, 96000);
        let mut out = Vec::new();
        for chunk in input.chunks(1024) {
            r.process(chunk, &mut out);
        }
        let frames = out.len() / 2;
        assert!(frames > 47500 && frames <= 48000, "frames = {frames}");
    }

    #[test]
    fn preserves_sine_amplitude_after_resampling() {
        let mut r = StereoResampler::new(44100, 48000);
        let input = gen_sine(1000.0, 44100, 44100);
        let mut out = Vec::new();
        for chunk in input.chunks(512) {
            r.process(chunk, &mut out);
        }
        // 取中段计算峰值，应接近 0.5
        let frames = out.len() / 2;
        let mut peak: f32 = 0.0;
        for i in frames / 4..frames * 3 / 4 {
            peak = peak.max(out[i * 2].abs());
        }
        assert!((peak - 0.5).abs() < 0.02, "peak = {peak}");
    }

    #[test]
    fn handles_tiny_chunks() {
        let mut r = StereoResampler::new(44100, 48000);
        let input = gen_sine(440.0, 44100, 5000);
        let mut out = Vec::new();
        for f in &input {
            r.process(std::slice::from_ref(f), &mut out);
        }
        assert!(!out.is_empty());
        assert!(out.iter().all(|v| v.is_finite()));
    }
}
