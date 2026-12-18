//! 10 段参数均衡器：RBJ peaking biquad，Direct Form II Transposed

use crate::model::{EQ_FREQS, EQ_MAX_DB};
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    pub b0: f32,
    pub b1: f32,
    pub b2: f32,
    pub a1: f32,
    pub a2: f32,
}

impl Biquad {
    pub fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
        }
    }

    /// RBJ 峰值滤波器（peaking EQ）
    pub fn peaking(freq: f32, gain_db: f32, q: f32, sample_rate: f32) -> Self {
        if gain_db.abs() < 0.01 || freq >= sample_rate * 0.49 || freq <= 0.0 {
            return Self::identity();
        }
        let a = 10f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }

    #[inline]
    pub fn tick(&self, x: f32, st: &mut BiquadState) -> f32 {
        let y = self.b0 * x + st.s1;
        st.s1 = self.b1 * x - self.a1 * y + st.s2;
        st.s2 = self.b2 * x - self.a2 * y;
        y
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BiquadState {
    pub s1: f32,
    pub s2: f32,
}

/// 一组 10 段均衡器系数（可在线程间共享）
#[derive(Clone, Debug)]
pub struct EqCoeffs {
    pub bands: [Biquad; 10],
}

impl EqCoeffs {
    pub fn flat() -> Self {
        Self {
            bands: [Biquad::identity(); 10],
        }
    }

    pub fn design(bands_db: &[f32; 10], sample_rate: u32) -> Self {
        let sr = sample_rate as f32;
        let q = 1.41;
        let mut bands = [Biquad::identity(); 10];
        for (i, band) in bands.iter_mut().enumerate() {
            let g = bands_db[i].clamp(-EQ_MAX_DB, EQ_MAX_DB);
            *band = Biquad::peaking(EQ_FREQS[i], g, q, sr);
        }
        Self { bands }
    }
}

/// 每个声道 10 段滤波器状态
#[derive(Clone, Debug)]
pub struct EqState {
    pub ch: [[BiquadState; 10]; 2],
}

impl Default for EqState {
    fn default() -> Self {
        Self {
            ch: [[BiquadState::default(); 10]; 2],
        }
    }
}

impl EqState {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    #[inline]
    pub fn process_stereo(&mut self, coeffs: &EqCoeffs, l: f32, r: f32) -> (f32, f32) {
        let mut l = l;
        let mut r = r;
        for i in 0..10 {
            let b = &coeffs.bands[i];
            l = b.tick(l, &mut self.ch[0][i]);
            r = b.tick(r, &mut self.ch[1][i]);
        }
        (l, r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 稳态幅度增益（dB）：输入正弦，取后半段 RMS
    fn measure_gain_db(freq: f32, bands_db: [f32; 10], sr: u32) -> f32 {
        let coeffs = EqCoeffs::design(&bands_db, sr);
        let mut st = EqState::default();
        let n = (sr as f32 * 1.0) as usize;
        let mut out_rms = 0.0f64;
        let mut in_rms = 0.0f64;
        let start = n / 2;
        for i in 0..n {
            let t = i as f32 / sr as f32;
            let x = (2.0 * PI * freq * t).sin() * 0.5;
            let (l, r) = st.process_stereo(&coeffs, x, x);
            assert!(l.is_finite() && r.is_finite());
            if i >= start {
                in_rms += (x as f64).powi(2);
                out_rms += (l as f64).powi(2);
            }
        }
        (10.0 * ((out_rms / in_rms).max(1e-12)).log10()) as f32
    }

    #[test]
    fn flat_eq_is_transparent() {
        let g = measure_gain_db(1000.0, [0.0; 10], 48000);
        assert!(g.abs() < 0.05, "flat gain = {g} dB");
    }

    #[test]
    fn peaking_gain_at_center_frequency() {
        let mut bands = [0.0; 10];
        bands[5] = 12.0; // 1kHz +12dB
        let g = measure_gain_db(1000.0, bands, 48000);
        assert!((g - 12.0).abs() < 0.5, "1kHz gain = {g} dB");
        // 远处频率几乎不受影响
        let g_far = measure_gain_db(50.0, bands, 48000);
        assert!(g_far.abs() < 1.0, "50Hz gain = {g_far} dB");
    }

    #[test]
    fn cut_band_attenuates() {
        let mut bands = [0.0; 10];
        bands[6] = -12.0; // 2kHz -12dB
        let g = measure_gain_db(2000.0, bands, 48000);
        assert!((g + 12.0).abs() < 0.5, "2kHz gain = {g} dB");
    }

    #[test]
    fn high_band_disabled_above_nyquist() {
        // 32k 采样率下 16k 段应被旁路，不产生 NaN
        let mut bands = [0.0; 10];
        bands[9] = 10.0;
        let g = measure_gain_db(5000.0, bands, 32000);
        assert!(g.is_finite());
    }
}
