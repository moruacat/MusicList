//! 播放控制器：管理当前播放来源、自动切歌、音效触发与属性实时生效

use crate::app::i18n::trf;
use crate::audio::engine::AudioEngine;
use crate::model::{AppData, GroupPlayMode, RepeatMode, SfxTriggerMode, TrackItem};
use std::time::{Duration, Instant};

/// 将所属音乐组的组增益 / 组 EQ / 静音独奏 / 组淡入淡出合并到曲目（仅项目模式曲目）
fn effective_item(data: &AppData, project_id: u64, program_id: u64, item: &TrackItem) -> TrackItem {
    let mut eff = item.clone();
    let Some(gid) = item.group_id else { return eff };
    let Some(prog) = data.program(project_id, program_id) else { return eff };
    let Some(g) = prog.groups.iter().find(|g| g.id == gid) else { return eff };
    let any_solo = prog.groups.iter().any(|g| g.solo);
    if !g.audible(any_solo) {
        // 静音 / 非独奏组：用极低增益近似静音（保持时间轴与推进逻辑不变）
        eff.gain_db = -120.0;
        return eff;
    }
    eff.gain_db += g.gain_db;
    // 组淡入淡出：与单曲淡入淡出取较大值，使组间过渡更平滑
    if g.fade_in > 0.0 {
        eff.fade_in = eff.fade_in.max(g.fade_in);
    }
    if g.fade_out > 0.0 {
        eff.fade_out = eff.fade_out.max(g.fade_out);
    }
    // 组 EQ：叠加模式下把组 EQ 频段加到单曲 EQ 上；覆盖模式下用组 EQ 替代单曲 EQ 并标记覆盖总 EQ
    if g.eq.enabled {
        if g.eq_mode == crate::model::TrackEqMode::Override {
            eff.eq = g.eq.clone();
            eff.eq_mode = crate::model::TrackEqMode::Override;
        } else {
            if !eff.eq.enabled {
                eff.eq.enabled = true;
                eff.eq.preamp_db = 0.0;
            }
            eff.eq.preamp_db += g.eq.preamp_db;
            for (b, gb) in eff.eq.bands_db.iter_mut().zip(g.eq.bands_db.iter()) {
                *b += gb;
            }
        }
    }
    eff
}

