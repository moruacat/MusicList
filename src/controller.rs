//! 播放控制器：管理当前播放来源、自动切歌、音效触发与属性实时生效

use crate::audio::engine::AudioEngine;
use crate::model::{AppData, SfxTriggerMode, TrackItem};

/// 将所属音乐组的组增益叠加到曲目增益上（仅项目模式曲目）
fn effective_item(data: &AppData, project_id: u64, program_id: u64, item: &TrackItem) -> TrackItem {
    let mut eff = item.clone();
    if let Some(gid) = item.group_id {
        if let Some(g) = data
            .program(project_id, program_id)
            .and_then(|p| p.groups.iter().find(|g| g.id == gid))
        {
            eff.gain_db += g.gain_db;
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
}

impl PlaybackController {
    pub fn new() -> Self {
        Self {
            now: None,
            paused: false,
            last_error: None,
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
                true
            }
            Err(e) => {
                self.fail(format!("无法播放「{}」：{e}", item.title));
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
                true
            }
            Err(e) => {
                self.fail(format!("无法播放「{}」：{e}", item.title));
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
                if index + 1 < len {
                    self.play_player(engine, data, index + 1);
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
                let target = index.saturating_sub(1);
                self.play_player(engine, data, target);
            }
        }
    }

    /// 每帧轮询：处理自然播完自动切歌、清理失效状态
    pub fn poll(&mut self, engine: Option<&AudioEngine>, data: &AppData) {
        let Some(engine) = engine else { return };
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

    fn advance_after_finish(&mut self, engine: &AudioEngine, data: &AppData) {
        let Some(now) = self.now.clone() else { return };
        match now.source {
            PlaySource::Project {
                project_id,
                program_id,
                index,
            } => {
                // 自动下一首：受单曲开关、组内开关、列表开关与覆盖设置影响
                let should_continue = data
                    .program(project_id, program_id)
                    .map(|p| p.should_auto_next(index))
                    .unwrap_or(true);
                if !should_continue {
                    self.stop_at_start_paused(engine, data);
                    return;
                }
                let len = data
                    .program(project_id, program_id)
                    .map(|p| p.playlist.len())
                    .unwrap_or(0);
                let mut next = index + 1;
                while next < len {
                    if self.play_project(Some(engine), data, project_id, program_id, next) {
                        return;
                    }
                    next += 1;
                }
                self.stop_at_start_paused(engine, data);
            }
            PlaySource::Player { index } => {
                let len = data.player.queue.len();
                let mut next = index + 1;
                while next < len {
                    if self.play_player(Some(engine), data, next) {
                        return;
                    }
                    next += 1;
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
