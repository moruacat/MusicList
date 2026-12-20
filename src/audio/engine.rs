//! 音频引擎：cpal 输出流 + 混音器（音乐通道 + 多音效通道 + 三组音量）

use crate::audio::eq::EqCoeffs;
use crate::audio::track::{db_to_lin, render_track, TrackRuntime};
use crate::model::{DuckSidechain, EqSettings, SfxRoute, TrackItem};
use arc_swap::ArcSwap;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

fn store_f32(a: &AtomicU32, v: f32) {
    a.store(v.to_bits(), Ordering::Relaxed);
}

fn load_f32(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Ordering::Relaxed))
}

/// 当前音乐播放状态快照
#[derive(Clone, Debug)]
pub struct MusicStatus {
    /// 绝对曲目位置（秒，含起始段偏移）
    pub pos_sec: f64,
    /// 曲目总时长（秒），未知为 0
    pub duration_sec: f64,
}

/// 正在播放（或淡出中）的音效状态快照
#[derive(Clone, Copy, Debug)]
pub struct SfxStatus {
    pub id: u64,
    /// 当前播放区间进度 0..1
    pub progress: f32,
    /// 距本次结束的剩余秒数
    pub remaining_sec: f64,
    /// 是否循环（当前循环中）
    pub looping: bool,
    /// 是否处于淡出停止过程
    pub fading: bool,
}

/// 实时电平表快照（线性峰值 0..1+）
#[derive(Clone, Copy, Debug, Default)]
pub struct MeterLevels {
    pub left: f32,
    pub right: f32,
    pub music: f32,
    pub sfx: f32,
    /// 削波事件计数（增加表示限幅后输出仍超过阈值，即真实削波）
    pub clip_seq: u64,
    /// 限幅器当前增益衰减量（dB，>= 0，0 表示未动作）
    pub limiter_gr: f32,
}

struct Mixer {
    music: Option<TrackRuntime>,
    sfx: Vec<TrackRuntime>,
    /// 正在淡出的旧轨道（切换/停止时避免爆音）
    dying: Vec<TrackRuntime>,
    music_cur: f32,
    sfx_cur: f32,
    master_cur: f32,
    /// 闪避包络（1.0 不压低，向 duck_gain 过渡）：进入闪避较快、恢复较慢
    duck_cur: f32,
}

impl Mixer {
    fn new() -> Self {
        Self {
            music: None,
            sfx: Vec::new(),
            dying: Vec::new(),
            music_cur: 0.0,
            sfx_cur: 0.0,
            master_cur: 0.0,
            duck_cur: 1.0,
        }
    }
}

struct EngineInner {
    mixer: Mutex<Mixer>,
    master_vol: AtomicU32,
    music_vol: AtomicU32,
    sfx_vol: AtomicU32,
    /// 音乐自然播放结束事件（存曲目 id，0 表示无）
    finished_event: AtomicU64,
    /// 总均衡器（10 段）
    master_eq_coeffs: ArcSwap<EqCoeffs>,
    master_eq_active: AtomicBool,
    master_eq_gain: AtomicU32,
    /// 音效播放时自动压低音乐音量
    auto_duck: AtomicBool,
    /// 手动闪避（底栏按钮或按住左/右 Alt），与音效闪避使用同一幅度但独立触发
    manual_duck: AtomicBool,
    duck_gain: AtomicU32,
    /// 混音器静音（音乐 / 音效 / 总输出）
    music_muted: AtomicBool,
    sfx_muted: AtomicBool,
    master_muted: AtomicBool,
    /// 混音器独奏（音乐 / 音效）
    music_solo: AtomicBool,
    sfx_solo: AtomicBool,
    /// 自动音量压制（限幅器）
    limiter_enabled: AtomicBool,
    limiter_threshold: AtomicU32,
    /// 限幅器启动 / 释放时间（ms）与当前增益衰减（dB）
    limiter_attack_ms: AtomicU32,
    limiter_release_ms: AtomicU32,
    meter_limiter_gr: AtomicU32,
    /// 闪避参数：侧链阈值（线性）、启动/释放/保持（ms）与侧链源
    duck_threshold: AtomicU32,
    duck_attack_ms: AtomicU32,
    duck_release_ms: AtomicU32,
    duck_hold_ms: AtomicU32,
    duck_source: AtomicU8,
    /// 电平表（线性峰值）与削波事件计数
    meter_left: AtomicU32,
    meter_right: AtomicU32,
    meter_music: AtomicU32,
    meter_sfx: AtomicU32,
    clip_seq: AtomicU64,
    sample_rate: u32,
}

