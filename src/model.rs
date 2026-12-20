use crate::app::i18n::trf;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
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

/// 单曲 / 音效均衡器与总均衡器的主从关系
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TrackEqMode {
    /// 叠加：与总均衡器共同作用（默认）
    #[default]
    Additive,
    /// 覆盖：本曲均衡器替代总均衡器（旁路总均衡器）
    Override,
}

/// 手动闪避（底栏按钮 / 左右 Alt）的触发方式
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DuckMode {
    /// 短按切换：点击按钮或按一次 Alt 切换开/关
    #[default]
    Toggle,
    /// 长按生效：按住按钮或 Alt 时闪避，松开恢复
    Hold,
}

/// 播放器队列重复模式（P2-M8）
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RepeatMode {
    /// 不重复：播完列表即停止
    #[default]
    Off,
    /// 列表循环：播完最后一首回到第一首
    All,
    /// 单曲循环：反复播放当前曲目
    One,
}

/// 界面语言 code（P3：动态语言，JSON 自带语言名；加语言无需改代码）
pub type Language = String;

pub const DEFAULT_LANGUAGE: &str = "zh-CN";

/// 规范化旧语言 code
pub fn normalize_language(code: &str) -> String {
    match code {
        "ZhCN" | "zh" | "zh_cn" | "zh_CN" => "zh-CN".to_string(),
        "EnUS" | "en" | "en_us" | "en_US" => "en-US".to_string(),
        other => other.to_string(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AppMode {
    #[default]
    Project,
    Player,
    Home,
}

/// 播放器模式属性检查器停靠位置
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PropsDock {
    /// 停靠右侧（默认）
    #[default]
    Right,
    /// 停靠底部
    Bottom,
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

/// 音乐标记（可快速跳转到指定时间点）
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackMarker {
    /// 标记时间（秒，绝对曲目位置）
    #[serde(default)]
    pub time: f64,
    /// 标记名称
    #[serde(default)]
    pub name: String,
}

/// 歌词行（P3-M9）：行时间 + 逐字起止时间（卡拉OK式）
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LyricLine {
    /// 行起始时间（秒）
    #[serde(default)]
    pub time: f64,
    /// 行文本
    #[serde(default)]
    pub text: String,
    /// 逐字起始时间（绝对秒，第 i 项对应第 i 个字符；空表示未打点）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub char_times: Vec<f64>,
    /// 逐字结束时间（绝对秒；按住键打点时松开时刻。空/短缺失时回退到下一字起始）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub char_ends: Vec<f64>,
}

impl LyricLine {
    pub fn new(time: f64, text: String) -> Self {
        Self {
            time,
            text,
            char_times: Vec::new(),
            char_ends: Vec::new(),
        }
    }

    /// 字符数（按 Unicode 标量计，中文每字 1）
    pub fn char_count(&self) -> usize {
        self.text.chars().count()
    }

    /// 第 i 个字符是否为可跳过的空白字符（打点时无需单独敲键）
    pub fn char_is_blank(&self, i: usize) -> bool {
        self.text.chars().nth(i).map(|c| c.is_whitespace()).unwrap_or(false)
    }


    /// 第 i 字的结束时间：优先用打点结束时间，否则回退到下一字起始，最后用起始+估算时长
    pub fn char_end(&self, i: usize) -> f64 {
        let start = self.char_times.get(i).copied().unwrap_or(self.time);
        if let Some(end) = self.char_ends.get(i).copied() {
            if end >= start {
                return end;
            }
        }
        if let Some(next) = self.char_times.get(i + 1).copied() {
            if next >= start {
                return next;
            }
        }
        start + 0.3
    }

    /// 按行时长把时间均分到每个字（用于导入 LRC 后快速预填）
    pub fn even_split(&mut self, next_time: Option<f64>) {
        let n = self.char_count();
        if n == 0 {
            self.char_times.clear();
            self.char_ends.clear();
            return;
        }
        let end = next_time.unwrap_or(self.time + 2.0);
        let span = (end - self.time).max(0.0);
        let step = span / n as f64;
        self.char_times = (0..n).map(|i| self.time + step * i as f64).collect();
        self.char_ends = (0..n).map(|i| self.time + step * (i + 1) as f64).collect();
    }
}

/// 音效板 cue 触发模式
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SfxTriggerMode {
    /// 一次性：按一下完整播放一遍；播放中重复按不重播，播完自动停
    Once,
    /// 循环：按一下循环播放，播放中再按淡出停止
    Loop,
    /// 保持：按住循环播放，松开淡出停止
    Hold,
    /// 切换：按一下播放，播放中再按淡出停止（默认）
    #[default]
    Toggle,
    /// 停止其他：先淡出停止其它正在播放的音效，再播放本个一遍
    StopOthers,
    /// 淡出停止：停止类 cue，按下仅将正在播放的本个音效淡出停止
    FadeStop,
}

impl SfxTriggerMode {
    pub const ALL: [SfxTriggerMode; 6] = [
        SfxTriggerMode::Once,
        SfxTriggerMode::Loop,
        SfxTriggerMode::Hold,
        SfxTriggerMode::Toggle,
        SfxTriggerMode::StopOthers,
        SfxTriggerMode::FadeStop,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SfxTriggerMode::Once => "一次性",
            SfxTriggerMode::Loop => "循环",
            SfxTriggerMode::Hold => "保持（按住）",
            SfxTriggerMode::Toggle => "切换",
            SfxTriggerMode::StopOthers => "停止其他",
            SfxTriggerMode::FadeStop => "淡出停止",
        }
    }

    /// 音效格上显示的极短标签
    pub fn short(self) -> &'static str {
        match self {
            SfxTriggerMode::Once => "一次",
            SfxTriggerMode::Loop => "循环",
            SfxTriggerMode::Hold => "按住",
            SfxTriggerMode::Toggle => "切换",
            SfxTriggerMode::StopOthers => "停他",
            SfxTriggerMode::FadeStop => "淡停",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            SfxTriggerMode::Once => "一次性：按一下从头播放一遍，播完自动停止；播放中重复按不会重播",
            SfxTriggerMode::Loop => "循环：按一下循环播放，再按一下淡出停止",
            SfxTriggerMode::Hold => "保持：按住时循环播放，松开淡出停止（鼠标按住音效格或按住对应数字键）",
            SfxTriggerMode::Toggle => "切换：按一下播放一遍，播放中再按一下淡出停止",
            SfxTriggerMode::StopOthers => "停止其他：先淡出停止其它正在播放的音效，再播放本个一遍",
            SfxTriggerMode::FadeStop => "淡出停止：停止类 Cue——本个正在播放时按下会淡出停止，未播放时不动作",
        }
    }
}

/// 音效输出路由（混入哪条通道总线）
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SfxRoute {
    /// 音效通道（默认，受音效音量 / 静音 / 独奏与自动闪避控制）
    #[default]
    Sfx,
    /// 音乐通道（跟随音乐音量 / 静音 / 独奏与闪避压低）
    Music,
}

impl SfxRoute {
    pub const ALL: [SfxRoute; 2] = [SfxRoute::Sfx, SfxRoute::Music];

    pub fn label(self) -> &'static str {
        match self {
            SfxRoute::Sfx => "音效通道",
            SfxRoute::Music => "音乐通道",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            SfxRoute::Sfx => "音效",
            SfxRoute::Music => "音乐",
        }
    }

    pub fn as_u8(self) -> u8 {
        match self {
            SfxRoute::Sfx => 0,
            SfxRoute::Music => 1,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => SfxRoute::Music,
            _ => SfxRoute::Sfx,
        }
    }
}

/// Cue 颜色标记（用于音效格与分页着色）
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CueColor {
    #[default]
    None,
    Red,
    Orange,
    Yellow,
    Green,
    Cyan,
    Blue,
    Purple,
    Pink,
}

impl CueColor {
    pub const ALL: [CueColor; 9] = [
        CueColor::None,
        CueColor::Red,
        CueColor::Orange,
        CueColor::Yellow,
        CueColor::Green,
        CueColor::Cyan,
        CueColor::Blue,
        CueColor::Purple,
        CueColor::Pink,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CueColor::None => "无",
            CueColor::Red => "红",
            CueColor::Orange => "橙",
            CueColor::Yellow => "黄",
            CueColor::Green => "绿",
            CueColor::Cyan => "青",
            CueColor::Blue => "蓝",
            CueColor::Purple => "紫",
            CueColor::Pink => "粉",
        }
    }

    /// 颜色的 RGB 值（None 返回 None）
    pub fn rgb(self) -> Option<(u8, u8, u8)> {
        match self {
            CueColor::None => None,
            CueColor::Red => Some((0xEF, 0x6A, 0x6A)),
            CueColor::Orange => Some((0xF2, 0x9A, 0x4B)),
            CueColor::Yellow => Some((0xE8, 0xC9, 0x4A)),
            CueColor::Green => Some((0x52, 0xC4, 0x7A)),
            CueColor::Cyan => Some((0x45, 0xC7, 0xC7)),
            CueColor::Blue => Some((0x5A, 0x9B, 0xF5)),
            CueColor::Purple => Some((0xA5, 0x7B, 0xEA)),
            CueColor::Pink => Some((0xE8, 0x77, 0xB8)),
        }
    }
}