/// 播放器模式 ReplayGain：按曲目 ReplayGain 标签调整增益并做峰值保护（项目模式不应用）
fn apply_replay_gain(data: &AppData, item: &TrackItem) -> TrackItem {
    let mut eff = item.clone();
    if !data.settings.replay_gain_enabled {
        return eff;
    }
    let Some(rg) = item.replay_gain_db else {
        return eff;
    };
    let mut gain_db = rg.clamp(-24.0, 24.0);
    // 峰值保护：放大后峰值不超过 0 dBFS（peak 为线性幅度）
    if let Some(peak) = item.replay_peak.filter(|p| *p > 0.0) {
        let max_gain_db = -20.0 * peak.log10();
        if gain_db > max_gain_db {
            gain_db = max_gain_db;
        }
    }
    eff.gain_db = (eff.gain_db + gain_db).clamp(-48.0, 24.0);
    eff
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaySource {
    Project {
        project_id: u64,
        program_id: u64,
        index: usize,
    },
    Player {
        index: usize,
    },
}

#[derive(Clone, Debug)]
pub struct NowPlaying {
    pub source: PlaySource,
    pub item_id: u64,
    pub title: String,
}

pub struct PlaybackController {
    pub now: Option<NowPlaying>,
    pub paused: bool,
    pub last_error: Option<String>,
    /// 组结束后延时推进：到期后播放该来源
    pending_group_advance: Option<(PlaySource, Instant)>,
    /// 当前组循环已播放次数（键为组 id，值为已完成的轮数）
    group_loops: std::collections::HashMap<u64, u32>,
    /// 播放器：本次播放完当前曲目后停止（右键「播放完这首后停止」）
    stop_after_current: bool,
    /// 播放器播放历史（曲目 id，最近在后；会话级，不持久化）
    play_history: Vec<u64>,
    /// 已提前触发切歌（gapless/crossfade 窗口内），避免同一曲目重复切
    pre_advanced: bool,
}

impl PlaybackController {
    pub fn new() -> Self {
        Self {
            now: None,
            paused: false,
            last_error: None,
            pending_group_advance: None,
            group_loops: std::collections::HashMap::new(),
            stop_after_current: false,
            play_history: Vec::new(),
            pre_advanced: false,
        }
    }

    fn fail(&mut self, msg: String) {
        self.last_error = Some(msg);
    }

    /// 项目模式：播放指定节目中的第 index 首
    pub fn play_project(
        &mut self,
        engine: Option<&AudioEngine>,
        data: &AppData,
        project_id: u64,
        program_id: u64,
        index: usize,
    ) -> bool {
        let Some(engine) = engine else {
            self.fail("音频引擎不可用".into());
            return false;
        };
        let Some(item) = data
            .program(project_id, program_id)
            .and_then(|p| p.playlist.get(index))
        else {
            self.fail("曲目不存在".into());
            return false;
        };
        let eff = effective_item(data, project_id, program_id, item);
        match engine.play_music(&eff) {
            Ok(()) => {
                self.now = Some(NowPlaying {
                    source: PlaySource::Project {
                        project_id,
                        program_id,
                        index,
                    },
                    item_id: item.id,
                    title: item.title.clone(),
                });
                self.paused = false;
                self.pre_advanced = false;
                true
            }
            Err(e) => {
                self.fail(trf("无法播放「{}」：{e}", &[&item.title]));
                false
            }
        }
    }

    /// 播放器模式：播放队列中的第 index 首
    pub fn play_player(
        &mut self,
        engine: Option<&AudioEngine>,
        data: &AppData,
        index: usize,
    ) -> bool {
        let Some(engine) = engine else {
            self.fail("音频引擎不可用".into());
            return false;
        };
        let Some(item) = data.player.queue.get(index) else {
            self.fail("队列中没有该曲目".into());
            return false;
        };
        let eff = apply_replay_gain(data, item);
        match engine.play_music(&eff) {
            Ok(()) => {
                self.now = Some(NowPlaying {
                    source: PlaySource::Player { index },
                    item_id: item.id,
                    title: item.title.clone(),
                });
                self.paused = false;
                self.pre_advanced = false;
                // 播放历史：记录曲目 id（最近在后，上限 200）
                if self.play_history.last().copied() != Some(item.id) {
                    self.play_history.push(item.id);
                    if self.play_history.len() > 200 {
                        self.play_history.remove(0);
                    }
                }
                self.stop_after_current = false;
                true
            }
            Err(e) => {
                self.fail(trf("无法播放「{}」：{e}", &[&item.title]));
                false
            }
        }
    }

    /// 重新播放当前曲目（例如起始段改变后）
    pub fn replay_current(&mut self, engine: Option<&AudioEngine>, data: &AppData) {
        let Some(now) = self.now.clone() else { return };
        match now.source {
            PlaySource::Project {
                project_id,
                program_id,
                index,
            } => {
                self.play_project(engine, data, project_id, program_id, index);
            }
            PlaySource::Player { index } => {
                self.play_player(engine, data, index);
            }
        }
    }

    /// 切换播放/暂停（需要有当前曲目）
    pub fn toggle_play_pause(&mut self, engine: Option<&AudioEngine>) {
        let Some(engine) = engine else { return };
        if self.now.is_none() {
            return;
        }
        if engine.music_status().is_none() {
            return;
        }
        self.paused = !self.paused;
        engine.set_music_paused(self.paused);
    }

    pub fn stop(&mut self, engine: Option<&AudioEngine>) {
        if let Some(engine) = engine {
            engine.stop_music();
        }
        self.now = None;
        self.paused = false;
    }

    /// 下一首
    pub fn next(&mut self, engine: Option<&AudioEngine>, data: &AppData) {
        let Some(now) = self.now.clone() else { return };
        match now.source {
            PlaySource::Project {
                project_id,
                program_id,
                index,
            } => {
                let len = data
                    .program(project_id, program_id)
                    .map(|p| p.playlist.len())
                    .unwrap_or(0);
                if index + 1 < len {
                    self.play_project(engine, data, project_id, program_id, index + 1);
                } else {
                    self.stop(engine);
                }
            }
            PlaySource::Player { index } => {
                let len = data.player.queue.len();
                if len == 0 { return; }
                let shuffle = data.settings.player_shuffle;
                if shuffle && len > 1 {
                    let candidates: Vec<usize> = (0..len).filter(|i| *i != index).collect();
                    if let Ok(mut seed) = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.subsec_nanos() as u64)
                    {
                        seed ^= index as u64 * 6364136223846793005;
                        let pick = candidates[(seed as usize) % candidates.len()];
                        let _ = self.play_player(engine, data, pick);
                        return;
                    }
                }
                if index + 1 < len {
                    self.play_player(engine, data, index + 1);
                } else if data.settings.player_repeat == RepeatMode::All {
                    self.play_player(engine, data, 0);
                } else {
                    self.stop(engine);
                }
            }
        }
    }

    /// 上一首
    pub fn prev(&mut self, engine: Option<&AudioEngine>, data: &AppData) {
        let Some(now) = self.now.clone() else { return };
        match now.source {
            PlaySource::Project {
                project_id,
                program_id,
                index,
            } => {
                let target = index.saturating_sub(1);
                self.play_project(engine, data, project_id, program_id, target);
            }
            PlaySource::Player { index } => {
                // 优先从播放历史回退（找到上一个不同曲目），否则回到队列前一首
                let mut prev_id = None;
                for &id in self.play_history.iter().rev() {
                    let is_current = data.player.queue.get(index).map(|t| t.id) == Some(id);
                    if is_current { continue; }
                    // 只接受队列中存在的曲目
                    if data.player.queue.iter().any(|t| t.id == id) {
                        prev_id = Some(id);
                        break;
                    }
                    let _ = index;
                }
                if let Some(id) = prev_id {
                    if let Some(pos) = data.player.queue.iter().position(|t| t.id == id) {
                        if self.play_player(engine, data, pos) {
                            return;
                        }
                    }
                }
                let target = index.saturating_sub(1);
                self.play_player(engine, data, target);
            }
        }
    }

    /// 提前切歌条件（纯函数，便于测试）
    pub fn should_pre_advance(
        pos: f64,
        end: f64,
        cross_sec: f32,
        paused: bool,
        stop_after: bool,
        pre_advanced: bool,
        repeat_one: bool,
        has_next: bool,
        repeat_all: bool,
    ) -> bool {
        if paused || pre_advanced || stop_after { return false; }
        let cross = cross_sec.max(0.0) as f64;
        let window = if cross > 0.0 { cross } else { 0.03 };
        if pos < end - window || pos > end + 0.5 { return false; }
        if !repeat_one && !has_next && !repeat_all { return false; }
        true
    }

    /// 播放器 gapless / 交叉淡化：在曲目结束前 crossfade 秒提前切到下一首。
    /// 仅播放器模式、非暂停、非「播完即停」时生效；由 pre_advanced 防止同曲重复切。
    fn poll_crossfade(&mut self, engine: &AudioEngine, data: &AppData) {
        let Some(now) = self.now.clone() else { return };
        let crate::controller::PlaySource::Player { index } = now.source else { return };
        let cross = data.settings.player_crossfade_sec;
        let Some(item) = data.player.queue.get(index) else { return };
        let Some(end) = item.effective_end() else { return };
        let status = engine.music_status();
        let Some(st) = status else { return };
        let repeat_one = data.settings.player_repeat == crate::model::RepeatMode::One;
        if !Self::should_pre_advance(
            st.pos_sec, end, cross, self.paused, self.stop_after_current,
            self.pre_advanced, repeat_one,
            index + 1 < data.player.queue.len(),
            data.settings.player_repeat == crate::model::RepeatMode::All,
        ) {
            return;
        }
        self.pre_advanced = true;
        let next_idx = if repeat_one {
            index
        } else if index + 1 < data.player.queue.len() {
            index + 1
        } else {
            0
        };
        // 交叉淡化：给新轨设置淡入；gapless 时 0 秒淡入（无缝）
        let fade = if cross > 0.0 { Some(cross) } else { Some(0.0) };
        let Some(next) = data.player.queue.get(next_idx) else { return };
        let eff = apply_replay_gain(data, next);
        if let Ok(()) = engine.play_music_fade(&eff, fade) {
            self.now = Some(NowPlaying {
                source: crate::controller::PlaySource::Player { index: next_idx },
                item_id: next.id,
                title: next.title.clone(),
            });
            self.paused = false;
            // 新曲从开头播放，下一帧不会再满足提前切歌条件，故立即复位
            self.pre_advanced = false;
            // 记录历史（play_player 不会调用，这里补上）
            if self.play_history.last().copied() != Some(next.id) {
                self.play_history.push(next.id);
                if self.play_history.len() > 200 { self.play_history.remove(0); }
            }
        }
    }

    /// 每帧轮询：处理自然播完自动切歌、清理失效状态
    pub fn poll(&mut self, engine: Option<&AudioEngine>, data: &AppData) {
        let Some(engine) = engine else { return };
        self.poll_group_delay(engine, data);
        self.poll_crossfade(engine, data);
        if let Some(finished_id) = engine.take_finished_event() {
            let is_current = self
                .now
                .as_ref()
                .map(|n| n.item_id == finished_id)
                .unwrap_or(false);
            if is_current {
                self.advance_after_finish(engine, data);
            }
        }
        if self.now.is_some() && engine.music_status().is_none() {
            self.now = None;
            self.paused = false;
        }
    }

    /// 组延时到期后推进到指定来源
    fn poll_group_delay(&mut self, engine: &AudioEngine, data: &AppData) {
        let Some((source, at)) = self.pending_group_advance.clone() else { return };
        if Instant::now() < at { return; }
        self.pending_group_advance = None;
        match source {
            PlaySource::Project { project_id, program_id, index } => {
                let _ = self.play_project(Some(engine), data, project_id, program_id, index);
            }
            PlaySource::Player { index } => {
                let _ = self.play_player(Some(engine), data, index);
            }
        }
    }

    fn advance_after_finish(&mut self, engine: &AudioEngine, data: &AppData) {
        let Some(now) = self.now.clone() else { return };
        match now.source {
            PlaySource::Project {
                project_id,
                program_id,
                index,
            } => {
                let prog = data.program(project_id, program_id);
                let len = prog.map(|p| p.playlist.len()).unwrap_or(0);
                let group_id = prog
                    .and_then(|p| p.playlist.get(index))
                    .and_then(|t| t.group_id);
                let group = group_id.and_then(|gid| prog.and_then(|p| p.groups.iter().find(|g| g.id == gid)));
                let group_indices: Vec<usize> = prog
                    .map(|p| {
                        p.playlist
                            .iter()
                            .enumerate()
                            .filter(|(_, t)| t.group_id == group_id)
                            .map(|(i, _)| i)
                            .collect()
                    })
                    .unwrap_or_default();
                let is_group_last = group_id.is_some()
                    && group_indices.last().copied() == Some(index);

                // 组末停止：不进入下一段
                if is_group_last && group.map(|g| g.play_mode) == Some(GroupPlayMode::StopAfter) {
                    self.stop_at_start_paused(engine, data);
                    return;
                }
                // 循环本组：未达到重复次数则跳回组首
                if is_group_last && group.map(|g| g.play_mode) == Some(GroupPlayMode::LoopGroup) {
                    let g = group.unwrap();
                    let done = self.group_loops.entry(g.id).or_insert(0);
                    *done += 1;
                    if *done < g.repeat.max(1) {
                        if let Some(&first) = group_indices.first() {
                            let _ = self.play_project(Some(engine), data, project_id, program_id, first);
                            return;
                        }
                    }
                    self.group_loops.remove(&g.id);
                }
                // 自动下一首：受单曲开关、组内开关、列表开关与覆盖设置影响
                let should_continue = prog.map(|p| p.should_auto_next(index)).unwrap_or(true);
                if !should_continue {
                    self.stop_at_start_paused(engine, data);
                    return;
                }
                let mut next = index + 1;
                while next < len {
                    if self.play_project(Some(engine), data, project_id, program_id, next) {
                        return;
                    }
                    next += 1;
                }
                // 组末延时：到期后再进入下一段（换麦/垫场）
                if is_group_last {
                    if let Some(delay) = group.filter(|_| !self.pending_group_advance.is_some())
                        .map(|g| g.delay_sec).filter(|d| *d > 0.0)
                    {
                        self.pending_group_advance = Some((
                            PlaySource::Project { project_id, program_id, index },
                            Instant::now() + Duration::from_secs_f64(delay),
                        ));
                        self.stop_at_start_paused(engine, data);
                        return;
                    }
                }
                self.stop_at_start_paused(engine, data);
            }
            PlaySource::Player { index } => {
                if self.stop_after_current {
                    self.stop_after_current = false;
                    self.stop_at_start_paused(engine, data);
                    return;
                }
                match data.settings.player_repeat {
                    RepeatMode::One => {
                        let _ = self.play_player(Some(engine), data, index);
                        return;
                    }
                    RepeatMode::All | RepeatMode::Off => {}
                }
                let len = data.player.queue.len();
                let shuffle = data.settings.player_shuffle;
                if shuffle && len > 1 {
                    let candidates: Vec<usize> = (0..len).filter(|i| *i != index).collect();
                    let seed = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.subsec_nanos() as usize)
                        .unwrap_or(0) ^ index;
                    let pick = candidates[seed % candidates.len()];
                    if self.play_player(Some(engine), data, pick) { return; }
                }
                let mut next = index + 1;
                while next < len {
                    if self.play_player(Some(engine), data, next) {
                        return;
                    }
                    next += 1;
                }
                if data.settings.player_repeat == RepeatMode::All && len > 0 {
                    let mut first = 0;
                    while first < len {
                        if self.play_player(Some(engine), data, first) { return; }
                        first += 1;
                    }
                }
                self.stop_at_start_paused(engine, data);
            }
        }
    }

    /// 曲目播放结束且不自动下一首时：回到起点并暂停，保留当前曲目以便继续拖动进度条 / 重新播放
    fn stop_at_start_paused(&mut self, engine: &AudioEngine, data: &AppData) {
        self.replay_current(Some(engine), data);
        if self.now.is_some() && engine.music_status().is_some() {
            self.paused = true;
            engine.set_music_paused(true);
        } else {
            self.now = None;
            self.paused = false;
        }
    }

    /// 右键「播放完这首后停止」：标记在当前曲目结束后停止
    pub fn request_stop_after_current(&mut self) {
        self.stop_after_current = true;
    }

    pub fn seek(&mut self, engine: Option<&AudioEngine>, sec: f64) {
        if let Some(engine) = engine {
            engine.seek_music(sec);
        }
    }

    /// 曲目属性被编辑后调用：实时应用到正在播放的轨道；restart 表示起始/结束段变化需重新开始
    pub fn on_item_edited(
        &mut self,
        engine: Option<&AudioEngine>,
        data: &AppData,
        item: &TrackItem,
        restart: bool,
    ) {
        let Some(engine) = engine else { return };
        if data.is_sfx(item.id) {
            if restart && engine.is_sfx_playing(item.id) {
                // 重新触发：先停止（移入淡出列表）再按触发模式立即启动新轨道
                engine.stop_sfx(item.id);
                let mode = item.effective_sfx_trigger();
                let force_loop = matches!(mode, SfxTriggerMode::Loop | SfxTriggerMode::Hold);
                let _ = engine.start_sfx(item, force_loop, false);
            } else {
                engine.update_sfx_params(item);
            }
            return;
        }
        if self.now.as_ref().map(|n| n.item_id) == Some(item.id) {
            if let Some(now) = &mut self.now {
                now.title = item.title.clone();
            }
            // 播放参数需叠加所属音乐组的组增益
            let eff = match &self.now {
                Some(n) => match n.source {
                    PlaySource::Project {
                        project_id,
                        program_id,
                        ..
                    } => effective_item(data, project_id, program_id, item),
                    PlaySource::Player { .. } => apply_replay_gain(data, item),
                },
                None => item.clone(),
            };
            if restart {
                let pos = engine.music_status().map(|s| s.pos_sec);
                let end = item.effective_end();
                let in_region = match pos {
                    Some(p) => {
                        p >= item.start_time - 0.01
                            && end.map(|e| p < e - 0.01).unwrap_or(true)
                    }
                    None => true,
                };
                if self.paused {
                    // 暂停中：只更新参数，不重新播放（避免自动开播）；进度不在新区段内则静默跳回起点
                    engine.update_music_params(&eff);
                    if !in_region {
                        engine.seek_music(item.start_time);
                    }
                } else if in_region {
                    // 播放中且进度仍在新区段内：只更新参数，不打断当前播放
                    engine.update_music_params(&eff);
                } else {
                    // 播放中且进度已不在新区段内：从新起点重新播放
                    self.replay_current(Some(engine), data);
                }
            } else {
                engine.update_music_params(&eff);
            }
        }
    }

    /// 重新应用当前曲目的实时参数（例如所属音乐组的组增益变化时）
    pub fn refresh_params(&mut self, engine: Option<&AudioEngine>, data: &AppData) {
        let Some(engine) = engine else { return };
        let Some(now) = self.now.clone() else { return };
        let eff = match now.source {
            PlaySource::Project {
                project_id,
                program_id,
                index,
            } => data
                .program(project_id, program_id)
                .and_then(|p| p.playlist.get(index))
                .map(|item| effective_item(data, project_id, program_id, item)),
            PlaySource::Player { index } => data
                .player
                .queue
                .get(index)
                .map(|it| apply_replay_gain(data, it)),
        };
        if let Some(item) = eff {
            if item.id == now.item_id {
                engine.update_music_params(&item);
            }
        }
    }

    /// 若正在播放的曲目被删除则停止
    pub fn on_item_removed(&mut self, engine: Option<&AudioEngine>, id: u64) {
        if self.now.as_ref().map(|n| n.item_id) == Some(id) {
            self.stop(engine);
        }
        if let Some(engine) = engine {
            engine.stop_sfx(id);
        }
    }

    /// 当前播放来源是否指向指定节目
    pub fn is_playing_program(&self, project_id: u64, program_id: u64) -> bool {
        matches!(
            &self.now.as_ref().map(|n| &n.source),
            Some(PlaySource::Project {
                project_id: p,
                program_id: g,
                ..
            }) if *p == project_id && *g == program_id
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AppData, TrackItem};
    use std::path::PathBuf;

    #[test]
    fn gapless_pre_advance_window() {
        use crate::controller::PlaybackController as C;
        assert!(!C::should_pre_advance(11.9, 12.0, 0.0, false, false, false, false, true, false));
        assert!(C::should_pre_advance(11.98, 12.0, 0.0, false, false, false, false, true, false));
        assert!(!C::should_pre_advance(9.9, 12.0, 2.0, false, false, false, false, true, false));
        assert!(C::should_pre_advance(10.1, 12.0, 2.0, false, false, false, false, true, false));
        assert!(!C::should_pre_advance(11.0, 12.0, 2.0, true, false, false, false, true, false));
        assert!(!C::should_pre_advance(11.0, 12.0, 2.0, false, true, false, false, true, false));
        assert!(!C::should_pre_advance(11.0, 12.0, 2.0, false, false, true, false, true, false));
        assert!(!C::should_pre_advance(11.0, 12.0, 2.0, false, false, false, false, false, false));
        assert!(C::should_pre_advance(11.0, 12.0, 2.0, false, false, false, true, false, false));
        assert!(C::should_pre_advance(11.0, 12.0, 2.0, false, false, false, false, false, true));
        assert!(!C::should_pre_advance(13.0, 12.0, 2.0, false, false, false, false, true, false));
    }

    #[test]
    fn replay_gain_applied_only_in_player_and_peak_protected() {
        let mut data = AppData::default();
        let mut item = TrackItem::new(1, PathBuf::from("a.mp3"));
        item.gain_db = -3.0;
        item.replay_gain_db = Some(6.0);
        // 关闭时不改变增益
        assert_eq!(apply_replay_gain(&data, &item).gain_db, -3.0);
        data.settings.replay_gain_enabled = true;
        // 开启且无峰值：-3 + 6 = +3 dB
        assert!((apply_replay_gain(&data, &item).gain_db - 3.0).abs() < 1e-5);
        // 峰值保护：peak=0.9 时最多放大到 -20log10(0.9) ≈ +0.915 dB
        item.replay_peak = Some(0.9);
        let g = apply_replay_gain(&data, &item).gain_db;
        assert!((g - (-3.0 - 20.0 * 0.9f32.log10())).abs() < 1e-3, "g={g}");
        // 衰减不受峰值保护限制（peak=1.0 不能阻止负增益）
        item.replay_gain_db = Some(-8.0);
        item.replay_peak = Some(1.0);
        assert!((apply_replay_gain(&data, &item).gain_db + 11.0).abs() < 1e-4);
        // 无标签不变
        let plain = TrackItem::new(2, PathBuf::from("b.mp3"));
        assert_eq!(apply_replay_gain(&data, &plain).gain_db, 0.0);
    }
}