/// 回调上下文：持有临时混音缓冲
struct CallbackCtx {
    inner: Arc<EngineInner>,
    tmp: TmpBuffers,
    /// 限幅器当前增益（1.0 表示不衰减）
    limit_gain: f32,
    /// 闪避保持剩余秒数（触发消失后继续保持压低）
    duck_hold_left: f32,
}

struct TmpBuffers {
    mus_l: Vec<f32>,
    mus_r: Vec<f32>,
    sfx_l: Vec<f32>,
    sfx_r: Vec<f32>,
}

impl TmpBuffers {
    fn new() -> Self {
        Self {
            mus_l: Vec::new(),
            mus_r: Vec::new(),
            sfx_l: Vec::new(),
            sfx_r: Vec::new(),
        }
    }

    fn prepare(&mut self, frames: usize) {
        for v in [&mut self.mus_l, &mut self.mus_r, &mut self.sfx_l, &mut self.sfx_r] {
            v.clear();
            v.resize(frames, 0.0);
        }
    }
}

impl CallbackCtx {
    fn new(inner: Arc<EngineInner>) -> Self {
        Self {
            inner,
            tmp: TmpBuffers::new(),
            limit_gain: 1.0,
            duck_hold_left: 0.0,
        }
    }

    /// 渲染一块到临时缓冲，返回平滑后的总音量
    fn render(&mut self, frames: usize) -> f32 {
        self.tmp.prepare(frames);
        let inner = &self.inner;
        let mut mixer = inner.mixer.lock().unwrap();
        let mut master_target = load_f32(&inner.master_vol);
        let mut music_target = load_f32(&inner.music_vol);
        let mut sfx_target = load_f32(&inner.sfx_vol);
        let rate = inner.sample_rate as f32;
        let t = &mut self.tmp;

        // 混音器静音 / 独奏：独奏时另一通道自动静音；总输出静音优先于所有通道
        let music_solo = inner.music_solo.load(Ordering::Relaxed);
        let sfx_solo = inner.sfx_solo.load(Ordering::Relaxed);
        if inner.music_muted.load(Ordering::Relaxed) || (sfx_solo && !music_solo) {
            music_target = 0.0;
        }
        if inner.sfx_muted.load(Ordering::Relaxed) || (music_solo && !sfx_solo) {
            sfx_target = 0.0;
        }
        if inner.master_muted.load(Ordering::Relaxed) {
            master_target = 0.0;
        }

        // 闪避（ducking）：侧链阈值 + 启动/释放/保持 + 侧链源（音效 / 手动 / 两者）
        // 音效侧链使用上一块的音效总线峰值（阈值直接判断），避免读取未完成的当前块
        let dt = frames as f32 / rate.max(1.0);
        let sidechain = DuckSidechain::from_u8(inner.duck_source.load(Ordering::Relaxed));
        let sfx_peak_prev = load_f32(&inner.meter_sfx);
        let auto_want = matches!(sidechain, DuckSidechain::Both | DuckSidechain::Sfx)
            && inner.auto_duck.load(Ordering::Relaxed)
            && sfx_peak_prev > load_f32(&inner.duck_threshold);
        let manual_want = matches!(sidechain, DuckSidechain::Both | DuckSidechain::Manual)
            && inner.manual_duck.load(Ordering::Relaxed);
        let want_duck = auto_want || manual_want;
        let hold_sec = (load_f32(&inner.duck_hold_ms) / 1000.0).max(0.0);
        if want_duck {
            self.duck_hold_left = hold_sec;
        } else {
            self.duck_hold_left = (self.duck_hold_left - dt).max(0.0);
        }
        let ducking = want_duck || self.duck_hold_left > 0.0;
        let duck_target = if ducking {
            load_f32(&inner.duck_gain)
        } else {
            1.0
        };
        let attack = (load_f32(&inner.duck_attack_ms) / 1000.0).max(0.001);
        let release = (load_f32(&inner.duck_release_ms) / 1000.0).max(0.005);
        let tau = if duck_target < mixer.duck_cur { attack } else { release };
        let k = (1.0 - (-dt / tau).exp()).clamp(0.0, 1.0);
        mixer.duck_cur += (duck_target - mixer.duck_cur) * k;
        music_target *= mixer.duck_cur;

        // 总均衡器：按曲目应用（单曲可设覆盖模式旁路总均衡器）
        let eq_active = inner.master_eq_active.load(Ordering::Relaxed);
        let eq_coeffs = inner.master_eq_coeffs.load_full();
        let eq_gain = if eq_active {
            load_f32(&inner.master_eq_gain)
        } else {
            1.0
        };
        let master_eq = if eq_active {
            Some((eq_coeffs.as_ref(), eq_gain))
        } else {
            None
        };

        // 音乐通道
        if let Some(track) = &mixer.music {
            render_track(
                track,
                frames,
                rate,
                &mut t.mus_l,
                &mut t.mus_r,
                master_eq,
            );
        }
        mixer.music_cur += (music_target - mixer.music_cur) * 0.25;

        // 音效通道（含淡出中的旧轨道）；按路由混入音效总线或音乐总线
        for track in mixer.sfx.iter().chain(mixer.dying.iter()) {
            if SfxRoute::from_u8(track.route.load(Ordering::Relaxed)) == SfxRoute::Music {
                render_track(track, frames, rate, &mut t.mus_l, &mut t.mus_r, master_eq);
            } else {
                render_track(track, frames, rate, &mut t.sfx_l, &mut t.sfx_r, master_eq);
            }
        }
        mixer.sfx_cur += (sfx_target - mixer.sfx_cur) * 0.25;
        mixer.master_cur += (master_target - mixer.master_cur) * 0.25;

        // 合并音乐与音效，并统计通道峰值
        let mut peak_music = 0.0f32;
        let mut peak_sfx = 0.0f32;
        for i in 0..frames {
            let ml = t.mus_l[i] * mixer.music_cur;
            let mr = t.mus_r[i] * mixer.music_cur;
            let sl = t.sfx_l[i] * mixer.sfx_cur;
            let sr = t.sfx_r[i] * mixer.sfx_cur;
            peak_music = peak_music.max(ml.abs()).max(mr.abs());
            peak_sfx = peak_sfx.max(sl.abs()).max(sr.abs());
            t.mus_l[i] = ml + sl;
            t.mus_r[i] = mr + sr;
        }
        store_f32(&inner.meter_music, peak_music);
        store_f32(&inner.meter_sfx, peak_sfx);

        // 清理已结束的音乐轨道并发出事件
        if let Some(track) = &mixer.music {
            if track.is_finished() {
                let id = track.id;
                mixer.music = None;
                inner.finished_event.store(id, Ordering::Release);
            }
        }
        // 清理已结束的音效
        mixer.sfx.retain(|t| !t.is_finished());
        mixer.dying.retain(|t| !t.is_finished());

        mixer.master_cur
    }

