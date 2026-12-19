//! 音轨运行时：解码线程 + 实时 DSP 参数 + 音频回调共享状态

use crate::audio::decode::{to_stereo, TrackDecoder};
use crate::audio::eq::{EqCoeffs, EqState};
use crate::audio::resample::StereoResampler;
use crate::model::{TrackEqMode, TrackItem};
use arc_swap::ArcSwap;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub fn db_to_lin(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// 实时 DSP 参数：UI 线程通过 ArcSwap 更新，音频回调无锁读取
#[derive(Clone, Debug)]
pub struct TrackParams {
    /// 线性增益（单曲增益 + 均衡器前级）
    pub gain: f32,
    pub eq_enabled: bool,
    pub eq: EqCoeffs,
    /// 覆盖模式：本曲均衡器替代总均衡器（旁路总均衡器）
    pub eq_override: bool,
    pub fade_in_sec: f32,
    pub fade_out_sec: f32,
    /// 绝对曲目时间结束点（None 表示使用总时长 / 文件结尾）
    pub end_sec: Option<f64>,
    pub start_sec: f64,
    /// 曲目总时长（秒），未知为 0
    pub duration_sec: f64,
}

impl TrackParams {
    pub fn from_item(item: &TrackItem, duration_sec: f64, sample_rate: u32) -> Self {
        let preamp = if item.eq.enabled {
            item.eq.preamp_db.clamp(-24.0, 24.0)
        } else {
            0.0
        };
        let gain = db_to_lin(item.gain_db.clamp(-48.0, 24.0) + preamp);
        let eq = if item.eq.enabled {
            EqCoeffs::design(&item.eq.bands_db, sample_rate)
        } else {
            EqCoeffs::flat()
        };
        Self {
            gain,
            eq_enabled: item.eq.enabled,
            eq,
            eq_override: item.eq_mode == TrackEqMode::Override,
            fade_in_sec: item.fade_in.max(0.0) as f32,
            fade_out_sec: item.fade_out.max(0.0) as f32,
            end_sec: item.end_time,
            start_sec: item.start_time.max(0.0),
            duration_sec,
        }
    }
}

pub enum TrackCmd {
    SeekTo(f64),
}

/// 解码线程与音频回调共享的缓冲与播放状态（Mutex 保护，临界区都很短）
pub struct TrackIo {
    /// 立体声交织输出样本（输出采样率）
    pub buf: VecDeque<f32>,
    /// 已消费输出帧数（相对起始点）
    pub pos: u64,
    pub pending_pos: Option<u64>,
    pub reset_dsp: bool,
    /// 解码线程已到结尾/结束点
    pub eof: bool,
    /// 回调判定播放完毕
    pub finished: bool,
    pub eq_state: EqState,
    /// 总均衡器滤波状态（按曲目应用；覆盖模式下旁路）
    pub master_eq_state: EqState,
    /// 总均衡器前级增益平滑值
    pub master_gain_cur: f32,
    /// 平滑后的增益
    pub cur_gain: f32,
    /// 暂停平滑包络
    pub pause_env: f32,
    /// 停止淡出进度（帧）与总帧数；>0 时用线性包络而非快速指数平滑
    pub fadeout_pos: u64,
    pub fadeout_total: u64,
}

pub struct TrackRuntime {
    pub id: u64,
    pub params: Arc<ArcSwap<TrackParams>>,
    pub loop_track: Arc<AtomicBool>,
    /// 重复播放次数（1 表示播放一遍；loop_track 开启时无限循环）
    pub repeat_count: Arc<AtomicU32>,
    /// 输出路由（0 = 音效通道，1 = 音乐通道；仅音效使用）
    pub route: AtomicU8,
    pub paused: Arc<AtomicBool>,
    pub stop_fade: Arc<AtomicBool>,
    /// 停止淡出时长（秒，f32 bits）；0 表示使用快速指数淡出
    pub fadeout_sec: Arc<AtomicU32>,
    pub io: Arc<Mutex<TrackIo>>,
    pub finished: Arc<AtomicBool>,
    /// 绝对曲目帧位置（输出采样率），用于进度显示
    pub pos_frames: Arc<AtomicU64>,
    pub out_rate: u32,
    pub duration_sec: f64,
    pub start_sec: f64,
    /// 播放区间长度（秒），未知为 0
    pub play_len_sec: f64,
    cmd_tx: Sender<TrackCmd>,
}

impl TrackRuntime {
    pub fn start(item: &TrackItem, out_rate: u32) -> Result<Self, String> {
        let dec = TrackDecoder::open(&item.path)?;
        let duration = dec
            .duration
            .or(item.duration)
            .filter(|d| *d > 0.0)
            .unwrap_or(0.0);
        let start_sec = if duration > 0.0 {
            item.start_time.max(0.0).min((duration - 0.02).max(0.0))
        } else {
            item.start_time.max(0.0)
        };
        let end_sec = match item.end_time {
            Some(e) if e > start_sec + 0.01 => Some(if duration > 0.0 { e.min(duration) } else { e }),
            Some(_) => None,
            None => None,
        };
        let play_len_sec = match end_sec {
            Some(e) => (e - start_sec).max(0.0),
            None => (duration - start_sec).max(0.0),
        };
        let params = TrackParams::from_item(item, duration, out_rate);
        let (tx, rx) = channel();
        let io = Arc::new(Mutex::new(TrackIo {
            buf: VecDeque::with_capacity(out_rate as usize),
            pos: 0,
            pending_pos: None,
            reset_dsp: true,
            eof: false,
            finished: false,
            eq_state: EqState::default(),
            master_eq_state: EqState::default(),
            master_gain_cur: 1.0,
            cur_gain: 0.0,
            pause_env: 1.0,
            fadeout_pos: 0,
            fadeout_total: 0,
        }));
        let loop_track = Arc::new(AtomicBool::new(item.loop_track));
        let repeat_count = Arc::new(AtomicU32::new(item.repeat_count.max(1)));
        let shared = TrackShared {
            io: io.clone(),
            loop_track: loop_track.clone(),
            repeat_count: repeat_count.clone(),
            start_sec,
            end_sec,
            path: item.path.clone(),
            out_rate,
        };
        std::thread::Builder::new()
            .name(format!("track-decoder-{}", item.id))
            .spawn(move || {
                decoder_thread(dec, rx, shared);
            })
            .map_err(|e| format!("无法启动解码线程：{e}"))?;

        Ok(Self {
            id: item.id,
            params: Arc::new(ArcSwap::from_pointee(params)),
            loop_track,
            repeat_count,
            route: AtomicU8::new(item.sfx_route.as_u8()),
            paused: Arc::new(AtomicBool::new(false)),
            stop_fade: Arc::new(AtomicBool::new(false)),
            fadeout_sec: Arc::new(AtomicU32::new(0u32)),
            io,
            finished: Arc::new(AtomicBool::new(false)),
            pos_frames: Arc::new(AtomicU64::new((start_sec * out_rate as f64) as u64)),
            out_rate,
            duration_sec: duration,
            start_sec,
            play_len_sec,
            cmd_tx: tx,
        })
    }

    /// 实时更新属性（音量、均衡器、淡入淡出、循环、重复次数）
    pub fn update_params(&self, item: &TrackItem) {
        let p = TrackParams::from_item(item, self.duration_sec, self.out_rate);
        self.params.store(Arc::new(p));
        self.loop_track.store(item.loop_track, Ordering::Relaxed);
        self.repeat_count
            .store(item.repeat_count.max(1), Ordering::Relaxed);
        self.route
            .store(item.sfx_route.as_u8(), Ordering::Relaxed);
    }

    pub fn seek(&self, abs_sec: f64) {
        // 跳转目标限制在有效播放区间内并留出少量余量，避免跳到末尾立即触发结束
        let end = if self.play_len_sec > 0.0 {
            self.start_sec + self.play_len_sec
        } else {
            self.duration_sec
        };
        let target = if end > self.start_sec + 0.06 {
            abs_sec.clamp(self.start_sec, end - 0.05)
        } else {
            abs_sec.max(self.start_sec)
        };
        let _ = self.cmd_tx.send(TrackCmd::SeekTo(target));
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    pub fn is_finished(&self) -> bool {
        self.finished.load(Ordering::Relaxed)
    }

    /// 当前播放进度（绝对曲目秒数）
    pub fn position_sec(&self) -> f64 {
        self.pos_frames.load(Ordering::Relaxed) as f64 / self.out_rate as f64
    }

    /// 播放区间进度 0..1
    pub fn progress(&self) -> f32 {
        if self.play_len_sec <= 0.0 {
            return 0.0;
        }
        ((self.position_sec() - self.start_sec) / self.play_len_sec).clamp(0.0, 1.0) as f32
    }
}

struct TrackShared {
    io: Arc<Mutex<TrackIo>>,
    loop_track: Arc<AtomicBool>,
    repeat_count: Arc<AtomicU32>,
    start_sec: f64,
    end_sec: Option<f64>,
    path: PathBuf,
    out_rate: u32,
}

/// 重新定位解码器；失败时尝试重新打开文件
fn do_seek(dec: &mut TrackDecoder, path: &Path, sec: f64) -> bool {
    if dec.seek(sec).is_ok() {
        return true;
    }
    if let Ok(mut fresh) = TrackDecoder::open(path) {
        if sec <= 0.001 || fresh.seek(sec).is_ok() {
            *dec = fresh;
            return true;
        }
    }
    false
}

fn decoder_thread(mut dec: TrackDecoder, rx: Receiver<TrackCmd>, sh: TrackShared) {
    let out_rate = sh.out_rate;
    let start_sec = sh.start_sec;
    let max_frames: Option<u64> =
        sh.end_sec
            .map(|e| (((e - start_sec).max(0.0)) * out_rate as f64) as u64);
    let max_buf_samples = (out_rate as usize).max(8000); // 约 0.5 秒立体声缓冲上限
    let mut resampler = StereoResampler::new(dec.sample_rate, out_rate);
    if start_sec > 0.005 {
        let _ = do_seek(&mut dec, &sh.path, start_sec);
        resampler.reset();
    }
    let mut produced: u64 = 0;
    let mut eof = false;
    let mut reached_end = false;
    let mut rounds_done: u32 = 0;
    let mut stereo_in: Vec<[f32; 2]> = Vec::new();
    let mut out_tmp: Vec<f32> = Vec::new();

    loop {
        // 处理控制命令
        loop {
            match rx.try_recv() {
                Err(TryRecvError::Disconnected) => return,
                Ok(TrackCmd::SeekTo(abs)) => {
                    let mut target = abs.max(start_sec);
                    if let Some(e) = sh.end_sec {
                        target = target.min((e - 0.02).max(start_sec));
                    }
                    if do_seek(&mut dec, &sh.path, target) {
                        resampler.reset();
                        produced = ((target - start_sec) * out_rate as f64) as u64;
                        eof = false;
                        reached_end = false;
                        rounds_done = 0;
                        let mut g = sh.io.lock().unwrap();
                        g.buf.clear();
                        g.pending_pos = Some(produced);
                        g.reset_dsp = true;
                        g.eof = false;
                    }
                }
                Err(TryRecvError::Empty) => break,
            }
        }

        // 到达结尾/结束点：循环或按重复次数回绕
        if eof || reached_end {
            let looping = sh.loop_track.load(Ordering::Relaxed);
            let repeat = sh.repeat_count.load(Ordering::Relaxed).max(1);
            if looping || rounds_done + 1 < repeat {
                // 等待缓冲中剩余数据基本播完再回绕，避免提前清空造成跳音
                let mut aborted = false;
                loop {
                    match rx.try_recv() {
                        Err(TryRecvError::Disconnected) => return,
                        Ok(TrackCmd::SeekTo(abs)) => {
                            let mut target = abs.max(start_sec);
                            if let Some(e) = sh.end_sec {
                                target = target.min((e - 0.02).max(start_sec));
                            }
                            if do_seek(&mut dec, &sh.path, target) {
                                resampler.reset();
                                produced = ((target - start_sec) * out_rate as f64) as u64;
                                eof = false;
                                reached_end = false;
                                rounds_done = 0;
                                let mut g = sh.io.lock().unwrap();
                                g.buf.clear();
                                g.pending_pos = Some(produced);
                                g.reset_dsp = true;
                                g.eof = false;
                            }
                            aborted = true;
                            break;
                        }
                        Err(TryRecvError::Empty) => {}
                    }
                    let buf_len = sh.io.lock().unwrap().buf.len();
                    if buf_len <= 2048 {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(4));
                }
                if aborted {
                    continue;
                }
                if do_seek(&mut dec, &sh.path, start_sec) {
                    resampler.reset();
                    produced = 0;
                    eof = false;
                    reached_end = false;
                    if !looping {
                        rounds_done += 1;
                    }
                    let mut g = sh.io.lock().unwrap();
                    g.buf.clear();
                    g.pending_pos = Some(0);
                    g.reset_dsp = true;
                    g.eof = false;
                    continue;
                }
            }
            // 到达结尾且不循环/不重复时不要退出解码线程：
            // 暂停状态下 seek 到结尾附近，音频回调因暂停不会标记 finished，
            // 若线程退出则 rx 断开，后续所有 seek 命令都会失效（进度被锁死在结尾）。
            // 这里保持线程存活，阻塞等待新的 SeekTo 命令（外部停止时 rx 断开自动退出）。
            sh.io.lock().unwrap().eof = true;
            match rx.recv() {
                Err(std::sync::mpsc::RecvError) => return,
                Ok(TrackCmd::SeekTo(abs)) => {
                    let mut target = abs.max(start_sec);
                    if let Some(e) = sh.end_sec {
                        target = target.min((e - 0.02).max(start_sec));
                    }
                    if do_seek(&mut dec, &sh.path, target) {
                        resampler.reset();
                        produced = ((target - start_sec) * out_rate as f64) as u64;
                        eof = false;
                        reached_end = false;
                        rounds_done = 0;
                        let mut g = sh.io.lock().unwrap();
                        g.buf.clear();
                        g.pending_pos = Some(produced);
                        g.reset_dsp = true;
                        g.eof = false;
                    } else {
                        // seek 失败：留在结尾状态继续等待
                        continue;
                    }
                }
            }
        }

        // 缓冲足够时等待
        let buf_len = sh.io.lock().unwrap().buf.len();
        if buf_len >= max_buf_samples {
            std::thread::sleep(Duration::from_millis(4));
            continue;
        }

        match dec.next_chunk() {
            Ok(None) => {
                eof = true;
            }
            Ok(Some(chunk)) => {
                to_stereo(&chunk.samples, chunk.channels, &mut stereo_in);
                out_tmp.clear();
                resampler.process(&stereo_in, &mut out_tmp);
                let mut frames = out_tmp.len() / 2;
                if let Some(maxf) = max_frames {
                    let remain = maxf.saturating_sub(produced) as usize;
                    if frames > remain {
                        frames = remain;
                        out_tmp.truncate(frames * 2);
                    }
                }
                if frames > 0 {
                    {
                        let mut g = sh.io.lock().unwrap();
                        g.buf.extend(out_tmp.iter().copied());
                    }
                    produced += frames as u64;
                }
                if let Some(maxf) = max_frames {
                    if produced >= maxf {
                        reached_end = true;
                    }
                }
            }
            Err(_) => {
                eof = true;
            }
        }
    }
}

/// 音频回调中渲染一条轨道（把样本累加到 out_l / out_r，长度为 frames）
pub fn render_track(
    rt: &TrackRuntime,
    frames: usize,
    rate: f32,
    out_l: &mut [f32],
    out_r: &mut [f32],
    master_eq: Option<(&EqCoeffs, f32)>,
) {
    let params = rt.params.load_full();
    let mut io = rt.io.lock().unwrap();

    if io.reset_dsp {
        io.pos = io.pending_pos.take().unwrap_or(0);
        io.eq_state.reset();
        io.master_eq_state.reset();
        io.master_gain_cur = 1.0;
        io.cur_gain = 0.0;
        io.pause_env = if rt.paused.load(Ordering::Relaxed) { 0.0 } else { 1.0 };
        io.fadeout_pos = 0;
        io.fadeout_total = ((rt.fadeout_sec.load(Ordering::Relaxed) as f32) * rate as f32) as u64;
        io.reset_dsp = false;
    }

    let paused = rt.paused.load(Ordering::Relaxed);
    let stop_fade = rt.stop_fade.load(Ordering::Relaxed);
    // 交叉淡化：stop_fade 置位时（可能发生在 reset_dsp 之后）初始化线性淡出帧数
    if stop_fade && io.fadeout_total == 0 {
        let sec = f32::from_bits(rt.fadeout_sec.load(Ordering::Relaxed)).max(0.0);
        if sec > 0.0 {
            io.fadeout_total = (sec as f64 * rate as f64) as u64;
            io.fadeout_pos = 0;
        }
    }
    // 解码线程始终以 rt.start_sec 为基准（io.pos 从该点开始计数）；
    // 实时修改起始段后，用 params.start_sec 计算淡入起点，结束点仍按绝对时间换算。
    let base_start = rt.start_sec;
    let fade_in_start_rel = ((params.start_sec - base_start).max(0.0) * rate as f64) as u64;
    let fade_in_frames = (params.fade_in_sec.max(0.0) as f64 * rate as f64) as u64;
    let end_rel_frames: Option<u64> = params
        .end_sec
        .or(if params.duration_sec > 0.0 {
            Some(params.duration_sec)
        } else {
            None
        })
        .map(|e| (((e - base_start).max(0.0)) * rate as f64) as u64);
    let fade_out_frames = (params.fade_out_sec.max(0.0) as f64 * rate as f64) as u64;
    let gain_target = if stop_fade { 0.0 } else { params.gain };
    let mut finished = false;

    for i in 0..frames {
        // 暂停平滑（停止淡出时忽略暂停）
        let pt = if paused && !stop_fade { 0.0 } else { 1.0 };
        io.pause_env += (pt - io.pause_env) * 0.004;
        if paused && !stop_fade && io.pause_env < 0.0005 {
            break;
        }
        if io.buf.len() < 2 {
            if io.eof && !paused {
                io.finished = true;
                finished = true;
            }
            break;
        }
        let l = io.buf.pop_front().unwrap();
        let r = io.buf.pop_front().unwrap();
        io.pos += 1;

        let (l, r) = if params.eq_enabled {
            io.eq_state.process_stereo(&params.eq, l, r)
        } else {
            (l, r)
        };
        // 主均衡器：默认与单曲均衡器叠加；单曲设为覆盖模式时旁路主均衡器
        let (l, r) = match master_eq {
            Some((mcoeffs, mgain)) if !params.eq_override => {
                let (l, r) = io.master_eq_state.process_stereo(mcoeffs, l, r);
                io.master_gain_cur += (mgain - io.master_gain_cur) * 0.05;
                (l * io.master_gain_cur, r * io.master_gain_cur)
            }
            _ => (l, r),
        };

        // 淡入淡出包络
        let mut env = 1.0f32;
        if fade_in_frames > 0
            && io.pos >= fade_in_start_rel
            && io.pos < fade_in_start_rel + fade_in_frames
        {
            env *= (io.pos - fade_in_start_rel) as f32 / fade_in_frames as f32;
        }
        if fade_out_frames > 0 {
            if let Some(end_f) = end_rel_frames {
                if io.pos + fade_out_frames > end_f {
                    let remain = end_f.saturating_sub(io.pos) as f32;
                    env *= (remain / fade_out_frames as f32).clamp(0.0, 1.0);
                }
            }
        }

        // 增益平滑，避免参数突变产生爆音
        let mut fade_mult = 1.0f32;
        if stop_fade && io.fadeout_total > 0 {
            // 交叉淡化：按设定时长线性淡出（每帧独立计算，不依赖 cur_gain 收敛）
            fade_mult = (1.0 - io.fadeout_pos as f32 / io.fadeout_total as f32).clamp(0.0, 1.0);
            io.fadeout_pos += 1;
        } else {
            io.cur_gain += (gain_target - io.cur_gain) * 0.01;
        }
        let g = io.cur_gain * env * io.pause_env * fade_mult;
        out_l[i] += l * g;
        out_r[i] += r * g;

        let fade_done = io.fadeout_total > 0 && io.fadeout_pos >= io.fadeout_total;
        if stop_fade && (fade_done || (io.fadeout_total == 0 && io.cur_gain.abs() < 0.0008)) {
            io.finished = true;
            finished = true;
            break;
        }
    }

    let abs_frames = (base_start * rate as f64) as u64 + io.pos;
    rt.pos_frames.store(abs_frames, Ordering::Relaxed);
    if finished {
        rt.finished.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const RATE: u32 = 48000;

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

    fn temp_wav(name: &str, freq: f32, seconds: f32, rate: u32) -> PathBuf {
        let dir = std::env::temp_dir().join("musiclist-track-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        write_wav(&path, freq, seconds, rate);
        path
    }

    fn make_item(path: PathBuf) -> TrackItem {
        TrackItem::new(1, path)
    }

    /// 模拟音频回调渲染，返回实际产生的左右声道样本（结束或超时即停止）
    fn render(rt: &TrackRuntime, secs: f32) -> (Vec<f32>, Vec<f32>) {
        let block = 512usize;
        let total = (secs * RATE as f32) as usize;
        let mut l = Vec::with_capacity(total);
        let mut r = Vec::with_capacity(total);
        let mut idle = 0;
        while l.len() < total && !rt.is_finished() && idle < 800 {
            let n = block.min(total - l.len());
            let mut bl = vec![0.0; n];
            let mut br = vec![0.0; n];
            let pos_before = rt.position_sec();
            render_track(rt, n, RATE as f32, &mut bl, &mut br, None);
            let consumed = ((rt.position_sec() - pos_before) * RATE as f64).round() as usize;
            if consumed > 0 {
                let take = consumed.min(n);
                l.extend_from_slice(&bl[..take]);
                r.extend_from_slice(&br[..take]);
                idle = 0;
            } else if rt.is_finished() {
                break;
            } else {
                idle += 1;
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        (l, r)
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    #[test]
    fn plays_wav_to_end() {
        let path = temp_wav("tone_1s.wav", 440.0, 1.0, RATE);
        let item = make_item(path);
        let rt = TrackRuntime::start(&item, RATE).unwrap();
        let (l, _r) = render(&rt, 1.4);
        assert!(rt.is_finished(), "1 秒音频应在渲染 1.4 秒内结束");
        let frames = l.len();
        assert!(
            frames > (RATE as usize * 95 / 100) && frames <= RATE as usize,
            "有效帧数 = {frames}"
        );
        // 中间段峰值应接近 0.5（输入幅度 0.5，0 dB 增益）
        let mid = &l[RATE as usize / 4..RATE as usize / 2];
        let p = peak(mid);
        assert!((p - 0.5).abs() < 0.03, "峰值 = {p}");
    }

    #[test]
    fn applies_gain_db() {
        let path = temp_wav("tone_gain.wav", 440.0, 1.0, RATE);
        let mut item = make_item(path);
        item.gain_db = -6.0;
        let rt = TrackRuntime::start(&item, RATE).unwrap();
        let (l, _) = render(&rt, 0.7);
        let mid = &l[RATE as usize / 4..RATE as usize / 2];
        let p = peak(mid);
        // -6 dB ≈ 0.501 倍 → 0.5 * 0.501 ≈ 0.25
        assert!((p - 0.25).abs() < 0.03, "峰值 = {p}");
    }

    #[test]
    fn trims_start_and_end() {
        let path = temp_wav("tone_trim.wav", 440.0, 2.0, RATE);
        let mut item = make_item(path);
        item.start_time = 1.0;
        item.end_time = Some(1.5);
        let rt = TrackRuntime::start(&item, RATE).unwrap();
        let (l, _) = render(&rt, 1.0);
        assert!(rt.is_finished());
        let frames = l.len();
        let expected = RATE as usize / 2; // 0.5 秒
        assert!(
            frames > expected * 95 / 100 && frames <= expected + 200,
            "截取后帧数 = {frames}，期望 ≈ {expected}"
        );
        let pos = rt.position_sec();
        assert!((pos - 1.5).abs() < 0.02, "结束位置 = {pos}");
    }

    #[test]
    fn fade_out_reaches_silence() {
        let path = temp_wav("tone_fade.wav", 440.0, 1.0, RATE);
        let mut item = make_item(path);
        item.fade_out = 0.4;
        let rt = TrackRuntime::start(&item, RATE).unwrap();
        let (l, _) = render(&rt, 1.3);
        assert!(rt.is_finished());
        let mid = peak(&l[RATE as usize / 5..RATE as usize * 2 / 5]);
        let tail_start = l.len().saturating_sub(RATE as usize / 20);
        let tail = peak(&l[tail_start..]);
        assert!(mid > 0.4, "中段峰值 = {mid}");
        assert!(tail < mid * 0.25, "尾部峰值 = {tail}，中段 = {mid}");
    }

    #[test]
    fn loop_wraps_around() {
        let path = temp_wav("tone_loop.wav", 440.0, 0.4, RATE);
        let mut item = make_item(path);
        item.loop_track = true;
        let rt = TrackRuntime::start(&item, RATE).unwrap();
        let (l, _) = render(&rt, 1.0);
        assert!(!rt.is_finished(), "循环播放不应结束");
        // 超过原始曲目长度的部分仍应有声音
        let frames = l.len();
        assert!(frames > (RATE as usize * 8 / 10), "渲染帧数 = {frames}");
        let later = peak(&l[RATE as usize * 6 / 10..]);
        assert!(later > 0.2, "循环后峰值 = {later}");
        // 位置在 0..0.4 之间回绕
        let pos = rt.position_sec();
        assert!(pos >= 0.0 && pos <= 0.42, "位置 = {pos}");
    }

    #[test]
    fn repeat_count_replays() {
        let path = temp_wav("tone_repeat.wav", 440.0, 0.4, RATE);
        let mut item = make_item(path);
        item.repeat_count = 3;
        let rt = TrackRuntime::start(&item, RATE).unwrap();
        let (l, _) = render(&rt, 2.0);
        assert!(rt.is_finished(), "重复 3 次后应结束");
        let frames = l.len();
        let expected = RATE as usize * 12 / 10; // 3 × 0.4s = 1.2s
        assert!(
            frames > expected * 92 / 100 && frames <= expected + 2000,
            "重复后帧数 = {frames}，期望 ≈ {expected}"
        );
    }

    #[test]
    fn seek_moves_position() {
        let path = temp_wav("tone_seek.wav", 440.0, 2.0, RATE);
        let item = make_item(path);
        let rt = TrackRuntime::start(&item, RATE).unwrap();
        let (_l, _r) = render(&rt, 0.2);
        assert!(rt.position_sec() < 0.35, "初始位置 = {}", rt.position_sec());
        rt.seek(1.0);
        // 等待解码线程完成 seek 并填充新数据
        std::thread::sleep(Duration::from_millis(120));
        let (l2, _) = render(&rt, 0.3);
        assert!(!l2.is_empty());
        let pos = rt.position_sec();
        assert!(pos > 1.05 && pos < 1.6, "seek 后位置 = {pos}");
    }

    /// 暂停状态下 seek 到结尾后再 seek 回中间，位置应能恢复（解码线程不能提前退出）
    #[test]
    fn seek_back_from_end_while_paused() {
        let path = temp_wav("tone_seek_end.wav", 440.0, 2.0, RATE);
        let item = make_item(path);
        let rt = TrackRuntime::start(&item, RATE).unwrap();
        let (_l, _r) = render(&rt, 0.2);

        // 暂停后跳到接近结尾，反复渲染让解码线程走到 eof 并阻塞等待新命令
        rt.set_paused(true);
        rt.seek(1.98);
        for _ in 0..60 {
            let mut bl = vec![0.0; 512];
            let mut br = vec![0.0; 512];
            render_track(&rt, 512, RATE as f32, &mut bl, &mut br, None);
            std::thread::sleep(Duration::from_millis(5));
        }
        let at_end = rt.position_sec();
        assert!(at_end > 1.8, "应停在结尾附近，实际 = {at_end}");

        // 再 seek 回中间并恢复播放
        rt.seek(0.5);
        std::thread::sleep(Duration::from_millis(120));
        rt.set_paused(false);
        let (l2, _) = render(&rt, 0.4);
        let pos = rt.position_sec();
        assert!(!l2.is_empty(), "seek 回中间后应有声音");
        assert!(pos < 1.0, "位置应从结尾恢复到中间（实际 {pos}），不应锁死在结尾");
    }
}
