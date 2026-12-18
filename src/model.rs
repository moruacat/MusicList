use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// 10 段均衡器的中心频率（Hz）
pub const EQ_FREQS: [f32; 10] = [
    31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
/// 10 段均衡器的显示标签
pub const EQ_LABELS: [&str; 10] = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
/// 单段均衡器的最大增益（dB）
pub const EQ_MAX_DB: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AppMode {
    #[default]
    Project,
    Player,
}

/// 单个曲目/音效的均衡器设置
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EqSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub preamp_db: f32,
    #[serde(default = "default_bands")]
    pub bands_db: [f32; 10],
}

fn default_bands() -> [f32; 10] {
    [0.0; 10]
}

impl Default for EqSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            preamp_db: 0.0,
            bands_db: [0.0; 10],
        }
    }
}

impl EqSettings {
    pub fn reset(&mut self) {
        self.preamp_db = 0.0;
        self.bands_db = [0.0; 10];
    }

    pub fn set_preset(&mut self, preset: &EqPreset) {
        self.preamp_db = preset.preamp_db;
        self.bands_db = preset.bands_db;
    }
}

/// 均衡器预设
pub struct EqPreset {
    pub name: &'static str,
    pub preamp_db: f32,
    pub bands_db: [f32; 10],
}

pub const EQ_PRESETS: &[EqPreset] = &[
    EqPreset { name: "平直", preamp_db: 0.0, bands_db: [0.0; 10] },
    EqPreset {
        name: "流行",
        preamp_db: -1.5,
        bands_db: [-1.0, -0.5, 0.0, 1.5, 3.0, 3.0, 1.5, 0.0, -0.5, -1.0],
    },
    EqPreset {
        name: "摇滚",
        preamp_db: -2.0,
        bands_db: [4.0, 3.0, 1.5, 0.0, -1.0, -0.5, 1.5, 3.0, 4.0, 4.0],
    },
    EqPreset {
        name: "人声",
        preamp_db: -1.0,
        bands_db: [-3.0, -2.0, -1.0, 0.5, 2.5, 3.5, 3.0, 1.5, 0.0, -1.0],
    },
    EqPreset {
        name: "低音增强",
        preamp_db: -2.5,
        bands_db: [5.5, 4.5, 3.0, 1.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    },
    EqPreset {
        name: "高音增强",
        preamp_db: -1.5,
        bands_db: [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 4.5],
    },
    EqPreset {
        name: "响度（V 型）",
        preamp_db: -2.0,
        bands_db: [4.0, 3.0, 1.0, -1.0, -2.0, -2.0, -1.0, 1.0, 3.0, 4.0],
    },
    EqPreset {
        name: "电子",
        preamp_db: -2.0,
        bands_db: [3.5, 3.0, 1.0, 0.0, -1.5, 0.5, 1.5, 2.5, 3.5, 3.0],
    },
];

/// 一个可播放条目（音乐或音效），带独立属性
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackItem {
    pub id: u64,
    pub title: String,
    pub path: PathBuf,
    /// 音频总时长（秒），添加时探测并缓存
    #[serde(default)]
    pub duration: Option<f64>,
    /// 单曲增益（dB），-24 ~ +12
    #[serde(default)]
    pub gain_db: f32,
    /// 起始段开始时间（秒）
    #[serde(default)]
    pub start_time: f64,
    /// 起始段结束时间（秒），None 表示播放到结尾
    #[serde(default)]
    pub end_time: Option<f64>,
    /// 淡入时长（秒）
    #[serde(default)]
    pub fade_in: f64,
    /// 淡出时长（秒）
    #[serde(default)]
    pub fade_out: f64,
    #[serde(default)]
    pub eq: EqSettings,
    /// 单曲循环（音效循环播放直到手动停止）
    #[serde(default)]
    pub loop_track: bool,
}

impl TrackItem {
    pub fn new(id: u64, path: PathBuf) -> Self {
        let title = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "未命名".to_string());
        Self {
            id,
            title,
            path,
            duration: None,
            gain_db: 0.0,
            start_time: 0.0,
            end_time: None,
            fade_in: 0.0,
            fade_out: 0.0,
            eq: EqSettings::default(),
            loop_track: false,
        }
    }

    /// 有效结束时间：显式结束点优先，否则使用总时长
    pub fn effective_end(&self) -> Option<f64> {
        match self.end_time {
            Some(e) => Some(e),
            None => self.duration,
        }
    }

    /// 播放区间长度（秒）
    pub fn clip_len(&self) -> Option<f64> {
        let end = self.effective_end()?;
        Some((end - self.start_time).max(0.0))
    }

    /// 是否设置了非完整区间
    pub fn has_trim(&self) -> bool {
        self.start_time > 0.001 || self.end_time.is_some()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Program {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub playlist: Vec<TrackItem>,
    #[serde(default)]
    pub soundboard: Vec<TrackItem>,
}

impl Program {
    pub fn new(id: u64, name: String) -> Self {
        Self {
            id,
            name,
            playlist: Vec::new(),
            soundboard: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub programs: Vec<Program>,
}

impl Project {
    pub fn new(id: u64, name: String) -> Self {
        Self {
            id,
            name,
            programs: Vec::new(),
        }
    }
}

/// 播放器模式音乐库中的条目
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LibraryEntry {
    pub path: String,
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub duration: Option<f64>,
    /// 所属音乐库文件夹（扫描时的根目录）
    #[serde(default)]
    pub folder: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PlayerData {
    /// 已添加的音乐库文件夹
    #[serde(default)]
    pub folders: Vec<String>,
    /// 扫描得到的音乐库缓存
    #[serde(default)]
    pub library: Vec<LibraryEntry>,
    /// 播放队列（每项带独立属性）
    #[serde(default)]
    pub queue: Vec<TrackItem>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub theme: ThemeMode,
    #[serde(default = "default_master_volume")]
    pub master_volume: f32,
    #[serde(default = "default_volume")]
    pub music_volume: f32,
    #[serde(default = "default_volume")]
    pub sfx_volume: f32,
    #[serde(default)]
    pub last_mode: AppMode,
    #[serde(default)]
    pub last_project_id: Option<u64>,
    #[serde(default)]
    pub last_program_id: Option<u64>,
}

fn default_volume() -> f32 {
    1.0
}

fn default_master_volume() -> f32 {
    0.85
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            master_volume: 0.85,
            music_volume: 1.0,
            sfx_volume: 1.0,
            last_mode: AppMode::Project,
            last_project_id: None,
            last_program_id: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppData {
    #[serde(default)]
    pub next_id: u64,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub player: PlayerData,
    #[serde(default)]
    pub settings: AppSettings,
}

impl Default for AppData {
    fn default() -> Self {
        Self {
            next_id: 0,
            projects: Vec::new(),
            player: PlayerData::default(),
            settings: AppSettings::default(),
        }
    }
}

impl AppData {
    pub fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn project(&self, id: u64) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    pub fn project_mut(&mut self, id: u64) -> Option<&mut Project> {
        self.projects.iter_mut().find(|p| p.id == id)
    }

    pub fn program(&self, project_id: u64, program_id: u64) -> Option<&Program> {
        self.project(project_id)?
            .programs
            .iter()
            .find(|p| p.id == program_id)
    }

    pub fn program_mut(&mut self, project_id: u64, program_id: u64) -> Option<&mut Program> {
        self.project_mut(project_id)?
            .programs
            .iter_mut()
            .find(|p| p.id == program_id)
    }

    /// 在所有项目的播放列表/音效板和播放器队列中查找条目
    pub fn find_track(&self, id: u64) -> Option<&TrackItem> {
        for project in &self.projects {
            for program in &project.programs {
                if let Some(t) = program.playlist.iter().find(|t| t.id == id) {
                    return Some(t);
                }
                if let Some(t) = program.soundboard.iter().find(|t| t.id == id) {
                    return Some(t);
                }
            }
        }
        self.player.queue.iter().find(|t| t.id == id)
    }

    pub fn find_track_mut(&mut self, id: u64) -> Option<&mut TrackItem> {
        for project in &mut self.projects {
            for program in &mut project.programs {
                if let Some(t) = program.playlist.iter_mut().find(|t| t.id == id) {
                    return Some(t);
                }
                if let Some(t) = program.soundboard.iter_mut().find(|t| t.id == id) {
                    return Some(t);
                }
            }
        }
        self.player.queue.iter_mut().find(|t| t.id == id)
    }

    /// 该条目是否位于音效板中
    pub fn is_sfx(&self, id: u64) -> bool {
        self.projects.iter().any(|p| {
            p.programs
                .iter()
                .any(|g| g.soundboard.iter().any(|t| t.id == id))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eq_presets_are_within_range() {
        for preset in EQ_PRESETS {
            assert!(preset.preamp_db.abs() <= EQ_MAX_DB, "{}", preset.name);
            for v in preset.bands_db {
                assert!(v.abs() <= EQ_MAX_DB, "{}", preset.name);
            }
        }
    }

    #[test]
    fn track_clip_len() {
        let mut t = TrackItem::new(1, PathBuf::from("a.mp3"));
        t.duration = Some(180.0);
        assert_eq!(t.clip_len(), Some(180.0));
        t.start_time = 30.0;
        t.end_time = Some(90.0);
        assert_eq!(t.clip_len(), Some(60.0));
        t.end_time = Some(10.0);
        assert_eq!(t.clip_len(), Some(0.0));
    }

    #[test]
    fn data_roundtrip() {
        let mut data = AppData::default();
        let pid = data.new_id();
        let gid = data.new_id();
        let tid = data.new_id();
        let mut project = Project::new(pid, "演出 A".into());
        let mut program = Program::new(gid, "开场".into());
        let mut item = TrackItem::new(tid, PathBuf::from("C:/music/a.flac"));
        item.gain_db = -3.5;
        item.eq.enabled = true;
        item.eq.bands_db[2] = 4.0;
        program.playlist.push(item);
        project.programs.push(program);
        data.projects.push(project);

        let json = serde_json::to_string(&data).unwrap();
        let back: AppData = serde_json::from_str(&json).unwrap();
        assert_eq!(back.projects.len(), 1);
        let t = &back.projects[0].programs[0].playlist[0];
        assert_eq!(t.gain_db, -3.5);
        assert_eq!(t.eq.bands_db[2], 4.0);
        assert!(back.find_track(tid).is_some());
    }

    #[test]
    fn missing_fields_use_defaults() {
        let json = r#"{"projects":[{"id":1,"name":"P","programs":[{"id":2,"name":"G","playlist":[{"id":3,"title":"t","path":"x.wav"}]}]}]}"#;
        let data: AppData = serde_json::from_str(json).unwrap();
        let t = &data.projects[0].programs[0].playlist[0];
        assert_eq!(t.eq.bands_db, [0.0; 10]);
        assert_eq!(data.settings.master_volume, 0.85);
        assert_eq!(data.settings.music_volume, 1.0);
    }
}