    /// 混音并写入输出设备格式
    fn fill<T: SizedSample + FromSample<f32>>(&mut self, data: &mut [T], channels: usize) {
        let frames = data.len() / channels.max(1);
        if frames == 0 {
            return;
        }
        let master_cur = self.render(frames);
        let limiter_on = self.inner.limiter_enabled.load(Ordering::Relaxed);
        let threshold = load_f32(&self.inner.limiter_threshold).max(0.01);
        let rate = self.inner.sample_rate.max(1) as f32;
        // 启动/释放时间换算为每样本平滑系数；启动 0ms 表示瞬时压制（保证默认状态不产生削波）
        let att_ms = load_f32(&self.inner.limiter_attack_ms).max(0.0);
        let rel_ms = load_f32(&self.inner.limiter_release_ms).max(1.0);
        let k_att = if att_ms <= 0.05 {
            1.0
        } else {
            (1.0 - (-1.0 / (att_ms / 1000.0 * rate)).exp()).clamp(0.0, 1.0)
        };
        let k_rel = (1.0 - (-1.0 / (rel_ms / 1000.0 * rate)).exp()).clamp(0.0, 1.0);
        let mut lg = self.limit_gain;
        let mut gr_min_gain = 1.0f32;
        let mut peak_l = 0.0f32;
        let mut peak_r = 0.0f32;
        // 削波指示按「限幅之后」的输出判定：限幅器生效时不再点亮削波
        let mut clipped = false;
        let tmp = &self.tmp;
        for i in 0..frames {
            let mut l = tmp.mus_l[i] * master_cur;
            let mut r = tmp.mus_r[i] * master_cur;
            if limiter_on {
                // 峰值限幅：超过阈值时按启动时间压到阈值；低于阈值后按释放时间恢复
                let peak = l.abs().max(r.abs());
                let target_gain = if peak > threshold {
                    threshold / peak
                } else {
                    1.0
                };
                if target_gain < lg {
                    lg += (target_gain - lg) * k_att;
                } else {
                    lg += (target_gain - lg) * k_rel;
                }
                gr_min_gain = gr_min_gain.min(lg);
                l *= lg;
                r *= lg;
            } else {
                lg += (1.0 - lg) * 0.05;
            }
            if l.abs() > 0.999 || r.abs() > 0.999 {
                clipped = true;
            }
            let l = l.clamp(-1.0, 1.0);
            let r = r.clamp(-1.0, 1.0);
            peak_l = peak_l.max(l.abs());
            peak_r = peak_r.max(r.abs());
            let base = i * channels;
            match channels {
                0 => {}
                1 => {
                    data[base] = T::from_sample((l + r) * 0.5);
                }
                _ => {
                    data[base] = T::from_sample(l);
                    data[base + 1] = T::from_sample(r);
                    for c in 2..channels {
                        data[base + c] = T::from_sample(0.0f32);
                    }
                }
            }
        }
        self.limit_gain = lg;
        store_f32(&self.inner.meter_left, peak_l);
        store_f32(&self.inner.meter_right, peak_r);
        let gr_db = if limiter_on && gr_min_gain < 0.9999 && gr_min_gain > 0.0 {
            (-20.0 * gr_min_gain.log10()).max(0.0)
        } else {
            0.0
        };
        store_f32(&self.inner.meter_limiter_gr, gr_db);
        if clipped {
            self.inner.clip_seq.fetch_add(1, Ordering::Relaxed);
        }
    }
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    inner: Arc<EngineInner>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let mut ctx = CallbackCtx::new(inner.clone());
    let channels = config.channels as usize;
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                ctx.fill(data, channels);
            },
            |err| {
                eprintln!("[MusicList] 音频输出流错误：{err}");
            },
            None,
        )
        .map_err(|e| format!("无法创建音频输出流：{e}"))
}