/// 闪避侧链源（P1-M7）：由音效电平触发、手动触发，或两者都可用
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DuckSidechain {
    /// 音效自动触发 + 手动（底栏按钮 / Alt）
    #[default]
    Both,
    /// 仅音效自动触发
    Sfx,
    /// 仅手动
    Manual,
}

impl DuckSidechain {
    pub const ALL: [DuckSidechain; 3] = [
        DuckSidechain::Both,
        DuckSidechain::Sfx,
        DuckSidechain::Manual,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DuckSidechain::Both => "音效 + 手动",
            DuckSidechain::Sfx => "仅音效侧链",
            DuckSidechain::Manual => "仅手动",
        }
    }

    pub fn as_u8(self) -> u8 {
        match self {
            DuckSidechain::Both => 0,
            DuckSidechain::Sfx => 1,
            DuckSidechain::Manual => 2,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => DuckSidechain::Sfx,
            2 => DuckSidechain::Manual,
            _ => DuckSidechain::Both,
        }
    }
}

/// 自动下一首三态模式（P1-M6）
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AutoNextMode {
    /// 跟随上级：在组内继承音乐组设置，否则继承音乐列表设置
    #[default]
    Inherit,
    /// 手动覆盖：开（本曲播完自动下一首）
    ManualOn,
    /// 手动覆盖：关（本曲播完停止）
    ManualOff,
}

impl AutoNextMode {
    pub const ALL: [AutoNextMode; 3] = [
        AutoNextMode::Inherit,
        AutoNextMode::ManualOn,
        AutoNextMode::ManualOff,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AutoNextMode::Inherit => "跟随上级",
            AutoNextMode::ManualOn => "手动：开",
            AutoNextMode::ManualOff => "手动：关",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            AutoNextMode::Inherit => {
                "跟随上级：组内曲目继承「组内自动下一首」，组末继承「自动下一组」，组外曲目继承列表级「自动下一首」"
            }
            AutoNextMode::ManualOn => "手动覆盖为开：无论上级如何设置，本曲播完都自动下一首",
            AutoNextMode::ManualOff => "手动覆盖为关：无论上级如何设置，本曲播完即停止",
        }
    }
}

/// 自动下一首的有效值来源（用于 UI 徽章）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoNextSource {
    /// 继承自音乐组（组内自动下一首）
    Group,
    /// 继承自音乐列表（列表自动下一首 / 自动下一组）
    List,
    /// 手动覆盖（本曲单独设置）
    Manual,
}

impl AutoNextSource {
    pub fn label(self) -> &'static str {
        match self {
            AutoNextSource::Group => "继承自组",
            AutoNextSource::List => "继承自列表",
            AutoNextSource::Manual => "手动覆盖",
        }
    }
}

/// 音效板分页信息（名称 / 颜色 / 备注；缺失的分页使用默认名称）
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SoundboardPage {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: CueColor,
    #[serde(default)]
    pub notes: String,
}