/// 音频引擎（持有 cpal 输出流）
pub struct AudioEngine {
    _stream: cpal::Stream,
    inner: Arc<EngineInner>,
    pub sample_rate: u32,
    pub device_name: String,
    /// 输出通道数
    pub channels: u16,
    /// 输出采样格式（如 F32 / I16）
    pub sample_format: String,
    /// 固定缓冲帧数（设备默认时为 None）
    pub buffer_frames: Option<u32>,
}

impl AudioEngine {
    /// 枚举系统输出设备名称
    pub fn list_devices() -> Vec<String> {
        let host = cpal::default_host();
        let mut names = Vec::new();
        if let Ok(devices) = host.output_devices() {
            for d in devices {
                if let Ok(name) = d.name() {
                    if !name.is_empty() && !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
        }
        names
    }

    /// 打开输出引擎；`device_name` 为 None 时使用系统默认设备
    pub fn new(device_name: Option<&str>) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = match device_name {
            Some(wanted) => {
                let mut found = None;
                if let Ok(devices) = host.output_devices() {
                    for d in devices {
                        if d.name().map(|n| n == wanted).unwrap_or(false) {
                            found = Some(d);
                            break;
                        }
                    }
                }
                found.ok_or_else(|| format!("未找到音频输出设备：{wanted}"))?
            }
            None => host
                .default_output_device()
                .ok_or_else(|| "未找到可用的音频输出设备".to_string())?,
        };
        let device_name = device.name().unwrap_or_else(|_| "未知输出设备".into());
        let supported = device
            .default_output_config()
            .map_err(|e| format!("无法获取输出设备配置：{e}"))?;
        let sample_rate = supported.sample_rate().0;
        let sample_format = supported.sample_format();
        let sample_format_name = format!("{sample_format:?}");
        let config: cpal::StreamConfig = supported.into();
        let channels = config.channels;
        let buffer_frames = match config.buffer_size {
            cpal::BufferSize::Fixed(n) => Some(n),
            cpal::BufferSize::Default => None,
        };
        let inner = Arc::new(EngineInner {
            mixer: Mutex::new(Mixer::new()),
            master_vol: AtomicU32::new(1.0f32.to_bits()),
            music_vol: AtomicU32::new(1.0f32.to_bits()),
            sfx_vol: AtomicU32::new(1.0f32.to_bits()),
            finished_event: AtomicU64::new(0),
            master_eq_coeffs: ArcSwap::from_pointee(EqCoeffs::flat()),
            master_eq_active: AtomicBool::new(false),
            master_eq_gain: AtomicU32::new(1.0f32.to_bits()),
            auto_duck: AtomicBool::new(true),
            manual_duck: AtomicBool::new(false),
            duck_gain: AtomicU32::new(0.4f32.to_bits()),
            music_muted: AtomicBool::new(false),
            sfx_muted: AtomicBool::new(false),
            master_muted: AtomicBool::new(false),
            music_solo: AtomicBool::new(false),
            sfx_solo: AtomicBool::new(false),
            limiter_enabled: AtomicBool::new(true),
            limiter_threshold: AtomicU32::new(db_to_lin(-1.0).to_bits()),
            limiter_attack_ms: AtomicU32::new(0.0f32.to_bits()),
            limiter_release_ms: AtomicU32::new(50.0f32.to_bits()),
            meter_limiter_gr: AtomicU32::new(0.0f32.to_bits()),
            duck_threshold: AtomicU32::new(db_to_lin(-60.0).to_bits()),
            duck_attack_ms: AtomicU32::new(80.0f32.to_bits()),
            duck_release_ms: AtomicU32::new(350.0f32.to_bits()),
            duck_hold_ms: AtomicU32::new(0.0f32.to_bits()),
            duck_source: AtomicU8::new(DuckSidechain::Both.as_u8()),
            meter_left: AtomicU32::new(0),
            meter_right: AtomicU32::new(0),
            meter_music: AtomicU32::new(0),
            meter_sfx: AtomicU32::new(0),
            clip_seq: AtomicU64::new(0),
            sample_rate,
        });
        let stream = match sample_format {
            cpal::SampleFormat::F32 => build_stream::<f32>(&device, &config, inner.clone())?,
            cpal::SampleFormat::I16 => build_stream::<i16>(&device, &config, inner.clone())?,
            cpal::SampleFormat::U16 => build_stream::<u16>(&device, &config, inner.clone())?,
            cpal::SampleFormat::I32 => build_stream::<i32>(&device, &config, inner.clone())?,
            cpal::SampleFormat::F64 => build_stream::<f64>(&device, &config, inner.clone())?,
            other => {
                return Err(format!("不支持的输出采样格式：{other:?}"));
            }
        };
        stream
            .play()
            .map_err(|e| format!("无法启动音频输出：{e}"))?;
        Ok(Self {
            _stream: stream,
            inner,
            sample_rate,
            device_name,
            channels,
            sample_format: sample_format_name,
            buffer_frames,
        })
    }

    /// 读取实时电平表与削波事件计数
    pub fn meter_levels(&self) -> MeterLevels {
        MeterLevels {
            left: load_f32(&self.inner.meter_left),
            right: load_f32(&self.inner.meter_right),
            music: load_f32(&self.inner.meter_music),
            sfx: load_f32(&self.inner.meter_sfx),
            clip_seq: self.inner.clip_seq.load(Ordering::Relaxed),
            limiter_gr: load_f32(&self.inner.meter_limiter_gr),
        }
    }

    pub fn set_master_volume(&self, v: f32) {
        store_f32(&self.inner.master_vol, v.clamp(0.0, 1.5));
    }

    pub fn set_music_volume(&self, v: f32) {
        store_f32(&self.inner.music_vol, v.clamp(0.0, 1.5));
    }

    pub fn set_sfx_volume(&self, v: f32) {
        store_f32(&self.inner.sfx_vol, v.clamp(0.0, 1.5));
    }

    /// 更新总均衡器（10 段 + 前级增益），按曲目应用；单曲覆盖模式会旁路总均衡器
    pub fn set_master_eq(&self, eq: &EqSettings) {
        let active = eq.enabled;
        let coeffs = if active {
            EqCoeffs::design(&eq.bands_db, self.sample_rate)
        } else {
            EqCoeffs::flat()
        };
        self.inner.master_eq_coeffs.store(Arc::new(coeffs));
        self.inner
            .master_eq_active
            .store(active, Ordering::Relaxed);
        let gain = if active {
            db_to_lin(eq.preamp_db.clamp(-24.0, 24.0))
        } else {
            1.0
        };
        store_f32(&self.inner.master_eq_gain, gain);
    }

    /// 设置音效播放时自动压低音乐音量的开关与幅度（amount 为降低比例 0..1）
    pub fn set_auto_duck(&self, enabled: bool, amount: f32) {
        self.inner.auto_duck.store(enabled, Ordering::Relaxed);
        let gain = (1.0 - amount.clamp(0.0, 1.0)).clamp(0.0, 1.0);
        store_f32(&self.inner.duck_gain, gain);
    }

    /// 设置自动音量压制（限幅器）：threshold_db 为触发阈值（dB）
    pub fn set_limiter(&self, enabled: bool, threshold_db: f32) {
        self.inner.limiter_enabled.store(enabled, Ordering::Relaxed);
        let threshold = db_to_lin(threshold_db.clamp(-24.0, 0.0));
        store_f32(&self.inner.limiter_threshold, threshold);
    }

    /// 设置限幅器启动/释放时间（ms；启动 0 表示瞬时压制）
    pub fn set_limiter_shape(&self, attack_ms: f32, release_ms: f32) {
        store_f32(&self.inner.limiter_attack_ms, attack_ms.clamp(0.0, 200.0));
        store_f32(&self.inner.limiter_release_ms, release_ms.clamp(1.0, 3000.0));
    }

    /// 设置闪避形状参数：侧链阈值（dB）、启动/释放/保持（ms）与侧链源
    pub fn set_duck_shape(
        &self,
        threshold_db: f32,
        attack_ms: f32,
        release_ms: f32,
        hold_ms: f32,
        source: DuckSidechain,
    ) {
        store_f32(
            &self.inner.duck_threshold,
            db_to_lin(threshold_db.clamp(-96.0, 0.0)),
        );
        store_f32(&self.inner.duck_attack_ms, attack_ms.clamp(1.0, 2000.0));
        store_f32(&self.inner.duck_release_ms, release_ms.clamp(5.0, 5000.0));
        store_f32(&self.inner.duck_hold_ms, hold_ms.clamp(0.0, 5000.0));
        self.inner
            .duck_source
            .store(source.as_u8(), Ordering::Relaxed);
    }

    /// 设置手动闪避（独立于音效触发的闪避，使用相同的闪避幅度）
    pub fn set_manual_duck(&self, active: bool) {
        self.inner.manual_duck.store(active, Ordering::Relaxed);
    }

    /// 设置混音器静音与独奏状态（音乐 / 音效 / 总输出）
    pub fn set_mixer_state(
        &self,
        music_muted: bool,
        sfx_muted: bool,
        master_muted: bool,
        music_solo: bool,
        sfx_solo: bool,
    ) {
        self.inner.music_muted.store(music_muted, Ordering::Relaxed);
        self.inner.sfx_muted.store(sfx_muted, Ordering::Relaxed);
        self.inner.master_muted.store(master_muted, Ordering::Relaxed);
        self.inner.music_solo.store(music_solo, Ordering::Relaxed);
        self.inner.sfx_solo.store(sfx_solo, Ordering::Relaxed);
    }

    /// 开始播放音乐（替换当前音乐通道，旧曲目短暂淡出）
    pub fn play_music(&self, item: &TrackItem) -> Result<(), String> {
        self.play_music_fade(item, None)
    }

    /// 开始播放音乐并覆盖淡入时长（交叉淡化用；None 表示用曲目自身设置）
    pub fn play_music_fade(&self, item: &TrackItem, fade_in_sec: Option<f32>) -> Result<(), String> {
        let mut item = item.clone();
        if let Some(f) = fade_in_sec {
            item.fade_in = f.max(0.0) as f64;
        }
        let rt = TrackRuntime::start(&item, self.sample_rate)?;
        let mut mixer = self.inner.mixer.lock().unwrap();
        if let Some(old) = mixer.music.take() {
            if let Some(f) = fade_in_sec {
                // 交叉淡化：旧轨按同样时长线性淡出
                old.fadeout_sec.store(f.max(0.0).to_bits(), Ordering::Relaxed);
            }
            old.stop_fade.store(true, Ordering::Relaxed);
            mixer.dying.push(old);
        }
        mixer.music = Some(rt);
        Ok(())
    }

    pub fn stop_music(&self) {
        let mut mixer = self.inner.mixer.lock().unwrap();
        if let Some(old) = mixer.music.take() {
            old.stop_fade.store(true, Ordering::Relaxed);
            mixer.dying.push(old);
        }
    }

    pub fn set_music_paused(&self, paused: bool) {
        let mixer = self.inner.mixer.lock().unwrap();
        if let Some(t) = &mixer.music {
            t.set_paused(paused);
        }
    }

    pub fn seek_music(&self, abs_sec: f64) {
        let mixer = self.inner.mixer.lock().unwrap();
        if let Some(t) = &mixer.music {
            t.seek(abs_sec);
        }
    }

    /// 实时更新当前音乐的属性（音量、EQ、淡入淡出、循环）
    pub fn update_music_params(&self, item: &TrackItem) {
        let mixer = self.inner.mixer.lock().unwrap();
        if let Some(t) = &mixer.music {
            if t.id == item.id {
                t.update_params(item);
            }
        }
    }

    pub fn music_status(&self) -> Option<MusicStatus> {
        let mixer = self.inner.mixer.lock().unwrap();
        let t = mixer.music.as_ref()?;
        Some(MusicStatus {
            pos_sec: t.position_sec(),
            duration_sec: t.duration_sec,
        })
    }

    /// 取出并清除"音乐自然播放结束"事件
    pub fn take_finished_event(&self) -> Option<u64> {
        let id = self.inner.finished_event.swap(0, Ordering::AcqRel);
        if id == 0 {
            None
        } else {
            Some(id)
        }
    }

    /// 启动音效（供 cue 触发模式使用）
    ///
    /// - `force_loop`：是否强制循环（忽略音效条目自身的循环开关）
    /// - `restart`：正在播放同一音效时是否先淡出再从头重启；false 时忽略本次触发
    ///
    /// 返回 Ok(true) 表示已开始新的播放，Ok(false) 表示因已在播放而忽略。
    pub fn start_sfx(
        &self,
        item: &TrackItem,
        force_loop: bool,
        restart: bool,
    ) -> Result<bool, String> {
        {
            let mut mixer = self.inner.mixer.lock().unwrap();
            if let Some(pos) = mixer
                .sfx
                .iter()
                .position(|t| t.id == item.id && !t.is_finished())
            {
                if !restart {
                    return Ok(false);
                }
                let old = mixer.sfx.remove(pos);
                old.stop_fade.store(true, Ordering::Relaxed);
                mixer.dying.push(old);
            }
        }
        // 打开文件/启动解码线程在锁外完成，避免阻塞音频回调
        let rt = TrackRuntime::start(item, self.sample_rate)?;
        rt.loop_track.store(force_loop, Ordering::Relaxed);
        rt.route
            .store(item.sfx_route.as_u8(), Ordering::Relaxed);
        let mut mixer = self.inner.mixer.lock().unwrap();
        const MAX_SFX: usize = 24;
        if mixer.sfx.len() >= MAX_SFX {
            return Err("同时播放的音效数量已达上限".into());
        }
        mixer.sfx.push(rt);
        Ok(true)
    }

    /// 淡出停止除 `keep_id` 外的所有正在播放的音效
    pub fn stop_other_sfx(&self, keep_id: u64) {
        let mut mixer = self.inner.mixer.lock().unwrap();
        let mut i = 0;
        while i < mixer.sfx.len() {
            if mixer.sfx[i].id != keep_id {
                let t = mixer.sfx.remove(i);
                t.stop_fade.store(true, Ordering::Relaxed);
                mixer.dying.push(t);
            } else {
                i += 1;
            }
        }
    }

    /// 实时契约：当前所有正在播放或淡出中的音效状态（含进度、剩余时间、循环/淡出标记）
    pub fn sfx_status(&self) -> Vec<SfxStatus> {
        let mixer = self.inner.mixer.lock().unwrap();
        let mut out = Vec::with_capacity(mixer.sfx.len() + mixer.dying.len());
        for t in mixer.sfx.iter() {
            if t.is_finished() {
                continue;
            }
            let pos = t.position_sec();
            out.push(SfxStatus {
                id: t.id,
                progress: t.progress(),
                remaining_sec: (t.duration_sec - pos).max(0.0),
                looping: t.loop_track.load(Ordering::Relaxed)
                    || t.repeat_count.load(Ordering::Relaxed) > 1,
                fading: false,
            });
        }
        for t in mixer.dying.iter() {
            if t.is_finished() || !t.stop_fade.load(Ordering::Relaxed) {
                continue;
            }
            let pos = t.position_sec();
            out.push(SfxStatus {
                id: t.id,
                progress: t.progress(),
                remaining_sec: (t.duration_sec - pos).max(0.0),
                looping: false,
                fading: true,
            });
        }
        out
    }

    pub fn stop_sfx(&self, id: u64) {
        let mut mixer = self.inner.mixer.lock().unwrap();
        while let Some(pos) = mixer.sfx.iter().position(|t| t.id == id) {
            let t = mixer.sfx.remove(pos);
            t.stop_fade.store(true, Ordering::Relaxed);
            mixer.dying.push(t);
        }
    }

    pub fn stop_all_sfx(&self) {
        let mut mixer = self.inner.mixer.lock().unwrap();
        let drained: Vec<TrackRuntime> = std::mem::take(&mut mixer.sfx);
        for t in drained {
            t.stop_fade.store(true, Ordering::Relaxed);
            mixer.dying.push(t);
        }
    }

    pub fn update_sfx_params(&self, item: &TrackItem) {
        let mixer = self.inner.mixer.lock().unwrap();
        for t in mixer.sfx.iter() {
            if t.id == item.id {
                t.update_params(item);
            }
        }
    }

    pub fn is_sfx_playing(&self, id: u64) -> bool {
        let mixer = self.inner.mixer.lock().unwrap();
        mixer.sfx.iter().any(|t| t.id == id && !t.is_finished())
    }
}