/// 一个可播放条目（音乐或音效），带独立属性
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackItem {
    pub id: u64,
    pub title: String,
    pub path: PathBuf,
    /// 元数据：艺术家（播放器模式展示）
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub artist: String,
    /// 元数据：专辑（播放器模式展示）
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub album: String,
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
    /// 均衡器模式：叠加（与总均衡器共同作用）/ 覆盖（替代总均衡器）
    #[serde(default)]
    pub eq_mode: TrackEqMode,
    /// 单曲循环（音效循环播放直到手动停止）
    #[serde(default)]
    pub loop_track: bool,
    /// 重复播放次数（1 表示播放一遍；开启循环时忽略）
    #[serde(default = "default_repeat")]
    pub repeat_count: u32,
    /// 自动下一首（自身开关；关闭后本曲结束即停止）
    #[serde(default = "default_true")]
    pub auto_next: bool,
    /// 覆盖上一级自动下一首设置（旧字段，保留兼容；新逻辑使用 auto_next_mode）
    #[serde(default)]
    pub auto_next_override: Option<bool>,
    /// 自动下一首三态模式（None = 旧数据未迁移，按 auto_next / auto_next_override 兼容解释）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_next_mode: Option<AutoNextMode>,
    /// 所属音乐组 id（None 表示不属于任何组）
    #[serde(default)]
    pub group_id: Option<u64>,
    /// 音乐标记（用于快速跳转）
    #[serde(default)]
    pub markers: Vec<TrackMarker>,
    /// 音效板槽位（0 起的格子序号；None 表示尚未分配，加载时会自动规范化）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub soundboard_slot: Option<usize>,
    /// 音效触发模式（P1 cue 系统）
    #[serde(default)]
    pub sfx_trigger: SfxTriggerMode,
    /// 音效输出路由（音效通道 / 音乐通道）
    #[serde(default)]
    pub sfx_route: SfxRoute,
    /// Cue 颜色标记
    #[serde(default)]
    pub cue_color: CueColor,
    /// Cue 备注（主持提示等）
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cue_notes: String,
    /// 单曲按钮绑定（如 "F1"、"Ctrl+Shift+K"；None 未绑定）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotkey: Option<String>,
    /// ReplayGain 曲目标签增益（dB，探测元数据时解析）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replay_gain_db: Option<f32>,
    /// ReplayGain 峰值（线性 0..1，用于放大时的峰值保护）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replay_peak: Option<f32>,
    /// 歌词行（P3-M9；旧数据默认空）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lyrics: Vec<LyricLine>,
    /// 歌词来源路径（导入时的 .lrc / .mlrc.json 文件）
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lyrics_source_path: String,
    /// 歌词时间偏移（毫秒，正值表示歌词提前显示）
    #[serde(default)]
    pub lyrics_offset_ms: i32,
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
            artist: String::new(),
            album: String::new(),
            duration: None,
            gain_db: 0.0,
            start_time: 0.0,
            end_time: None,
            fade_in: 0.0,
            fade_out: 0.0,
            eq: EqSettings::default(),
            eq_mode: TrackEqMode::Additive,
            loop_track: false,
            repeat_count: 1,
            auto_next: true,
            auto_next_override: None,
            auto_next_mode: Some(AutoNextMode::Inherit),
            group_id: None,
            markers: Vec::new(),
            soundboard_slot: None,
            sfx_trigger: SfxTriggerMode::default(),
            sfx_route: SfxRoute::Sfx,
            cue_color: CueColor::None,
            cue_notes: String::new(),
            hotkey: None,
            replay_gain_db: None,
            replay_peak: None,
            lyrics: Vec::new(),
            lyrics_source_path: String::new(),
            lyrics_offset_ms: 0,
        }
    }

    /// 实际生效的触发模式：兼容旧数据（旧数据缺少 `sfx_trigger` 时默认为「切换」，
    /// 若同时 `loop_track=true` 则按「循环」处理）
    pub fn effective_sfx_trigger(&self) -> SfxTriggerMode {
        if self.loop_track
            && matches!(self.sfx_trigger, SfxTriggerMode::Once | SfxTriggerMode::Toggle)
        {
            SfxTriggerMode::Loop
        } else {
            self.sfx_trigger
        }
    }

    /// 设置触发模式并同步旧的循环字段（让旧版本/其他路径保持一致）
    pub fn set_sfx_trigger(&mut self, mode: SfxTriggerMode) {
        self.sfx_trigger = mode;
        self.loop_track = matches!(mode, SfxTriggerMode::Loop);
    }

    /// 当前生效的自动下一首三态模式（兼容旧数据字段）
    pub fn auto_next_mode_effective(&self) -> AutoNextMode {
        if let Some(mode) = self.auto_next_mode {
            // 兼容旧代码直接读写 auto_next_override 的场景（仅 Inherit 时让旧覆盖值生效）
            if mode == AutoNextMode::Inherit {
                if let Some(ov) = self.auto_next_override {
                    return if self.auto_next && ov {
                        AutoNextMode::ManualOn
                    } else {
                        AutoNextMode::ManualOff
                    };
                }
            }
            return mode;
        }
        match self.auto_next_override {
            // 旧数据：override Some → 手动覆盖；None → 跟随上级
            Some(ov) => {
                if self.auto_next && ov {
                    AutoNextMode::ManualOn
                } else {
                    AutoNextMode::ManualOff
                }
            }
            None => AutoNextMode::Inherit,
        }
    }

    /// 设置自动下一首三态并同步兼容字段（旧版读取 auto_next/auto_next_override 行为不变）
    pub fn set_auto_next_mode(&mut self, mode: AutoNextMode) {
        self.auto_next_mode = Some(mode);
        match mode {
            AutoNextMode::Inherit => {
                self.auto_next_override = None;
                self.auto_next = true;
            }
            AutoNextMode::ManualOn => {
                self.auto_next = true;
                self.auto_next_override = Some(true);
            }
            AutoNextMode::ManualOff => {
                self.auto_next = false;
                self.auto_next_override = Some(false);
            }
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

/// 音乐组：播放列表中的一组曲目
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MusicGroup {
    pub id: u64,
    pub name: String,
    /// 组内自动下一首
    #[serde(default = "default_true")]
    pub auto_next: bool,
    /// 组增益（dB，-24 ~ +12，叠加到组内每首曲目的单曲增益上）
    #[serde(default)]
    pub gain_db: f32,
    /// 备注/描述（主持提示或曲目背景）
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// 组颜色标识（hex，如 #4aa3df；用于组头识别）
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub color: String,
    /// 组播放模式：正常 / 循环本组 / 组末停止
    #[serde(default)]
    pub play_mode: GroupPlayMode,
    /// 整组重复次数（1 表示播放一遍）
    #[serde(default = "default_repeat")]
    pub repeat: u32,
    /// 组结束后等待秒数（换麦/垫场）
    #[serde(default)]
    pub delay_sec: f64,
    /// 组快捷键（跳到该组并播放）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotkey: Option<String>,
    /// 组静音
    #[serde(default)]
    pub muted: bool,
    /// 组独奏（其它组与组外曲目自动静音）
    #[serde(default)]
    pub solo: bool,
    /// 进入组时的淡入（秒）
    #[serde(default)]
    pub fade_in: f64,
    /// 离开组时的淡出（秒）
    #[serde(default)]
    pub fade_out: f64,
    /// 组均衡器
    #[serde(default)]
    pub eq: EqSettings,
    /// 组 EQ 模式：叠加（总 EQ → 组 EQ → 单曲 EQ）/ 覆盖（组 EQ 替代总 EQ，旁路总 EQ）
    #[serde(default)]
    pub eq_mode: TrackEqMode,
}

/// 组播放模式（M13）
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GroupPlayMode {
    /// 正常：播完按三态/列表设置进入下一首
    #[default]
    Normal,
    /// 循环本组：播到组末跳回组首
    LoopGroup,
    /// 组末停止：不进入下一段
    StopAfter,
}

impl MusicGroup {
    pub fn new(id: u64, name: String) -> Self {
        Self { id, name, ..Default::default() }
    }

    /// 组是否可听（考虑独奏：有任一组独奏时，非独奏组静音）
    pub fn audible(&self, any_solo: bool) -> bool {
        !self.muted && (!any_solo || self.solo)
    }
}

impl Default for MusicGroup {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            auto_next: true,
            gain_db: 0.0,
            notes: String::new(),
            color: String::new(),
            play_mode: GroupPlayMode::Normal,
            repeat: 1,
            delay_sec: 0.0,
            hotkey: None,
            muted: false,
            solo: false,
            fade_in: 0.0,
            fade_out: 0.0,
            eq: EqSettings::default(),
            eq_mode: TrackEqMode::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Program {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub playlist: Vec<TrackItem>,
    #[serde(default)]
    pub soundboard: Vec<TrackItem>,
    /// 节目快捷键（如 "F1"、"Ctrl+1"），为空表示未绑定
    #[serde(default)]
    pub hotkey: Option<String>,
    /// 音乐组
    #[serde(default)]
    pub groups: Vec<MusicGroup>,
    /// 音乐列表自动下一组
    #[serde(default = "default_true")]
    pub auto_next_group: bool,
    /// 不在音乐组内的歌曲是否自动播放下一首
    #[serde(default = "default_true")]
    pub auto_next_tracks: bool,
    /// 已折叠（收起）的音乐组 id 列表（仅播放列表视图状态）
    #[serde(default)]
    pub collapsed_groups: Vec<u64>,
    /// 音效板分页信息（名称 / 颜色 / 备注；索引即页码，从 0 起）
    #[serde(default)]
    pub soundboard_pages: Vec<SoundboardPage>,
}

impl Program {
    pub fn new(id: u64, name: String) -> Self {
        Self {
            id,
            name,
            playlist: Vec::new(),
            soundboard: Vec::new(),
            hotkey: None,
            groups: Vec::new(),
            auto_next_group: true,
            auto_next_tracks: true,
            collapsed_groups: Vec::new(),
            soundboard_pages: Vec::new(),
        }
    }

    /// 分页名称（未命名时返回「第 N 页」）
    pub fn page_name(&self, page: usize) -> String {
        match self.soundboard_pages.get(page).map(|p| p.name.trim()) {
            Some(name) if !name.is_empty() => name.to_string(),
            _ => trf("第 {} 页", &[&(page + 1)]),
        }
    }

    pub fn page_color(&self, page: usize) -> CueColor {
        self.soundboard_pages
            .get(page)
            .map(|p| p.color)
            .unwrap_or(CueColor::None)
    }

    pub fn page_notes(&self, page: usize) -> &str {
        self.soundboard_pages
            .get(page)
            .map(|p| p.notes.as_str())
            .unwrap_or("")
    }

    /// 取（必要时扩展）指定分页信息
    pub fn page_mut(&mut self, page: usize) -> &mut SoundboardPage {
        while self.soundboard_pages.len() <= page {
            self.soundboard_pages.push(SoundboardPage::default());
        }
        &mut self.soundboard_pages[page]
    }

    /// 分页总数（至少 1 页，始终保留一个尾部空白页用于拖放落位）
    pub fn soundboard_page_count(&self) -> usize {
        self.soundboard_slot_count() / 9 + 1
    }

    /// 规范化音效板槽位：保留已有且不冲突的槽位，为缺失/重复的条目分配最小空闲槽位
    pub fn normalize_soundboard_slots(&mut self) {
        let mut used: HashSet<usize> = HashSet::new();
        let mut need_assign: Vec<usize> = Vec::new();
        for (i, item) in self.soundboard.iter_mut().enumerate() {
            match item.soundboard_slot {
                Some(s) if !used.contains(&s) => {
                    used.insert(s);
                }
                _ => need_assign.push(i),
            }
        }
        let mut next = 0usize;
        for i in need_assign {
            while used.contains(&next) {
                next += 1;
            }
            self.soundboard[i].soundboard_slot = Some(next);
            used.insert(next);
        }
    }

    /// 查找指定槽位上的音效
    pub fn sfx_at_slot(&self, slot: usize) -> Option<&TrackItem> {
        self.soundboard
            .iter()
            .find(|t| t.soundboard_slot == Some(slot))
    }

    /// 当前最小的空闲音效槽位
    pub fn next_free_soundboard_slot(&self) -> usize {
        let used: HashSet<usize> = self
            .soundboard
            .iter()
            .filter_map(|t| t.soundboard_slot)
            .collect();
        let mut slot = 0usize;
        while used.contains(&slot) {
            slot += 1;
        }
        slot
    }

    /// 音效板总槽位数（至少 1 格）
    pub fn soundboard_slot_count(&self) -> usize {
        self.soundboard
            .iter()
            .filter_map(|t| t.soundboard_slot)
            .max()
            .map(|m| m + 1)
            .unwrap_or(0)
    }

    /// 第 index 首播放结束后是否自动播放下一首
    ///
    /// 「覆盖上级」是父开关，「自动下一首」是子开关：
    /// - 父开关开启（`auto_next_override = Some(v)`）时由子开关 `auto_next` 决定（新 UI 中两者保持同步）；
    /// - 父开关关闭（`None`）时跟随音乐组 / 音乐列表的上级设置，子开关不生效。
    /// 解析某曲目自动下一首的生效值与来源（供播放逻辑与 UI 徽章共用）
    pub fn resolve_auto_next(&self, index: usize) -> Option<(bool, AutoNextSource)> {
        let item = self.playlist.get(index)?;
        match item.auto_next_mode_effective() {
            AutoNextMode::ManualOn => Some((true, AutoNextSource::Manual)),
            AutoNextMode::ManualOff => Some((false, AutoNextSource::Manual)),
            AutoNextMode::Inherit => match item.group_id {
                Some(gid) => {
                    let next_in_group = self
                        .playlist
                        .get(index + 1)
                        .map(|t| t.group_id == Some(gid))
                        .unwrap_or(false);
                    if next_in_group {
                        // 组内还有下一首：继承组内自动下一首
                        let v = self
                            .groups
                            .iter()
                            .find(|g| g.id == gid)
                            .map(|g| g.auto_next)
                            .unwrap_or(true);
                        Some((v, AutoNextSource::Group))
                    } else {
                        // 组内最后一首：继承列表级自动下一组
                        Some((self.auto_next_group, AutoNextSource::List))
                    }
                }
                // 不在音乐组内的歌曲：继承列表级自动下一首
                None => Some((self.auto_next_tracks, AutoNextSource::List)),
            },
        }
    }

    pub fn should_auto_next(&self, index: usize) -> bool {
        self.resolve_auto_next(index)
            .map(|(v, _)| v)
            .unwrap_or(false)
    }
}

/// 项目存储方式
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "kind")]
pub enum ProjectStorage {
    /// 旧数据 / 未指定（仅保存在全局配置中）
    #[default]
    Internal,
    /// 文件模式：项目保存为单个 JSON 文件，音频引用原位置
    File { path: String },
    /// 文件夹模式：项目保存到文件夹，添加的音频会复制到该文件夹内
    Folder { dir: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub programs: Vec<Program>,
    #[serde(default)]
    pub storage: ProjectStorage,
}

impl Project {
    pub fn new(id: u64, name: String, storage: ProjectStorage) -> Self {
        Self {
            id,
            name,
            programs: Vec::new(),
            storage,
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
    /// 文件修改时间（Unix 秒，用于增量扫描）
    #[serde(default)]
    pub mtime: u64,
    /// 年份（从元数据解析）
    #[serde(default)]
    pub year: Option<u32>,
    /// 评分 0-5（手动设置）
    #[serde(default)]
    pub rating: u8,
    /// 播放次数
    #[serde(default)]
    pub play_count: u32,
    /// 最近播放时间（Unix 秒）
    #[serde(default)]
    pub last_played: u64,
}

/// 音乐库智能列表（P2-M8）
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmartList {
    All,
    RecentlyAdded { days: u32 },
    MostPlayed,
    HighlyRated { min: u8 },
    Unrated,
    ByArtist(String),
    ByAlbum(String),
    ByYear(u32),
    ByFolder(String),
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

/// 可配置的快捷键（字符串形如 "Space"、"Ctrl+O"、"ArrowUp"、"[", "F1"；空字符串表示禁用）
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HotkeyConfig {
    #[serde(default = "hk_play_pause")]
    pub play_pause: String,
    #[serde(default)]
    pub stop: String,
    #[serde(default = "hk_prev_track")]
    pub prev_track: String,
    #[serde(default = "hk_next_track")]
    pub next_track: String,
    #[serde(default = "hk_add_files")]
    pub add_files: String,
    #[serde(default = "hk_page_prev")]
    pub sfx_page_prev: String,
    #[serde(default = "hk_page_next")]
    pub sfx_page_next: String,
    #[serde(default = "hk_region_start")]
    pub region_start_to_playhead: String,
    #[serde(default = "hk_region_end")]
    pub region_end_to_playhead: String,
}

fn hk_play_pause() -> String {
    "Space".into()
}
fn hk_prev_track() -> String {
    "ArrowLeft".into()
}
fn hk_next_track() -> String {
    "ArrowRight".into()
}
fn hk_add_files() -> String {
    "Ctrl+O".into()
}
fn hk_page_prev() -> String {
    "ArrowUp".into()
}
fn hk_page_next() -> String {
    "ArrowDown".into()
}
fn hk_region_start() -> String {
    "[".into()
}
fn hk_region_end() -> String {
    "]".into()
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            play_pause: hk_play_pause(),
            stop: String::new(),
            prev_track: hk_prev_track(),
            next_track: hk_next_track(),
            add_files: hk_add_files(),
            sfx_page_prev: hk_page_prev(),
            sfx_page_next: hk_page_next(),
            region_start_to_playhead: hk_region_start(),
            region_end_to_playhead: hk_region_end(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub theme: ThemeMode,
    /// 界面语言 code（JSON 自带语言名，动态发现）
    #[serde(default = "default_language")]
    pub language: Language,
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
    /// 音频输出设备名称（None 表示系统默认设备）
    #[serde(default)]
    pub audio_device: Option<String>,
    /// 是否启用数字键 1-9（含小键盘）触发当前页音效
    #[serde(default)]
    pub sfx_keys_enabled: bool,
    /// 远程控制：OSC 接收开关
    #[serde(default)]
    pub osc_enabled: bool,
    /// OSC 接收端口（UDP）
    #[serde(default = "default_osc_port")]
    pub osc_port: u16,
    /// OSC 事件输出目标主机（空表示不发送）
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub osc_send_host: String,
    /// OSC 事件输出端口
    #[serde(default = "default_osc_send_port")]
    pub osc_send_port: u16,
    /// 远程控制：MIDI 输入开关
    #[serde(default)]
    pub midi_enabled: bool,
    /// MIDI 输入设备名（空表示第一个可用设备）
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub midi_device: String,
    /// 播放器随机播放
    #[serde(default)]
    pub player_shuffle: bool,
    /// 播放器交叉淡化时长（秒；0 = 无缝 gapless，>0 = 淡入淡出重叠）
    #[serde(default)]
    pub player_crossfade_sec: f32,
    /// 播放器重复模式
    #[serde(default)]
    pub player_repeat: RepeatMode,
    #[serde(default)]
    pub hotkeys: HotkeyConfig,
    /// 是否已完成初次启动引导
    #[serde(default)]
    pub onboarded: bool,
    /// 最近打开的项目 id（按最近使用排序）
    #[serde(default)]
    pub recent_projects: Vec<u64>,
    /// 修改后自动保存
    #[serde(default = "default_true")]
    pub auto_save: bool,
    /// 总均衡器（作用于最终混音输出）
    #[serde(default)]
    pub master_eq: EqSettings,
    /// 音效播放时自动压低音乐音量
    #[serde(default = "default_true")]
    pub auto_duck: bool,
    /// 自动压低音乐幅度（0..1，表示音乐音量被降低的比例）
    #[serde(default = "default_duck_amount")]
    pub duck_amount: f32,
    /// 自动音量压制（限幅）：音量过大时自动限制，避免削波
    #[serde(default = "default_true")]
    pub auto_limit: bool,
    /// 自动压制阈值（dB，-24 ~ 0）
    #[serde(default = "default_limit_db")]
    pub limit_threshold_db: f32,
    /// 手动闪避触发方式（长按 / 短按切换）
    #[serde(default)]
    pub duck_mode: DuckMode,
    /// 闪避侧链触发阈值（dB，音效电平超过该值才自动闪避）
    #[serde(default = "default_duck_threshold_db")]
    pub duck_threshold_db: f32,
    /// 闪避进入时间（ms）
    #[serde(default = "default_duck_attack_ms")]
    pub duck_attack_ms: f32,
    /// 闪避恢复时间（ms）
    #[serde(default = "default_duck_release_ms")]
    pub duck_release_ms: f32,
    /// 闪避保持时间（ms，触发消失后继续保持压低）
    #[serde(default)]
    pub duck_hold_ms: f32,
    /// 闪避侧链源（音效 / 手动 / 两者）
    #[serde(default)]
    pub duck_sidechain: DuckSidechain,
    /// 限幅器启动时间（ms，0 = 瞬时压制）
    #[serde(default)]
    pub limiter_attack_ms: f32,
    /// 限幅器释放时间（ms）
    #[serde(default = "default_limiter_release_ms")]
    pub limiter_release_ms: f32,
    /// 电平表峰值保持时间（ms）
    #[serde(default = "default_peak_hold_ms")]
    pub meter_peak_hold_ms: f32,
    /// 播放器模式启用 ReplayGain（读取曲目增益标签并做峰值保护）
    #[serde(default)]
    pub replay_gain_enabled: bool,
    /// 上次关闭时的窗口位置（外框左上角，逻辑点）
    #[serde(default)]
    pub window_pos: Option<[f32; 2]>,
    /// 上次关闭时的窗口大小（内容区宽高，逻辑点）
    #[serde(default)]
    pub window_size: Option<[f32; 2]>,
    /// 上次关闭时是否处于最大化
    #[serde(default)]
    pub window_maximized: bool,
    /// 混音器：音乐通道静音
    #[serde(default)]
    pub music_muted: bool,
    /// 混音器：音效通道静音
    #[serde(default)]
    pub sfx_muted: bool,
    /// 混音器：总输出静音
    #[serde(default)]
    pub master_muted: bool,
    /// 混音器：独奏音乐（音效通道自动静音）
    #[serde(default)]
    pub music_solo: bool,
    /// 混音器：独奏音效（音乐通道自动静音）
    #[serde(default)]
    pub sfx_solo: bool,
    /// 播放器队列表格隐藏列位掩码（1 艺术家 / 2 专辑 / 4 时长 / 8 音量 / 16 循环）
    #[serde(default)]
    pub queue_hidden_cols: u16,
    /// 音乐库表格隐藏列位掩码（1 艺术家 / 2 专辑 / 4 时长 / 8 文件夹）
    #[serde(default)]
    pub lib_hidden_cols: u16,
    /// 演出锁：锁定后禁止编辑（仅允许播放 / 音效 / 闪避 / GO）
    #[serde(default)]
    pub performance_lock: bool,
    /// 底栏折叠为紧凑传输条
    #[serde(default)]
    pub transport_collapsed: bool,
    /// 播放器模式属性检查器停靠位置
    #[serde(default)]
    pub props_dock: PropsDock,
    /// 属性检查器停靠右侧时的宽度（逻辑点）
    #[serde(default = "default_props_width")]
    pub props_width: f32,
    /// 属性检查器停靠底部时的高度（逻辑点）
    #[serde(default = "default_props_bottom_height")]
    pub props_bottom_height: f32,
    /// 属性检查器是否折叠为细条
    #[serde(default)]
    pub props_collapsed: bool,
    /// 是否显示歌词条（播放器/项目模式底部）
    #[serde(default = "default_true")]
    pub lyrics_panel_visible: bool,
    /// 歌词条是否启用逐字高亮
    #[serde(default = "default_true")]
    pub lyrics_karaoke: bool,
    /// vMix GT 字幕推送配置（P3-M10）
    #[serde(default)]
    pub vmix: VmixConfig,
    /// 设置中心上次打开的分类（P3-M11）
    #[serde(default)]
    pub settings_last_category: u8,
    /// 是否启用界面过渡动画（P3-M12）
    #[serde(default = "default_true")]
    pub animation_enabled: bool,
    /// 减少动态效果（无障碍/低性能模式；开启后动画立即完成）
    #[serde(default)]
    pub reduced_motion: bool,
}

/// vMix GT 字幕推送配置
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VmixConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_vmix_host")]
    pub host: String,
    #[serde(default = "default_vmix_port")]
    pub port: u16,
    #[serde(default = "default_vmix_input")]
    pub input: String,
    #[serde(default = "default_vmix_now_field")]
    pub now_field: String,
    #[serde(default = "default_vmix_lyric_field")]
    pub lyric_field: String,
    #[serde(default)]
    pub use_tcp: bool,
    #[serde(default = "default_true")]
    pub clear_on_stop: bool,
}

fn default_vmix_host() -> String { "127.0.0.1".into() }
fn default_vmix_port() -> u16 { 8088 }
fn default_vmix_input() -> String { "GT Title".into() }
fn default_vmix_now_field() -> String { "NowPlaying".into() }
fn default_vmix_lyric_field() -> String { "Lyric".into() }

impl Default for VmixConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            host: default_vmix_host(),
            port: default_vmix_port(),
            input: default_vmix_input(),
            now_field: default_vmix_now_field(),
            lyric_field: default_vmix_lyric_field(),
            use_tcp: false,
            clear_on_stop: true,
        }
    }
}

fn default_language() -> Language { DEFAULT_LANGUAGE.to_string() }

fn default_props_width() -> f32 {
    324.0
}

fn default_props_bottom_height() -> f32 {
    240.0
}

fn default_osc_port() -> u16 {
    9000
}
fn default_osc_send_port() -> u16 {
    9001
}

fn default_duck_amount() -> f32 {
    0.6
}

fn default_duck_threshold_db() -> f32 {
    -60.0
}

fn default_duck_attack_ms() -> f32 {
    80.0
}

fn default_duck_release_ms() -> f32 {
    350.0
}

fn default_limiter_release_ms() -> f32 {
    50.0
}

fn default_peak_hold_ms() -> f32 {
    1200.0
}

fn default_limit_db() -> f32 {
    -1.0
}

fn default_volume() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

fn default_repeat() -> u32 {
    1
}

fn default_master_volume() -> f32 {
    0.85
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            language: default_language(),
            master_volume: 0.85,
            music_volume: 1.0,
            sfx_volume: 1.0,
            last_mode: AppMode::Project,
            last_project_id: None,
            last_program_id: None,
            audio_device: None,
            sfx_keys_enabled: true,
            osc_enabled: false,
            osc_port: default_osc_port(),
            osc_send_host: String::new(),
            osc_send_port: default_osc_send_port(),
            midi_enabled: false,
            midi_device: String::new(),
            player_shuffle: false,
            player_crossfade_sec: 0.0,
            player_repeat: RepeatMode::Off,
            hotkeys: HotkeyConfig::default(),
            onboarded: false,
            recent_projects: Vec::new(),
            auto_save: true,
            master_eq: EqSettings::default(),
            auto_duck: true,
            duck_amount: default_duck_amount(),
            auto_limit: true,
            limit_threshold_db: default_limit_db(),
            duck_mode: DuckMode::Toggle,
            duck_threshold_db: default_duck_threshold_db(),
            duck_attack_ms: default_duck_attack_ms(),
            duck_release_ms: default_duck_release_ms(),
            duck_hold_ms: 0.0,
            duck_sidechain: DuckSidechain::Both,
            limiter_attack_ms: 0.0,
            limiter_release_ms: default_limiter_release_ms(),
            meter_peak_hold_ms: default_peak_hold_ms(),
            replay_gain_enabled: false,
            window_pos: None,
            window_size: None,
            window_maximized: false,
            music_muted: false,
            sfx_muted: false,
            master_muted: false,
            music_solo: false,
            sfx_solo: false,
            queue_hidden_cols: 0,
            lib_hidden_cols: 0,
            performance_lock: false,
            transport_collapsed: false,
            props_dock: PropsDock::Right,
            props_width: default_props_width(),
            props_bottom_height: default_props_bottom_height(),
            props_collapsed: false,
            lyrics_panel_visible: true,
            lyrics_karaoke: true,
            vmix: VmixConfig::default(),
            settings_last_category: 0,
            animation_enabled: true,
            reduced_motion: false,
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
    fn lyrics_fields_legacy_and_roundtrip() {
        // 旧数据缺歌词字段时按默认加载
        let old = r#"{"id":1,"title":"旧曲","path":"a.mp3"}"#;
        let item: TrackItem = serde_json::from_str(old).unwrap();
        assert!(item.lyrics.is_empty());
        assert!(item.lyrics_source_path.is_empty());
        assert_eq!(item.lyrics_offset_ms, 0);

        // 带歌词的数据往返
        let mut t = TrackItem::new(2, PathBuf::from("b.mp3"));
        t.lyrics.push(LyricLine::new(1.5, "第一行".into()));
        t.lyrics[0].char_times = vec![1.5, 1.7];
        t.lyrics_offset_ms = -200;
        let json = serde_json::to_string(&t).unwrap();
        let back: TrackItem = serde_json::from_str(&json).unwrap();
        assert_eq!(back.lyrics.len(), 1);
        assert_eq!(back.lyrics[0].char_times, vec![1.5, 1.7]);
        assert_eq!(back.lyrics_offset_ms, -200);

        // 设置缺字段时歌词开关默认开启
        let settings: AppSettings = serde_json::from_str("{}").unwrap();
        assert!(settings.lyrics_panel_visible);
        assert!(settings.lyrics_karaoke);
    }

    #[test]
    fn lyric_line_even_split() {
        let mut line = LyricLine::new(0.0, "abcd".into());
        line.even_split(Some(4.0));
        assert_eq!(line.char_count(), 4);
        assert_eq!(line.char_times, vec![0.0, 1.0, 2.0, 3.0]);
    }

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
        let mut project = Project::new(
            pid,
            "演出 A".into(),
            ProjectStorage::Folder {
                dir: "D:/shows/a".into(),
            },
        );
        let mut program = Program::new(gid, "开场".into());
        program.hotkey = Some("F1".into());
        let mut item = TrackItem::new(tid, PathBuf::from("C:/music/a.flac"));
        item.gain_db = -3.5;
        item.eq.enabled = true;
        item.eq.bands_db[2] = 4.0;
        item.repeat_count = 3;
        program.playlist.push(item);
        project.programs.push(program);
        data.projects.push(project);

        let json = serde_json::to_string(&data).unwrap();
        let back: AppData = serde_json::from_str(&json).unwrap();
        assert_eq!(back.projects.len(), 1);
        let proj = &back.projects[0];
        assert_eq!(
            proj.storage,
            ProjectStorage::Folder {
                dir: "D:/shows/a".into()
            }
        );
        assert_eq!(proj.programs[0].hotkey.as_deref(), Some("F1"));
        let t = &proj.programs[0].playlist[0];
        assert_eq!(t.gain_db, -3.5);
        assert_eq!(t.eq.bands_db[2], 4.0);
        assert_eq!(t.repeat_count, 3);
        assert!(back.find_track(tid).is_some());
    }

    #[test]
    fn missing_fields_use_defaults() {
        let json = r#"{"projects":[{"id":1,"name":"P","programs":[{"id":2,"name":"G","playlist":[{"id":3,"title":"t","path":"x.wav"}]}]}]}"#;
        let data: AppData = serde_json::from_str(json).unwrap();
        let t = &data.projects[0].programs[0].playlist[0];
        assert_eq!(t.eq.bands_db, [0.0; 10]);
        assert_eq!(t.repeat_count, 1);
        assert_eq!(data.projects[0].storage, ProjectStorage::Internal);
        assert!(data.projects[0].programs[0].hotkey.is_none());
        assert_eq!(data.settings.master_volume, 0.85);
        assert_eq!(data.settings.music_volume, 1.0);
        assert!(data.settings.sfx_keys_enabled);
        assert!(!data.settings.osc_enabled);
        assert_eq!(data.settings.osc_port, 9000);
        assert_eq!(data.settings.osc_send_port, 9001);
        assert!(!data.settings.midi_enabled);
        assert!(!data.settings.player_shuffle);
        assert_eq!(data.settings.player_repeat, RepeatMode::Off);
        assert_eq!(data.settings.hotkeys.play_pause, "Space");
        assert_eq!(data.settings.hotkeys.sfx_page_next, "ArrowDown");
        assert_eq!(data.settings.hotkeys.prev_track, "ArrowLeft");
        assert_eq!(data.settings.hotkeys.next_track, "ArrowRight");
        assert!(data.settings.auto_save);
        assert!(!data.settings.onboarded);
        assert!(data.settings.auto_duck);
        assert!((data.settings.duck_amount - 0.6).abs() < 1e-6);
        assert!(data.settings.auto_limit);
        assert!((data.settings.limit_threshold_db + 1.0).abs() < 1e-6);
        assert_eq!(data.settings.duck_mode, DuckMode::Toggle);
        assert!(!data.settings.window_maximized);
        assert!(!data.settings.master_eq.enabled);
        // P0 布局设置：旧数据无这些字段时取默认值
        assert!(!data.settings.transport_collapsed);
        assert_eq!(data.settings.props_dock, PropsDock::Right);
        assert!((data.settings.props_width - 324.0).abs() < 1e-6);
        assert!((data.settings.props_bottom_height - 240.0).abs() < 1e-6);
        assert!(!data.settings.props_collapsed);
        // P1 音效 cue 字段：旧数据默认值
        assert_eq!(t.sfx_trigger, SfxTriggerMode::Toggle);
        assert_eq!(t.effective_sfx_trigger(), SfxTriggerMode::Toggle);
        assert_eq!(t.sfx_route, SfxRoute::Sfx);
        assert_eq!(t.cue_color, CueColor::None);
        assert!(t.cue_notes.is_empty());
        assert!(data.projects[0].programs[0].soundboard_pages.is_empty());
        // 自动下一首三态：旧数据缺字段时为 None，按旧开关解析为「跟随上级」
        assert_eq!(t.auto_next_mode, None);
        assert_eq!(t.auto_next_mode_effective(), AutoNextMode::Inherit);
        assert_eq!(
            data.projects[0].programs[0].resolve_auto_next(0),
            Some((true, AutoNextSource::List))
        );
        // 单曲按钮绑定 / ReplayGain 字段默认
        assert_eq!(t.hotkey, None);
        assert_eq!(t.replay_gain_db, None);
        assert_eq!(t.replay_peak, None);
        assert!(!data.settings.replay_gain_enabled);
        // P1-M7 音频参数默认值
        assert!((data.settings.duck_threshold_db + 60.0).abs() < 1e-6);
        assert!((data.settings.duck_attack_ms - 80.0).abs() < 1e-6);
        assert!((data.settings.duck_release_ms - 350.0).abs() < 1e-6);
        assert!((data.settings.duck_hold_ms - 0.0).abs() < 1e-6);
        assert_eq!(data.settings.duck_sidechain, DuckSidechain::Both);
        assert!((data.settings.limiter_attack_ms - 0.0).abs() < 1e-6);
        assert!((data.settings.limiter_release_ms - 50.0).abs() < 1e-6);
        assert!((data.settings.meter_peak_hold_ms - 1200.0).abs() < 1e-6);
    }

    #[test]
    fn track_hotkey_and_replay_gain_serde_roundtrip() {
        let mut t = TrackItem::new(7, PathBuf::from("song.flac"));
        t.hotkey = Some("F6".into());
        t.replay_gain_db = Some(-6.25);
        t.replay_peak = Some(0.987);
        let json = serde_json::to_string(&t).unwrap();
        assert!(json.contains("\"hotkey\":\"F6\""));
        assert!(json.contains("\"replay_gain_db\":-6.25"));
        let back: TrackItem = serde_json::from_str(&json).unwrap();
        assert_eq!(back, t);
        // 旧数据缺字段时 None
        let old: TrackItem =
            serde_json::from_str(r#"{"id":1,"title":"a","path":"a.wav"}"#).unwrap();
        assert_eq!(old.hotkey, None);
        assert_eq!(old.replay_gain_db, None);
        // 侧链源序列化名称
        let mut d = AppData::default();
        d.settings.duck_sidechain = DuckSidechain::Sfx;
        let s = serde_json::to_string(&d).unwrap();
        assert!(s.contains("\"duck_sidechain\":\"sfx\""));
        let d2: AppData = serde_json::from_str(&s).unwrap();
        assert_eq!(d2.settings.duck_sidechain, DuckSidechain::Sfx);
        assert_eq!(DuckSidechain::from_u8(2), DuckSidechain::Manual);
    }

    #[test]
    fn sfx_cue_trigger_modes_and_serde() {
        // 六种触发模式标签互不相同且提示非空
        let mut labels = std::collections::HashSet::new();
        for m in SfxTriggerMode::ALL {
            assert!(labels.insert(m.label()), "重复标签：{}", m.label());
            assert!(!m.short().is_empty());
            assert!(!m.hint().is_empty());
        }
        let mut item = TrackItem::new(9, PathBuf::from("sfx.wav"));
        // 默认触发模式为「切换」
        assert_eq!(item.sfx_trigger, SfxTriggerMode::Toggle);
        assert_eq!(item.effective_sfx_trigger(), SfxTriggerMode::Toggle);
        // 旧数据仅设置 loop_track=true 时按循环处理
        item.loop_track = true;
        assert_eq!(item.effective_sfx_trigger(), SfxTriggerMode::Loop);
        item.loop_track = false;
        // 新接口同步旧字段
        item.set_sfx_trigger(SfxTriggerMode::Hold);
        assert!(!item.loop_track);
        assert_eq!(item.effective_sfx_trigger(), SfxTriggerMode::Hold);
        item.set_sfx_trigger(SfxTriggerMode::Loop);
        assert!(item.loop_track);
        item.sfx_route = SfxRoute::Music;
        item.cue_color = CueColor::Purple;
        item.cue_notes = "主持人入场".into();
        let json = serde_json::to_string(&item).unwrap();
        assert!(json.contains("\"sfx_trigger\":\"loop\""));
        assert!(json.contains("\"sfx_route\":\"music\""));
        assert!(json.contains("\"cue_color\":\"purple\""));
        let back: TrackItem = serde_json::from_str(&json).unwrap();
        assert_eq!(back, item);
        // 颜色表：除 None 外都应有 RGB 值
        for c in CueColor::ALL {
            assert_eq!(c.rgb().is_none(), c == CueColor::None, "{}", c.label());
        }
        assert_eq!(SfxRoute::from_u8(1), SfxRoute::Music);
        assert_eq!(SfxRoute::from_u8(0), SfxRoute::Sfx);
    }

    #[test]
    fn soundboard_page_meta_helpers() {
        let mut prog = Program::new(1, "P".into());
        assert_eq!(prog.page_name(0), "第 1 页");
        assert_eq!(prog.page_color(0), CueColor::None);
        assert_eq!(prog.page_notes(0), "");
        assert_eq!(prog.soundboard_page_count(), 1);
        prog.page_mut(1).name = " 伴奏页 ".into();
        prog.page_mut(1).color = CueColor::Cyan;
        prog.page_mut(1).notes = "签约前播放".into();
        assert_eq!(prog.page_name(1), "伴奏页");
        assert_eq!(prog.page_color(1), CueColor::Cyan);
        assert_eq!(prog.page_notes(1), "签约前播放");
        let mut t = TrackItem::new(5, PathBuf::from("x.wav"));
        t.soundboard_slot = Some(9);
        prog.soundboard.push(t);
        // 槽位 9 在第 2 页，且始终保留一个尾部空白页
        assert_eq!(prog.soundboard_page_count(), 2);
        // 分页信息随节目序列化
        let json = serde_json::to_string(&prog).unwrap();
        let back: Program = serde_json::from_str(&json).unwrap();
        assert_eq!(back.page_name(1), "伴奏页");
        assert_eq!(back.page_notes(1), "签约前播放");
    }

    #[test]
    fn soundboard_slots_normalize() {
        let mut prog = Program::new(1, "P".into());
        let mut a = TrackItem::new(10, PathBuf::from("a.wav"));
        a.soundboard_slot = Some(4);
        let mut b = TrackItem::new(11, PathBuf::from("b.wav"));
        b.soundboard_slot = Some(4); // 冲突
        let c = TrackItem::new(12, PathBuf::from("c.wav")); // 缺失
        prog.soundboard.push(a);
        prog.soundboard.push(b);
        prog.soundboard.push(c);
        prog.normalize_soundboard_slots();
        assert_eq!(prog.soundboard[0].soundboard_slot, Some(4));
        assert_eq!(prog.soundboard[1].soundboard_slot, Some(0));
        assert_eq!(prog.soundboard[2].soundboard_slot, Some(1));
        assert_eq!(prog.next_free_soundboard_slot(), 2);
        assert_eq!(prog.soundboard_slot_count(), 5);
        assert_eq!(prog.sfx_at_slot(4).map(|t| t.id), Some(10));
        assert!(prog.sfx_at_slot(2).is_none());
    }

    #[test]
    fn auto_next_logic() {
        let mut prog = Program::new(1, "P".into());
        prog.groups.push(MusicGroup {
            id: 100,
            name: "G1".into(),
            auto_next: false,
            gain_db: 0.0,
            ..Default::default()
        });
        let mk = |id: u64, group: Option<u64>| {
            let mut t = TrackItem::new(id, PathBuf::from("x.wav"));
            t.group_id = group;
            t
        };
        prog.playlist.push(mk(1, None));
        prog.playlist.push(mk(2, Some(100)));
        prog.playlist.push(mk(3, Some(100)));
        prog.playlist.push(mk(4, None));
        // 未开启「覆盖上级」：组内跟随组开关，组外跟随列表「自动下一首」，组末跟随「自动下一组」
        assert!(prog.should_auto_next(0));
        assert!(!prog.should_auto_next(1));
        assert!(prog.should_auto_next(2));
        prog.auto_next_group = false;
        // 组末关闭自动下一组，但不影响组外歌曲的自动下一首
        assert!(prog.should_auto_next(0));
        assert!(!prog.should_auto_next(2));
        prog.auto_next_tracks = false;
        assert!(!prog.should_auto_next(0));
        prog.auto_next_tracks = true;
        // 子开关在未覆盖时不生效
        prog.playlist[0].auto_next = false;
        prog.playlist[0].auto_next_override = None;
        assert!(prog.should_auto_next(0));
        prog.auto_next_tracks = false;
        assert!(!prog.should_auto_next(0));
        prog.auto_next_tracks = true;
        // 开启「覆盖上级」后由子开关决定（父开关为父，子开关为子）
        prog.playlist[1].auto_next_override = Some(true);
        assert!(prog.should_auto_next(1));
        prog.playlist[1].auto_next = false;
        assert!(!prog.should_auto_next(1));
        prog.playlist[1].auto_next = true;
        prog.playlist[1].auto_next_override = Some(false);
        assert!(!prog.should_auto_next(1));
        // 强制开启覆盖后即使列表关闭也自动下一首
        prog.playlist[3].auto_next = true;
        prog.playlist[3].auto_next_override = Some(true);
        assert!(prog.should_auto_next(3));
        prog.playlist[3].auto_next = false;
        assert!(!prog.should_auto_next(3));
    }

    #[test]
    fn auto_next_three_state_badges_and_legacy() {
        // 组内自动下一首关闭；组末自动下一组开；组外自动下一首关
        let mut prog = Program::new(1, "P".into());
        prog.groups.push(MusicGroup {
            id: 100,
            name: "G1".into(),
            auto_next: false,
            gain_db: 0.0,
            ..Default::default()
        });
        prog.auto_next_group = true;
        prog.auto_next_tracks = false;
        let mk = |id: u64, group: Option<u64>| {
            let mut t = TrackItem::new(id, PathBuf::from("x.wav"));
            t.group_id = group;
            t
        };
        prog.playlist.push(mk(1, None)); // 组外
        prog.playlist.push(mk(2, Some(100))); // 组内（后面还有组内曲目）
        prog.playlist.push(mk(3, Some(100))); // 组末
        // 默认三态：跟随上级，来源分别解析为 列表 / 组 / 列表
        assert_eq!(
            prog.resolve_auto_next(0),
            Some((false, AutoNextSource::List))
        );
        assert_eq!(
            prog.resolve_auto_next(1),
            Some((false, AutoNextSource::Group))
        );
        assert_eq!(
            prog.resolve_auto_next(2),
            Some((true, AutoNextSource::List))
        );
        assert_eq!(prog.should_auto_next(0), false);
        assert_eq!(prog.should_auto_next(1), false);
        assert_eq!(prog.should_auto_next(2), true);
        // 手动覆盖：开 / 关 覆盖上级并同步兼容字段
        prog.playlist[0].set_auto_next_mode(AutoNextMode::ManualOn);
        assert_eq!(
            prog.resolve_auto_next(0),
            Some((true, AutoNextSource::Manual))
        );
        assert!(prog.playlist[0].auto_next);
        assert_eq!(prog.playlist[0].auto_next_override, Some(true));
        assert_eq!(prog.playlist[0].auto_next_mode, Some(AutoNextMode::ManualOn));
        prog.playlist[1].set_auto_next_mode(AutoNextMode::ManualOff);
        assert_eq!(
            prog.resolve_auto_next(1),
            Some((false, AutoNextSource::Manual))
        );
        assert!(!prog.playlist[1].auto_next);
        assert_eq!(prog.playlist[1].auto_next_override, Some(false));
        // 恢复跟随上级：兼容字段回到 None / true
        prog.playlist[0].set_auto_next_mode(AutoNextMode::Inherit);
        assert_eq!(prog.playlist[0].auto_next_override, None);
        assert!(prog.playlist[0].auto_next);
        assert_eq!(
            prog.resolve_auto_next(0),
            Some((false, AutoNextSource::List))
        );
        // 旧数据（无 auto_next_mode）：override Some(true)/Some(false) 映射为手动开/关，None 跟随上级
        let legacy_on: TrackItem = serde_json::from_str(
            r#"{"id":1,"title":"a","path":"a.wav","auto_next":true,"auto_next_override":true}"#,
        )
        .unwrap();
        assert_eq!(legacy_on.auto_next_mode, None);
        assert_eq!(legacy_on.auto_next_mode_effective(), AutoNextMode::ManualOn);
        let legacy_off: TrackItem = serde_json::from_str(
            r#"{"id":2,"title":"b","path":"b.wav","auto_next":false,"auto_next_override":false}"#,
        )
        .unwrap();
        assert_eq!(legacy_off.auto_next_mode_effective(), AutoNextMode::ManualOff);
        let legacy_follow: TrackItem = serde_json::from_str(
            r#"{"id":3,"title":"c","path":"c.wav","auto_next":false}"#,
        )
        .unwrap();
        assert_eq!(legacy_follow.auto_next_mode_effective(), AutoNextMode::Inherit);
        // 新三态字段序列化名称稳定
        let mut t = TrackItem::new(1, PathBuf::from("x.wav"));
        t.set_auto_next_mode(AutoNextMode::ManualOff);
        let json = serde_json::to_string(&t).unwrap();
        assert!(json.contains("\"auto_next_mode\":\"manual_off\""));
        let back: TrackItem = serde_json::from_str(&json).unwrap();
        assert_eq!(back, t);
    }

    #[test]
    fn project_storage_serde() {
        let file = ProjectStorage::File {
            path: "C:/shows/a.json".into(),
        };
        let json = serde_json::to_string(&file).unwrap();
        let back: ProjectStorage = serde_json::from_str(&json).unwrap();
        assert_eq!(file, back);
        let internal = ProjectStorage::Internal;
        let json = serde_json::to_string(&internal).unwrap();
        let back: ProjectStorage = serde_json::from_str(&json).unwrap();
        assert_eq!(back, ProjectStorage::Internal);
    }

    #[test]
    fn group_m13_fields_legacy_and_audible() {
        // 旧数据只有 id/name/auto_next/gain_db
        let old: MusicGroup = serde_json::from_str(
            r#"{"id":7,"name":"暖场","auto_next":false,"gain_db":2.5}"#,
        ).unwrap();
        assert_eq!(old.play_mode, GroupPlayMode::Normal);
        assert_eq!(old.repeat, 1);
        assert!(!old.muted && !old.solo);
        assert!(old.eq.bands_db.iter().all(|b| *b == 0.0));
        assert_eq!(old.eq_mode, TrackEqMode::Additive);
        let mut g = MusicGroup::new(8, "组".into());
        g.color = "#4aa3df".into();
        g.play_mode = GroupPlayMode::LoopGroup;
        g.repeat = 3;
        g.solo = true;
        g.eq.enabled = true;
        g.eq.set_preset(&EQ_PRESETS[0]);
        let json = serde_json::to_string(&g).unwrap();
        let back: MusicGroup = serde_json::from_str(&json).unwrap();
        assert_eq!(back, g);
        assert_eq!(back.play_mode, GroupPlayMode::LoopGroup);
        assert_eq!(back.repeat, 3);
        assert!(back.audible(true)); // 独奏组在独奏时 audible
        let mut other = MusicGroup::new(9, "他".into());
        assert!(!other.audible(true)); // 非独奏组被压掉
        assert!(other.audible(false)); // 无独奏时正常
        other.muted = true;
        assert!(!other.audible(false));
    }

    #[test]
    fn player_repeat_mode_and_shuffle_defaults() {
        let d = AppData::default();
        assert_eq!(d.settings.player_repeat, RepeatMode::Off);
        assert!(!d.settings.player_shuffle);
        // 旧数据缺字段时保持默认
        let legacy: AppSettings = serde_json::from_str(r#"{"theme":"Dark"}"#).unwrap();
        assert_eq!(legacy.player_repeat, RepeatMode::Off);
        assert!(!legacy.player_shuffle);
        // 序列化往返
        let mut s = AppSettings::default();
        s.player_repeat = RepeatMode::One;
        s.player_shuffle = true;
        let json = serde_json::to_string(&s).unwrap();
        let back: AppSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.player_repeat, RepeatMode::One);
        assert!(back.player_shuffle);
    }
}
