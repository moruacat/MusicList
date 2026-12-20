pub mod home;
pub mod i18n;
pub mod animation;
pub mod lyrics;
pub mod lyrics_ui;
pub mod vmix;
pub mod commands;
pub mod diag_log;
#[allow(dead_code)]
pub mod cue_bus;
pub mod history;
pub mod hotkeys;
pub mod integration;
pub mod player;
pub mod project;
pub mod remote;
pub mod rundown;
pub mod props;
pub mod scan;
pub mod settings;
pub mod sidebar;
pub mod soundboard;
pub mod table;
pub mod theme;
pub mod waveform_ui;
pub mod widgets;

use crate::app::i18n::trf;
use i18n::tr;
use crate::audio::decode::is_audio_file;
use crate::audio::engine::{AudioEngine, MusicStatus, SfxStatus};
use crate::controller::PlaybackController;
use crate::model::*;
use crate::persist;
use eframe::App;
use egui::{
    pos2, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, Response,
    RichText, Sense, Stroke, StrokeKind, Ui,
};
use scan::{ProbeMsg, ScanMsg, ScanState};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use sysinfo::{Pid, System};
use theme::Palette;
use widgets::*;

#[derive(Clone, Debug, PartialEq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub kind: ToastKind,
    pub text: String,
    pub until: Instant,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DialogAction {
    RenameProject(u64),
    NewProgram(u64),
    RenameProgram(u64, u64),
    RenameTrack(u64),
    NewGroup { project_id: u64, program_id: u64 },
    RenameGroup { project_id: u64, program_id: u64, group_id: u64 },
    RenameSfxPage { project_id: u64, program_id: u64, page: usize },
    EditSfxPageNotes { project_id: u64, program_id: u64, page: usize },
}

pub struct InputDialog {
    pub title: String,
    pub hint: String,
    pub value: String,
    pub action: DialogAction,
    pub focus: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ConfirmAction {
    DeleteProject(u64),
    DeleteProgram { project_id: u64, program_id: u64 },
    ClearPlaylist { project_id: u64, program_id: u64 },
    ClearQueue,
    RemoveFolder(String),
    ExitApp,
    UnlockPerformance,
    /// 导入节目单到指定项目（作为新节目追加）
    ImportRundown { project_id: u64, program: crate::model::Program },
}

pub struct ConfirmDialog {
    pub title: String,
    pub message: String,
    pub confirm_label: String,
    pub action: ConfirmAction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddTarget {
    Playlist,
    Soundboard,
    Queue,
}

/// 快捷键录制目标
#[derive(Clone, Debug, PartialEq)]
pub enum HotkeyTarget {
    PlayPause,
    Stop,
    PrevTrack,
    NextTrack,
    AddFiles,
    SfxPagePrev,
    SfxPageNext,
    RegionStart,
    RegionEnd,
    Program { project_id: u64, program_id: u64 },
    /// 音乐组快捷键（跳到该组并播放）
    Group { project_id: u64, program_id: u64, group_id: u64 },
    /// 单曲按钮绑定（属性面板）
    Track(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewProjectMode {
    File,
    Folder,
}

/// 新建项目对话框：必须选择存储位置
pub struct NewProjectDialog {
    pub name: String,
    pub mode: NewProjectMode,
    pub path: String,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DragSource {
    Playlist { project_id: u64, program_id: u64 },
    Soundboard { project_id: u64, program_id: u64 },
    Queue,
}

#[derive(Clone, Debug)]
pub struct DragState {
    pub source: DragSource,
    pub item_id: u64,
    pub label: String,
}

/// 各模式独立保存的曲目选择状态（切换模式不丢失选择）
#[derive(Clone, Default)]
pub struct SelectionSnapshot {
    pub item: Option<u64>,
    pub set: HashSet<u64>,
    pub anchor: Option<u64>,
}

/// 拖到播放列表时的音乐组归属提示
#[derive(Clone, Debug, PartialEq)]
pub enum GroupDropHint {
    /// 加入指定音乐组
    Join(u64),
    /// 移出音乐组（留在组外）
    Leave,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DropTarget {
    Playlist {
        project_id: u64,
        program_id: u64,
        index: usize,
        group_hint: Option<GroupDropHint>,
    },
    Soundboard {
        project_id: u64,
        program_id: u64,
        slot: usize,
    },
    Queue { index: usize },
}

/// 打开项目对话框（选择项目文件或包含 project.json 的文件夹）
pub struct OpenProjectDialog {
    pub error: Option<String>,
}

/// 时间轴上过近标记聚合后的悬浮选择列表
#[derive(Clone, Debug)]
pub struct MarkerPopup {
    pub item_id: u64,
    pub entries: Vec<(f64, String)>,
    pub pos: egui::Pos2,
    pub opened: Instant,
}

/// 音乐组属性编辑弹窗目标
#[derive(Clone, Copy, Debug)]
pub struct GroupProps {
    pub project_id: u64,
    pub program_id: u64,
    pub group_id: u64,
}

/// 崩溃恢复对话框：上次未正常退出时列出可恢复的备份
#[derive(Clone, Debug)]
pub struct RecoveryDialog {
    pub backups: Vec<(PathBuf, String)>,
    pub error: Option<String>,
}

/// 缺失文件条目（路径不存在的曲目）
#[derive(Clone, Debug)]
pub struct MissingEntry {
    pub item_id: u64,
    pub title: String,
    pub path: PathBuf,
    /// 所属位置描述，如「项目 / 节目 / 播放列表」
    pub location: String,
}

/// 缺失文件重链弹窗状态
pub struct MissingDialog {
    /// 自动查找结果：曲目 id -> 找到的同名文件路径
    pub found: HashMap<u64, PathBuf>,
    /// 自动查找进行中
    pub searching: bool,
    pub search_rx: Option<Receiver<Vec<(u64, PathBuf)>>>,
    pub error: Option<String>,
}

/// 自动化截图（由环境变量 MUSICLIST_SCREENSHOT 等触发，普通使用不会启用）
struct DebugShot {
    output: Option<PathBuf>,
    delay: Duration,
    start: Instant,
    requested: bool,
    done: bool,
}

pub struct MusicListApp {
    pub data: AppData,
    pub mode: AppMode,
    pub engine: Option<AudioEngine>,
    pub engine_error: Option<String>,
    pub controller: PlaybackController,
    pub p: Palette,
    applied_theme: ThemeMode,
    pub applied_language: Language,
    pub show_settings: bool,
    /// 设置中心搜索框（P3-M11）
    pub settings_search: String,
    /// 设置中心是否聚焦搜索框
    pub settings_search_focus: bool,
    /// 设置中心窄窗口导航是否临时展开
    pub settings_nav_expanded: bool,
    // 项目模式选择
    pub selected_project: Option<u64>,
    pub selected_program: Option<u64>,
    pub selected_item: Option<u64>,
    /// 多选集合（Ctrl / Shift 点击）
    pub selected_set: HashSet<u64>,
    /// Shift 连选的锚点
    pub select_anchor: Option<u64>,
    pub expanded_projects: HashSet<u64>,
    // 播放器模式选择
    pub selected_folder: Option<String>,
    /// 智能列表选择（Some 时覆盖文件夹筛选）
    pub selected_smart: Option<SmartList>,
    pub search: String,
    pub library_selected: Option<String>,
    /// 搜索（Ctrl+F）：项目播放列表 / 播放队列，以及搜索框聚焦请求
    pub playlist_search: String,
    pub queue_search: String,
    pub focus_search: bool,
    pub playlist_visible_indices: Vec<usize>,
    pub queue_visible_indices: Vec<usize>,
    // 后台任务
    pub scan: ScanState,
    probe_tx: Sender<ProbeMsg>,
    probe_rx: Receiver<ProbeMsg>,
    // 保存
    dirty: bool,
    last_dirty: Instant,
    // 提示与对话框
    pub toast: Option<Toast>,
    pub dialog: Option<InputDialog>,
    pub confirm: Option<ConfirmDialog>,
    pub new_project: Option<NewProjectDialog>,
    pub open_project: Option<OpenProjectDialog>,
    /// 初次启动引导选择
    pub onboarding_choice: AppMode,
    pub onboarding_assoc: bool,
    // 引擎状态缓存
    pub music_status: Option<MusicStatus>,
    /// 正在播放/淡出中的音效状态（含进度、剩余时间、循环/淡出标记）
    pub sfx_states: Vec<SfxStatus>,
    /// 音效触发事件总线（MIDI / OSC 后端接入点）
    pub cue_bus: cue_bus::CueBus,
    /// OSC 远程控制接收器（启用时持有）
    osc_receiver: Option<remote::OscReceiver>,
    /// OSC 已注册 sink 的目标标识（用于检测设置变更）
    osc_sink_target: Option<String>,
    /// MIDI 远程控制接收连接（启用时持有）
    midi_receiver: Option<remote::MidiReceiver>,
    /// 已连接的 MIDI 设备名（检测设置变更）
    midi_connected: Option<String>,
    /// MIDI 命令接收端（与 OSC 命令处理共用）
    remote_rx: Option<std::sync::mpsc::Receiver<remote::RemoteCommand>>,
    /// 起始段编辑中（拖动结束后触发重新播放）
    pub trim_dirty: bool,
    // 音频设备
    pub audio_devices: Vec<String>,
    pub show_device_popup: bool,
    /// 文件关联状态缓存
    pub assoc_status: integration::AssocStatus,
    // 音效板分页与 cue 系统
    pub sb_page: usize,
    sb_scroll_acc: f32,
    /// 音效板视图：false = 网格，true = cue 列表
    pub sb_view_list: bool,
    /// cue 列表搜索关键字
    pub sb_search: String,
    /// cue 列表模式筛选（None 为全部）
    pub sb_filter_mode: Option<SfxTriggerMode>,
    /// cue 列表仅显示正在播放
    pub sb_playing_only: bool,
    /// cue 列表批量编辑勾选集合
    pub sb_selected: HashSet<u64>,
    /// 鼠标按住触发中的音效 id（Hold 模式）
    sb_hold_mouse: HashSet<u64>,
    /// 键盘按住触发中的音效 id 与对应按键
    sb_hold_keys: HashMap<u64, egui::Key>,
    // 快捷键录制
    pub recording: Option<HotkeyTarget>,
    // 撤销 / 重做与命令面板（P0）
    pub history: history::History,
    pub history_state: history::EditSnapshot,
    /// 数据修订号：mark_dirty 时递增，避免每帧克隆全量数据做比较
    data_rev: u64,
    history_checked_rev: u64,
    history_pending: bool,
    pub show_palette: bool,
    pub palette_query: String,
    pub palette_selected: usize,
    pub palette_focus: bool,
    // 精确区段选取器
    pub wave_editor: Option<waveform_ui::WaveEditor>,
    // 拖拽
    pub drag: Option<DragState>,
    pub drag_hover: Option<DropTarget>,
    pub playlist_rect: Rect,
    pub playlist_rows: Vec<(u64, Rect)>,
    pub playlist_group_rects: Vec<(u64, Rect)>,
    pub soundboard_rect: Rect,
    pub soundboard_grid_rect: Rect,
    /// 当前页 9 个音效格子的绝对槽位与矩形（包含空格子）
    pub soundboard_slot_rects: Vec<(usize, Rect)>,
    sb_drag_flip_last: Instant,
    pub queue_rect: Rect,
    pub queue_rows: Vec<(u64, Rect)>,
    // 系统占用
    sys: System,
    sys_pid: Pid,
    sys_last: Instant,
    pub cpu_usage: f32,
    pub mem_bytes: u64,
    /// 退出确认状态
    pub allow_close: bool,
    pub request_close: bool,
    /// 手动闪避（底栏按钮 / 按住左·右 Alt 触发，支持长按生效与短按切换两种模式）
    pub manual_duck: bool,
    pub duck_held_alt: bool,
    pub duck_button_held: bool,
    /// 闪避试听截止时间（设置页「试听闪避」）
    pub duck_preview_until: Option<Instant>,
    /// 快速序号播放：按住 Shift 输入数字，Enter 或松开 Shift 播放，Esc 取消
    quick_index_input: String,
    quick_index_shift_was_down: bool,
    quick_index_cancelled: bool,
    /// 设备列表自动刷新节流
    audio_devices_checked: Instant,
    /// 上次捕获的窗口位置与大小（用于记忆）
    pub window_pos: Option<[f32; 2]>,
    pub window_size: Option<[f32; 2]>,
    pub window_maximized: bool,
    // 电平表与时间显示（M2）
    pub meter_l: f32,
    pub meter_r: f32,
    pub meter_music: f32,
    pub meter_sfx: f32,
    pub meter_peak: f32,
    pub meter_music_peak: f32,
    pub meter_sfx_peak: f32,
    meter_peak_at: Instant,
    meter_music_peak_at: Instant,
    meter_sfx_peak_at: Instant,
    /// 限幅器当前增益衰减（dB，诊断面板 GR 显示）
    pub limiter_gr: f32,
    pub meter_clip_until: Option<Instant>,
    last_clip_seq: u64,
    pub time_display_mode: u8,
    // 模式会话选择记忆（M2）
    pub project_selection: SelectionSnapshot,
    pub player_selection: SelectionSnapshot,
    /// 属性面板选项卡：0 属性 / 1 均衡器 / 2 标记与选区
    pub props_tab: u8,
    /// 时间轴聚合标记悬浮列表
    pub marker_popup: Option<MarkerPopup>,
    /// 悬停列表被手动关闭后，鼠标离开标记簇前不再自动弹出
    marker_popup_suppressed: bool,
    /// 音乐组属性编辑弹窗
    pub group_props: Option<GroupProps>,
    /// 崩溃恢复对话框（上次未正常退出）
    pub recovery: Option<RecoveryDialog>,
    /// 缺失文件检测结果缓存（路径不存在的曲目）
    pub missing_cache: Vec<MissingEntry>,
    /// 缺失文件重链弹窗
    pub missing_dialog: Option<MissingDialog>,
    /// 上次缺失文件检查时间（节流）
    missing_checked: Instant,
    /// 内嵌波形图缓存（标记与选区选项卡右侧）
    pub inline_wave: Option<props::InlineWave>,
    /// 歌词编辑器会话（P3-M9）
    pub lyric_editor: Option<lyrics_ui::LyricEditorState>,
    /// vMix GT 字幕推送器（P3-M10）
    pub vmix_sender: vmix::VmixSender,
    /// vMix 配置指纹（检测设置变更重建推送器）
    vmix_fingerprint: String,
    /// 上次推送的播放标题/歌词（去抖，仅变化时推送）
    vmix_last_now: String,
    vmix_last_lyric: String,
    /// vMix 测试连接结果（后台线程写入，UI 非阻塞读取）
    pub vmix_test_result: std::sync::Arc<std::sync::Mutex<Option<Result<String, String>>>>,
    /// 播放器表格视图排序：列索引 + 是否升序（不修改数据）
    pub queue_sort: Option<(u8, bool)>,
    pub library_sort: Option<(u8, bool)>,
    /// 底栏「跳至」输入框编辑状态（避免输入时被实时播放位置覆盖）
    jump_value: f64,
    jump_editing: bool,
    jump_item: Option<u64>,
    debug_shot: DebugShot,
}

impl MusicListApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut data = persist::load();
        // 本地化：释放语言文件模板并加载当前语言
        if let Err(e) = i18n::reload(&data.settings.language) {
            eprintln!("[i18n] 加载失败：{e}");
        }
        let p = theme::apply(&cc.egui_ctx, data.settings.theme);
        let mode = data.settings.last_mode;
        let (engine, engine_error) = match AudioEngine::new(data.settings.audio_device.as_deref()) {
            Ok(e) => (Some(e), None),
            Err(e1) => {
                if data.settings.audio_device.is_some() {
                    // 配置的设备不可用时回退到系统默认设备
                    data.settings.audio_device = None;
                    match AudioEngine::new(None) {
                        Ok(e) => (Some(e), None),
                        Err(e2) => (None, Some(e2)),
                    }
                } else {
                    (None, Some(e1))
                }
            }
        };
        if let Some(e) = &engine {
            e.set_master_volume(data.settings.master_volume);
            e.set_music_volume(data.settings.music_volume);
            e.set_sfx_volume(data.settings.sfx_volume);
            e.set_mixer_state(
                data.settings.music_muted,
                data.settings.sfx_muted,
                data.settings.master_muted,
                data.settings.music_solo,
                data.settings.sfx_solo,
            );
            e.set_master_eq(&data.settings.master_eq);
            e.set_auto_duck(data.settings.auto_duck, data.settings.duck_amount);
            e.set_duck_shape(
                data.settings.duck_threshold_db,
                data.settings.duck_attack_ms,
                data.settings.duck_release_ms,
                data.settings.duck_hold_ms,
                data.settings.duck_sidechain,
            );
            e.set_limiter(data.settings.auto_limit, data.settings.limit_threshold_db);
            e.set_limiter_shape(
                data.settings.limiter_attack_ms,
                data.settings.limiter_release_ms,
            );
        }
        let selected_project = data
            .settings
            .last_project_id
            .filter(|id| data.project(*id).is_some())
            .or_else(|| data.projects.first().map(|p| p.id));
        let selected_program = selected_project.and_then(|pid| {
            let proj = data.project(pid)?;
            data.settings
                .last_program_id
                .filter(|gid| proj.programs.iter().any(|g| g.id == *gid))
                .or_else(|| proj.programs.first().map(|g| g.id))
        });
        let mut expanded_projects = HashSet::new();
        if let Some(pid) = selected_project {
            expanded_projects.insert(pid);
        }
        let (probe_tx, probe_rx) = channel();
        let applied_theme = data.settings.theme;
        let applied_language = data.settings.language.clone();
        let audio_devices = AudioEngine::list_devices();
        let onboarding_choice = if mode == AppMode::Player {
            AppMode::Player
        } else {
            AppMode::Project
        };
        let mut sys = System::new();
        let sys_pid = Pid::from_u32(std::process::id());
        sys.refresh_process(sys_pid);
        let mem_bytes = sys.process(sys_pid).map(|p| p.memory()).unwrap_or(0);
        let vmix_sender = vmix::VmixSender::new(&data.settings.vmix);
        let vmix_fingerprint = vmix::VmixSender::fingerprint(&data.settings.vmix);
        let mut app = Self {
            data,
            mode,
            engine,
            engine_error,
            controller: PlaybackController::new(),
            p,
            applied_theme,
            applied_language,
            show_settings: false,
            settings_search: String::new(),
            settings_search_focus: false,
            settings_nav_expanded: false,
            selected_project,
            selected_program,
            selected_item: None,
            selected_set: HashSet::new(),
            select_anchor: None,
            expanded_projects,
            selected_folder: None,
            selected_smart: None,
            search: String::new(),
            library_selected: None,
            playlist_search: String::new(),
            queue_search: String::new(),
            focus_search: false,
            playlist_visible_indices: Vec::new(),
            queue_visible_indices: Vec::new(),
            scan: ScanState::new(),
            probe_tx,
            probe_rx,
            dirty: false,
            last_dirty: Instant::now(),
            toast: None,
            dialog: None,
            confirm: None,
            new_project: None,
            open_project: None,
            onboarding_choice,
            onboarding_assoc: false,
            music_status: None,
            sfx_states: Vec::new(),
            cue_bus: cue_bus::CueBus::new(),
            osc_receiver: None,
            osc_sink_target: None,
            midi_receiver: None,
            midi_connected: None,
            remote_rx: None,
            trim_dirty: false,
            audio_devices,
            show_device_popup: false,
            assoc_status: integration::association_status(),
            sb_page: 0,
            sb_scroll_acc: 0.0,
            sb_view_list: false,
            sb_search: String::new(),
            sb_filter_mode: None,
            sb_playing_only: false,
            sb_selected: HashSet::new(),
            sb_hold_mouse: HashSet::new(),
            sb_hold_keys: HashMap::new(),
            recording: None,
            history: history::History::default(),
            history_state: history::EditSnapshot {
                projects: Vec::new(),
                queue: Vec::new(),
            },
            data_rev: 0,
            history_checked_rev: 0,
            history_pending: false,
            show_palette: false,
            palette_query: String::new(),
            palette_selected: 0,
            palette_focus: false,
            wave_editor: None,
            drag: None,
            drag_hover: None,
            playlist_rect: Rect::NOTHING,
            playlist_rows: Vec::new(),
            playlist_group_rects: Vec::new(),
            soundboard_rect: Rect::NOTHING,
            soundboard_grid_rect: Rect::NOTHING,
            soundboard_slot_rects: Vec::new(),
            sb_drag_flip_last: Instant::now() - Duration::from_secs(2),
            queue_rect: Rect::NOTHING,
            queue_rows: Vec::new(),
            sys,
            sys_pid,
            sys_last: Instant::now(),
            cpu_usage: 0.0,
            mem_bytes,
            allow_close: false,
            request_close: false,
            manual_duck: false,
            duck_held_alt: false,
            duck_button_held: false,
            duck_preview_until: None,
            quick_index_input: String::new(),
            quick_index_shift_was_down: false,
            quick_index_cancelled: false,
            audio_devices_checked: Instant::now(),
            window_pos: None,
            window_size: None,
            window_maximized: false,
            meter_l: 0.0,
            meter_r: 0.0,
            meter_music: 0.0,
            meter_sfx: 0.0,
            meter_peak: 0.0,
            meter_music_peak: 0.0,
            meter_sfx_peak: 0.0,
            meter_peak_at: Instant::now(),
            meter_music_peak_at: Instant::now(),
            meter_sfx_peak_at: Instant::now(),
            limiter_gr: 0.0,
            meter_clip_until: None,
            last_clip_seq: 0,
            time_display_mode: 0,
            project_selection: SelectionSnapshot::default(),
            player_selection: SelectionSnapshot::default(),
            props_tab: 0,
            marker_popup: None,
            marker_popup_suppressed: false,
            group_props: None,
            recovery: None,
            missing_cache: Vec::new(),
            missing_dialog: None,
            missing_checked: Instant::now(),
            inline_wave: None,
            lyric_editor: None,
            vmix_sender,
            vmix_fingerprint,
            vmix_last_now: String::new(),
            vmix_last_lyric: String::new(),
            vmix_test_result: std::sync::Arc::new(std::sync::Mutex::new(None)),
            queue_sort: None,
            library_sort: None,
            jump_value: 0.0,
            jump_editing: false,
            jump_item: None,
            debug_shot: DebugShot {
                output: std::env::var("MUSICLIST_SCREENSHOT").ok().filter(|s| !s.is_empty()).map(PathBuf::from),
                delay: Duration::from_millis(
                    std::env::var("MUSICLIST_SCREENSHOT_DELAY_MS")
                        .ok()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(1500),
                ),
                start: Instant::now(),
                requested: false,
                done: false,
            },
        };
        app.apply_debug_env();
        app.handle_startup_args();
        app.reset_history();
        app
    }

    /// 自动化测试/截图辅助：通过环境变量指定启动状态（普通使用不会触发）
    fn apply_debug_env(&mut self) {
        if let Ok(m) = std::env::var("MUSICLIST_START_MODE") {
            if m.eq_ignore_ascii_case("player") {
                self.mode = AppMode::Player;
            } else if m.eq_ignore_ascii_case("project") {
                self.mode = AppMode::Project;
            } else if m.eq_ignore_ascii_case("home") {
                self.mode = AppMode::Home;
            }
        }
        if std::env::var("MUSICLIST_SHOW_ONBOARDING").is_ok() {
            self.data.settings.onboarded = false;
        }
        if std::env::var("MUSICLIST_SKIP_ONBOARDING").is_ok() {
            self.data.settings.onboarded = true;
        }
        if let Ok(t) = std::env::var("MUSICLIST_START_THEME") {
            if t.eq_ignore_ascii_case("light") {
                self.data.settings.theme = ThemeMode::Light;
            } else if t.eq_ignore_ascii_case("dark") {
                self.data.settings.theme = ThemeMode::Dark;
            }
        }
        if let Ok(id) = std::env::var("MUSICLIST_SELECT_PROGRAM") {
            if let Ok(gid) = id.parse::<u64>() {
                for project in &self.data.projects {
                    if project.programs.iter().any(|g| g.id == gid) {
                        self.selected_project = Some(project.id);
                        self.selected_program = Some(gid);
                        self.expanded_projects.insert(project.id);
                    }
                }
            }
        }
        if let Ok(id) = std::env::var("MUSICLIST_SELECT_TRACK") {
            if let Ok(id) = id.parse::<u64>() {
                if self.data.find_track(id).is_some() {
                    self.select_single(id);
                }
            }
        }
        if let Ok(id) = std::env::var("MUSICLIST_SELECT_LIBRARY") {
            if !id.is_empty() {
                self.library_selected = Some(id);
                self.clear_selection();
            }
        }
        if let Ok(v) = std::env::var("MUSICLIST_SELECT_MULTI") {
            let ids: Vec<u64> = v
                .split(',')
                .filter_map(|s| s.trim().parse::<u64>().ok())
                .filter(|id| self.data.find_track(*id).is_some())
                .collect();
            if let Some(&first) = ids.first() {
                self.select_single(first);
                for id in &ids {
                    self.selected_set.insert(*id);
                }
                self.selected_item = ids.last().copied();
                self.select_anchor = Some(first);
            }
        }
        if let Ok(id) = std::env::var("MUSICLIST_PLAY_TRACK") {
            if let Ok(id) = id.parse::<u64>() {
                self.play_track_by_id(id);
            }
        }
        if std::env::var("MUSICLIST_SHOW_SETTINGS").is_ok() {
            self.show_settings = true;
        }
        if let Ok(v) = std::env::var("MUSICLIST_SETTINGS_CATEGORY") {
            if let Ok(cat) = v.parse::<u8>() {
                self.data.settings.settings_last_category = cat.min(6);
            }
        }
        if let Ok(v) = std::env::var("MUSICLIST_SETTINGS_SEARCH") {
            self.settings_search = v;
        }
        if let Ok(v) = std::env::var("MUSICLIST_SB_PAGE") {
            if let Ok(page) = v.parse::<usize>() {
                self.sb_page = page;
            }
        }
        if std::env::var("MUSICLIST_SHOW_PALETTE").is_ok() {
            self.show_palette = true;
            self.palette_focus = false;
        }
        if let Ok(v) = std::env::var("MUSICLIST_PALETTE_QUERY") {
            self.palette_query = v;
        }
        if let Ok(v) = std::env::var("MUSICLIST_PLAYLIST_SEARCH") {
            self.playlist_search = v;
        }
        if let Ok(v) = std::env::var("MUSICLIST_QUEUE_SEARCH") {
            self.queue_search = v;
        }
        if let Ok(id) = std::env::var("MUSICLIST_OPEN_WAVE") {
            if let Ok(id) = id.parse::<u64>() {
                self.open_wave_editor(id);
            }
        }
        if let Ok(v) = std::env::var("MUSICLIST_SHOW_LYRICS") {
            // 支持 "id" 或 "id:rhythm"（后者直接进入打节奏阶段，便于截图/回归）
            let mut parts = v.split(':');
            let id_ok = parts.next().and_then(|s| s.parse::<u64>().ok());
            let rhythm = parts.next() == Some("rhythm");
            if let Some(id) = id_ok {
                self.open_lyric_editor(id);
                if rhythm {
                    if let Some(st) = self.lyric_editor.as_mut() {
                        st.to_rhythm();
                    }
                }
            }
        }
        if let Ok(v) = std::env::var("MUSICLIST_WAVE_VIEW") {
            let parts: Vec<&str> = v.split(',').collect();
            if parts.len() == 2 {
                if let (Ok(s), Ok(e)) = (parts[0].parse::<f64>(), parts[1].parse::<f64>()) {
                    if let Some(ed) = &mut self.wave_editor {
                        if s >= 0.0 && e > s && e <= ed.duration {
                            ed.view_start = s;
                            ed.view_end = e;
                        }
                    }
                }
            }
        }
        if std::env::var("MUSICLIST_SHOW_NEW_PROJECT").is_ok() {
            self.new_project = Some(NewProjectDialog {
                name: String::new(),
                mode: NewProjectMode::File,
                path: String::new(),
                error: None,
            });
        }
        if std::env::var("MUSICLIST_SHOW_DEVICES").is_ok() {
            self.show_device_popup = true;
            self.audio_devices = AudioEngine::list_devices();
        }
        if let Ok(v) = std::env::var("MUSICLIST_PROPS_TAB") {
            if let Ok(t) = v.parse::<u8>() {
                self.props_tab = t.min(2);
            }
        }
        if std::env::var("MUSICLIST_GROUP_PROPS").is_ok() {
            let target = self.selected_project.and_then(|pid| {
                self.data.project(pid).and_then(|proj| {
                    proj.programs.first().and_then(|prog| {
                        prog.groups.first().map(|g| GroupProps {
                            project_id: pid,
                            program_id: prog.id,
                            group_id: g.id,
                        })
                    })
                })
            });
            if let Some(t) = target {
                self.group_props = Some(t);
            }
        }
        // 调试：模拟把文件夹拖入播放列表（自动分组）或音效板（逐个添加音效）
        if let Ok(v) = std::env::var("MUSICLIST_DROP_FOLDER") {
            let path = PathBuf::from(v);
            if path.is_dir() {
                self.drop_into_playlist(Vec::new(), vec![path]);
            }
        }
        if let Ok(v) = std::env::var("MUSICLIST_DROP_SFX_FOLDER") {
            let path = PathBuf::from(v);
            if path.is_dir() {
                let mut all = Vec::new();
                scan::collect_audio_files(&path, &mut all);
                if !all.is_empty() {
                    self.add_paths_to_soundboard(all);
                }
            }
        }
        diag_log::info(format!(
            "应用启动 v{}，音频引擎：{}",
            env!("CARGO_PKG_VERSION"),
            if self.engine.is_some() { "就绪" } else { "不可用" }
        ));
        // 崩溃恢复：上次未正常退出且存在备份时提示
        if persist::has_stale_session() {
            let backups: Vec<(PathBuf, String)> = persist::list_backups()
                .into_iter()
                .take(5)
                .map(|p| {
                    let label = p
                        .file_stem()
                        .map(|s| s.to_string_lossy().replace("data-", ""))
                        .unwrap_or_default();
                    let ts = label.parse::<u64>().unwrap_or(0);
                    let text = if ts > 0 {
                        let now = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(ts);
                        let ago = now.saturating_sub(ts);
                        if ago < 60 {
                            format!("{ago} 秒前")
                        } else if ago < 3600 {
                            trf("{} 分钟前", &[&(ago / 60)])
                        } else if ago < 86400 {
                            trf("{} 小时前", &[&(ago / 3600)])
                        } else {
                            trf("{} 天前", &[&(ago / 86400)])
                        }
                    } else {
                        label
                    };
                    (p, text)
                })
                .collect();
            self.recovery = Some(RecoveryDialog {
                backups,
                error: None,
            });
        }
        // 调试：MUSICLIST_RELINK="id=路径;id=路径" 启动时直接重链指定曲目
        if let Ok(v) = std::env::var("MUSICLIST_RELINK") {
            for pair in v.split(';') {
                if let Some((id, path)) = pair.split_once('=') {
                    if let Ok(id) = id.trim().parse::<u64>() {
                        self.relink_track(id, PathBuf::from(path.trim()));
                    }
                }
            }
        }
        // 启动时检测缺失文件；MUSICLIST_SHOW_MISSING 直接打开重链弹窗（调试/截图）
        self.refresh_missing();
        if std::env::var("MUSICLIST_SHOW_MISSING").is_ok() {
            self.open_missing_dialog();
        }
        persist::write_session_lock();
    }

    /// 处理自动化截图请求：发送截图命令、保存 PNG 并退出
    fn handle_debug_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.debug_shot.output.clone() else {
            return;
        };
        if self.debug_shot.done {
            return;
        }
        let shot = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = shot {
            let [w, h] = image.size;
            eprintln!(
                "[MusicList] 截图事件：{}x{}，像素 {} 个",
                w,
                h,
                image.pixels.len()
            );
            let mut rgba = Vec::with_capacity(w * h * 4);
            for px in &image.pixels {
                let [r, g, b, a] = px.to_array();
                rgba.extend_from_slice(&[r, g, b, a]);
            }
            match std::fs::File::create(&path) {
                Ok(file) => {
                    let buf = std::io::BufWriter::new(file);
                    let mut enc = png::Encoder::new(buf, w as u32, h as u32);
                    enc.set_color(png::ColorType::Rgba);
                    enc.set_depth(png::BitDepth::Eight);
                    match enc.write_header() {
                        Ok(mut writer) => match writer.write_image_data(&rgba) {
                            Ok(()) => eprintln!("[MusicList] 截图已保存：{}", path.display()),
                            Err(e) => eprintln!("[MusicList] 写入截图数据失败：{e}"),
                        },
                        Err(e) => eprintln!("[MusicList] 写入 PNG 头失败：{e}"),
                    }
                }
                Err(e) => eprintln!("[MusicList] 创建截图文件失败：{e}"),
            }
            self.debug_shot.done = true;
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if !self.debug_shot.requested && self.debug_shot.start.elapsed() >= self.debug_shot.delay {
            self.debug_shot.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        ctx.request_repaint_after(Duration::from_millis(50));
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
        self.last_dirty = Instant::now();
        self.data_rev = self.data_rev.wrapping_add(1);
    }

    pub fn show_toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        let text = text.into();
        match kind {
            ToastKind::Error => diag_log::error(text.clone()),
            ToastKind::Success => diag_log::info(text.clone()),
            _ => diag_log::info(text.clone()),
        }
        self.toast = Some(Toast {
            kind,
            text,
            until: Instant::now() + Duration::from_secs(3),
        });
    }

    /// 演出锁是否开启（锁定后禁止一切编辑，仅保留播放 / 音效 / 闪避 / GO）
    pub fn is_locked(&self) -> bool {
        self.data.settings.performance_lock
    }

    /// 锁定状态下的编辑拦截提示；返回 true 表示被拦截
    pub fn block_edit(&mut self, what: &str) -> bool {
        if self.is_locked() {
            self.show_toast(
                ToastKind::Info,
                format!("演出锁定中：{what}已禁用，请先解锁"),
            );
            true
        } else {
            false
        }
    }

    // ---------- 撤销 / 重做（快照事务） ----------

    fn capture_snapshot(&self) -> history::EditSnapshot {
        history::EditSnapshot {
            projects: self.data.projects.clone(),
            queue: self.data.player.queue.clone(),
        }
    }

    /// 清空撤销历史，并以当前数据作为新基线（打开项目 / 初次启动时调用）
    pub fn reset_history(&mut self) {
        self.history.clear();
        self.history_state = self.capture_snapshot();
        self.history_checked_rev = self.data_rev;
        self.history_pending = false;
    }

    /// 每帧末尾结算：交互中（拖拽 / 鼠标按下 / 文本输入）延迟提交，交互结束合并为一步撤销
    fn poll_history(&mut self, ctx: &egui::Context) {
        if !self.history_pending && self.data_rev == self.history_checked_rev {
            return;
        }
        let interacting = self.drag.is_some()
            || ctx.input(|i| i.pointer.any_down())
            || ctx.wants_keyboard_input();
        if interacting {
            self.history_pending = true;
            return;
        }
        self.history_checked_rev = self.data_rev;
        self.history_pending = false;
        let current = self.capture_snapshot();
        if current == self.history_state {
            return;
        }
        let prev = std::mem::replace(&mut self.history_state, current);
        self.history.record(prev);
    }

    pub fn undo(&mut self) {
        let current = self.capture_snapshot();
        if current != self.history_state {
            // 存在尚未结算的修改：先把它记入撤销栈，再立即撤销它
            let prev = std::mem::replace(&mut self.history_state, current);
            self.history.record(prev);
        }
        if !self.history.can_undo() {
            self.history_checked_rev = self.data_rev;
            self.history_pending = false;
            self.show_toast(ToastKind::Info, tr("没有可撤销的操作"));
            return;
        }
        let current = self.history_state.clone();
        if let Some(prev) = self.history.undo(current) {
            self.history_state = prev.clone();
            self.apply_snapshot(prev);
            self.history_checked_rev = self.data_rev;
            self.history_pending = false;
            self.show_toast(ToastKind::Info, tr("已撤销"));
        }
    }

    pub fn redo(&mut self) {
        let current = self.capture_snapshot();
        if current != self.history_state {
            let prev = std::mem::replace(&mut self.history_state, current);
            self.history.record(prev);
        }
        if !self.history.can_redo() {
            self.history_checked_rev = self.data_rev;
            self.history_pending = false;
            self.show_toast(ToastKind::Info, tr("没有可重做的操作"));
            return;
        }
        let current = self.history_state.clone();
        if let Some(next) = self.history.redo(current) {
            self.history_state = next.clone();
            self.apply_snapshot(next);
            self.history_checked_rev = self.data_rev;
            self.history_pending = false;
            self.show_toast(ToastKind::Info, tr("已重做"));
        }
    }

    fn apply_snapshot(&mut self, snap: history::EditSnapshot) {
        let playing_id = self.controller.now.as_ref().map(|n| n.item_id);
        self.data.projects = snap.projects;
        self.data.player.queue = snap.queue;
        // 校验当前选中项
        if self.selected_project.map(|id| self.data.project(id).is_none()).unwrap_or(true) {
            self.selected_project = self.data.projects.first().map(|p| p.id);
            self.selected_program = None;
        }
        let program_valid = self
            .selected_program
            .map(|gid| {
                self.selected_project
                    .and_then(|pid| self.data.project(pid))
                    .map(|p| p.programs.iter().any(|g| g.id == gid))
                    .unwrap_or(false)
            })
            .unwrap_or(false);
        if !program_valid {
            self.selected_program = self
                .selected_project
                .and_then(|pid| self.data.project(pid))
                .and_then(|p| p.programs.first().map(|g| g.id));
        }
        if let Some(pid) = self.selected_project {
            self.expanded_projects.insert(pid);
        }
        self.selected_set.retain(|id| self.data.find_track(*id).is_some());
        let item_valid = self
            .selected_item
            .map(|id| self.data.find_track(id).is_some())
            .unwrap_or(false);
        if !item_valid {
            self.selected_item = self.selected_set.iter().next().copied();
        }
        // 与音频引擎同步：当前播放曲目被移除则停止，否则刷新实时参数与播放索引
        if let Some(id) = playing_id {
            if self.data.find_track(id).is_none() {
                self.controller.stop(self.engine.as_ref());
            } else if let Some(item) = self.data.find_track(id).cloned() {
                self.controller
                    .on_item_edited(self.engine.as_ref(), &self.data, &item, false);
                self.sync_playback_index();
            }
        } else {
            self.sync_playback_index();
        }
        self.mark_dirty();
    }

    // ---------- 命令面板（Ctrl+K） ----------

    fn ui_command_palette(&mut self, ctx: &egui::Context) {
        let p = self.p;
        let mut move_sel = 0i32;
        let mut exec_key = false;
        let mut esc_key = false;
        ctx.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                move_sel += 1;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                move_sel -= 1;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) {
                exec_key = true;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                esc_key = true;
            }
        });
        let mut chosen: Option<commands::PaletteAction> = None;
        let mut close_after = esc_key;
        // 背景遮罩：点击外部关闭命令面板（Middle 层，确保低于 Foreground 的命令面板）
        egui::Area::new(egui::Id::new("palette_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(ctx.screen_rect().min)
            .show(ctx, |ui| {
                let (rect, resp) =
                    ui.allocate_exact_size(ctx.screen_rect().size(), Sense::click());
                ui.painter().rect_filled(
                    rect,
                    0,
                    Color32::from_black_alpha(if p.dark { 120 } else { 50 }),
                );
                if resp.clicked() {
                    close_after = true;
                }
            });
        egui::Window::new(tr("命令面板"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(false)
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_TOP, [0.0, 76.0])
            .default_width(560.0)
            .show(ctx, |ui| {
                ui.set_width(540.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr("命令面板")).size(13.0).strong().color(p.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(tr("Ctrl+K 开关 · ↑↓ 选择 · Enter 执行 · Esc 关闭"))
                                .size(10.5)
                                .color(p.text_tertiary),
                        );
                    });
                });
                ui.add_space(4.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.palette_query)
                        .hint_text(&tr("输入命令名称或关键词…"))
                        .desired_width(f32::INFINITY),
                );
                if self.palette_focus {
                    resp.request_focus();
                    self.palette_focus = false;
                }
                ui.add_space(6.0);
                let all = commands::build_commands(self.mode);
                let filtered = commands::filter_commands(&all, &self.palette_query);
                if filtered.is_empty() {
                    self.palette_selected = 0;
                    ui.label(
                        RichText::new(tr("没有匹配的命令"))
                            .size(12.0)
                            .color(p.text_tertiary),
                    );
                } else {
                    let n = filtered.len();
                    let cur = self.palette_selected.min(n - 1) as i32;
                    let sel = (cur + move_sel).rem_euclid(n as i32) as usize;
                    self.palette_selected = sel;
                    if exec_key {
                        chosen = Some(all[filtered[sel]].action.clone());
                        close_after = true;
                    }
                    egui::ScrollArea::vertical()
                        .id_salt("palette_scroll")
                        .max_height(360.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            scroll_pad_top(ui);
                            for (row, &ci) in filtered.iter().enumerate() {
                                let c = &all[ci];
                                let selected = row == self.palette_selected;
                                let (rect, r) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), 30.0),
                                    Sense::click(),
                                );
                                let bg = if selected {
                                    p.selection
                                } else if r.hovered() {
                                    p.hover
                                } else {
                                    Color32::TRANSPARENT
                                };
                                if bg != Color32::TRANSPARENT {
                                    ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
                                }
                                let painter = ui.painter();
                                let cat_color = if selected { p.accent } else { p.text_tertiary };
                                painter.text(
                                    egui::pos2(rect.left() + 10.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    &c.category,
                                    FontId::proportional(10.5),
                                    cat_color,
                                );
                                let title_color = if selected { p.text } else { p.text_secondary };
                                let clip = Rect::from_min_max(
                                    egui::pos2(rect.left() + 62.0, rect.top()),
                                    egui::pos2(rect.right() - 90.0, rect.bottom()),
                                );
                                let clipped = painter.with_clip_rect(clip);
                                let g = clipped.layout_no_wrap(
                                    c.title.clone(),
                                    FontId::proportional(13.0),
                                    title_color,
                                );
                                clipped.galley(
                                    egui::pos2(rect.left() + 62.0, rect.center().y - g.size().y / 2.0),
                                    g,
                                    title_color,
                                );
                                if !c.shortcut.is_empty() {
                                    painter.text(
                                        egui::pos2(rect.right() - 10.0, rect.center().y),
                                        Align2::RIGHT_CENTER,
                                        c.shortcut,
                                        FontId::monospace(11.0),
                                        p.text_tertiary,
                                    );
                                }
                                if r.hovered() {
                                    self.palette_selected = row;
                                }
                                if r.clicked() {
                                    chosen = Some(c.action.clone());
                                    close_after = true;
                                }
                            }
                        });
                }
                scroll_bottom_pad(ui);
            });
        if close_after {
            self.show_palette = false;
        }
        if let Some(action) = chosen {
            self.execute_palette_action(ctx, action);
        }
    }

    fn execute_palette_action(&mut self, _ctx: &egui::Context, action: commands::PaletteAction) {
        use commands::PaletteAction as A;
        match action {
            A::Undo => self.undo(),
            A::Redo => self.redo(),
            A::Save => self.manual_save(),
            A::PlayPause => self.play_or_pause(),
            A::Stop => self.controller.stop(self.engine.as_ref()),
            A::PrevTrack => self.controller.prev(self.engine.as_ref(), &self.data),
            A::NextTrack => self.controller.next(self.engine.as_ref(), &self.data),
            A::SwitchMode(m) => self.switch_mode(m),
            A::ToggleTheme => {
                self.data.settings.theme = match self.data.settings.theme {
                    ThemeMode::Dark => ThemeMode::Light,
                    ThemeMode::Light => ThemeMode::Dark,
                };
                self.mark_dirty();
            }
            A::OpenSettings => self.show_settings = true,
            A::OpenDevices => {
                self.show_device_popup = true;
                self.audio_devices = AudioEngine::list_devices();
            }
            A::NewProject => {
                self.new_project = Some(NewProjectDialog {
                    name: String::new(),
                    mode: NewProjectMode::File,
                    path: String::new(),
                    error: None,
                });
            }
            A::OpenProject => {
                self.open_project = Some(OpenProjectDialog { error: None });
            }
            A::AddFiles => {
                let target = match self.mode {
                    AppMode::Project => AddTarget::Playlist,
                    _ => AddTarget::Queue,
                };
                self.pick_files(target);
            }
            A::AddFolder => {
                let target = match self.mode {
                    AppMode::Project => AddTarget::Playlist,
                    _ => AddTarget::Queue,
                };
                self.pick_folder(target);
            }
            A::NewProgram => {
                if let Some(pid) = self.selected_project {
                    self.open_input_dialog(
                        "新建节目",
                        "为该项目创建一个新节目",
                        "",
                        DialogAction::NewProgram(pid),
                    );
                } else {
                    self.show_toast(ToastKind::Info, tr("请先选择一个项目"));
                }
            }
            A::NewGroup => {
                if let (Some(pid), Some(gid)) = (self.selected_project, self.selected_program) {
                    self.open_input_dialog(
                        "新建音乐组",
                        "在播放列表中创建一个音乐组",
                        "",
                        DialogAction::NewGroup {
                            project_id: pid,
                            program_id: gid,
                        },
                    );
                } else {
                    self.show_toast(ToastKind::Info, tr("请先选择一个节目"));
                }
            }
            A::ClearPlaylist => {
                if let (Some(pid), Some(gid)) = (self.selected_project, self.selected_program) {
                    self.open_confirm(
                        "清空播放列表",
                        "确定要清空当前节目的播放列表吗？清空后可用 Ctrl+Z 撤销。",
                        "清空",
                        ConfirmAction::ClearPlaylist {
                            project_id: pid,
                            program_id: gid,
                        },
                    );
                } else {
                    self.show_toast(ToastKind::Info, tr("请先选择一个节目"));
                }
            }
            A::ToggleDuck => {
                if self.data.settings.duck_mode == DuckMode::Toggle {
                    self.manual_duck = !self.manual_duck;
                } else {
                    self.show_toast(ToastKind::Info, tr("当前为长按闪避模式，请按住闪避按钮或左右 Alt"));
                }
            }
            A::ToggleAutoDuck => {
                self.data.settings.auto_duck = !self.data.settings.auto_duck;
                self.sync_duck();
                self.mark_dirty();
            }
            A::ToggleAutoLimit => {
                self.data.settings.auto_limit = !self.data.settings.auto_limit;
                self.sync_limiter();
                self.mark_dirty();
            }
            A::ToggleMasterEq => {
                self.data.settings.master_eq.enabled = !self.data.settings.master_eq.enabled;
                self.sync_master_eq();
                self.mark_dirty();
            }
            A::ExportRundownJson => self.export_rundown(crate::app::rundown::RundownFormat::Json),
            A::ExportRundownCsv => self.export_rundown(crate::app::rundown::RundownFormat::Csv),
            A::ExportRundownCue => self.export_rundown(crate::app::rundown::RundownFormat::CueHtml),
            A::ImportRundown => self.import_rundown(),
            A::ExportDiagnostics => self.export_diagnostics(false),
            A::ExportDiagnosticsJson => self.export_diagnostics(true),
            A::OpenWaveEditor => {
                let id = self
                    .selected_item
                    .or_else(|| self.controller.now.as_ref().map(|n| n.item_id));
                match id {
                    Some(id) if !self.data.is_sfx(id) && self.data.find_track(id).is_some() => {
                        self.open_wave_editor(id);
                    }
                    _ => self.show_toast(ToastKind::Info, &tr("请先选中一首音乐曲目")),
                }
            }
        }
    }

    /// 保存成功返回 true；失败时保留未保存状态并提示错误
    pub fn save_now(&mut self) -> bool {
        self.data.settings.last_mode = self.mode;
        self.data.settings.last_project_id = self.selected_project;
        self.data.settings.last_program_id = self.selected_program;
        if let Some(pos) = self.window_pos {
            self.data.settings.window_pos = Some(pos);
        }
        if let Some(size) = self.window_size {
            self.data.settings.window_size = Some(size);
        }
        self.data.settings.window_maximized = self.window_maximized;
        if let Err(e) = persist::save(&self.data) {
            self.show_toast(ToastKind::Error, format!("保存失败：{e}"));
            false
        } else {
            self.dirty = false;
            true
        }
    }

    /// 手动保存（Ctrl+S 或点击「未保存」指示器）
    pub fn manual_save(&mut self) {
        if self.save_now() {
            self.show_toast(ToastKind::Success, tr("已保存"));
        }
    }

    // ---------- 多选与最近项目 ----------

    pub fn is_selected(&self, id: u64) -> bool {
        self.selected_set.contains(&id) || self.selected_item == Some(id)
    }

    pub fn select_single(&mut self, id: u64) {
        self.selected_item = Some(id);
        self.selected_set.clear();
        self.selected_set.insert(id);
        self.select_anchor = Some(id);
    }

    pub fn clear_selection(&mut self) {
        self.selected_item = None;
        self.selected_set.clear();
        self.select_anchor = None;
    }

    /// 从多选中移除一个条目（删除曲目时调用）
    pub fn remove_from_selection(&mut self, id: u64) {
        self.selected_set.remove(&id);
        if self.selected_item == Some(id) {
            self.selected_item = self.selected_set.iter().next().copied();
        }
        if self.select_anchor == Some(id) {
            self.select_anchor = self.selected_item;
        }
    }

    /// 处理列表行的点击选择：普通点击单选，Ctrl 切换多选，Shift 范围多选
    pub fn handle_row_select(&mut self, id: u64, modifiers: egui::Modifiers, order: &[u64]) {
        if modifiers.shift && !modifiers.ctrl && !modifiers.command {
            let anchor = self.select_anchor.unwrap_or(id);
            let a = order.iter().position(|x| *x == anchor);
            let b = order.iter().position(|x| *x == id);
            if let (Some(a), Some(b)) = (a, b) {
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                self.selected_set = order[lo..=hi].iter().copied().collect();
                self.selected_item = Some(id);
            } else {
                self.select_single(id);
            }
        } else if modifiers.ctrl || modifiers.command {
            if self.selected_set.contains(&id) {
                self.selected_set.remove(&id);
                if self.selected_item == Some(id) {
                    self.selected_item = self.selected_set.iter().next().copied();
                }
            } else {
                self.selected_set.insert(id);
                self.selected_item = Some(id);
            }
            self.select_anchor = Some(id);
        } else {
            self.select_single(id);
        }
    }

    pub fn record_recent_project(&mut self, id: u64) {
        if self.data.project(id).is_none() {
            return;
        }
        self.data.settings.recent_projects.retain(|x| *x != id);
        self.data.settings.recent_projects.insert(0, id);
        self.data.settings.recent_projects.truncate(8);
    }

    /// 打开指定项目并切换到项目工作区（顶栏最近项目 / 工作区切换共用）
    pub fn open_project_workspace(&mut self, project_id: u64) {
        let Some(first_program) = self
            .data
            .project(project_id)
            .map(|p| p.programs.first().map(|g| g.id))
        else {
            return;
        };
        let same_project = self.selected_project == Some(project_id);
        self.selected_project = Some(project_id);
        if !same_project {
            self.selected_program = first_program;
            self.project_selection = SelectionSnapshot::default();
            self.clear_selection();
            self.selected_folder = None;
            self.library_selected = None;
            self.playlist_search.clear();
            self.sb_page = 0;
        } else if self.selected_program.is_none() {
            self.selected_program = first_program;
        }
        self.expanded_projects.insert(project_id);
        self.record_recent_project(project_id);
        self.switch_mode(AppMode::Project);
        self.mark_dirty();
    }

    /// 命令行参数：打开音频文件（加入播放队列并播放）或项目文件
    fn handle_startup_args(&mut self) {
        let args: Vec<PathBuf> = std::env::args_os()
            .skip(1)
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .collect();
        if args.is_empty() {
            return;
        }
        let mut audio_files = Vec::new();
        let mut project_files = Vec::new();
        for p in args {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if ext == "json" {
                project_files.push(p);
            } else if is_audio_file(&p) {
                audio_files.push(p);
            }
        }
        for pf in project_files {
            let storage = ProjectStorage::File {
                path: pf.to_string_lossy().to_string(),
            };
            let _ = self.open_project_from_path(&pf, storage);
        }
        if !audio_files.is_empty() {
            // 通过文件关联直接打开音频：跳过引导，进入播放器模式播放
            self.data.settings.onboarded = true;
            let start_idx = self.data.player.queue.len();
            if self.add_paths_to_queue(audio_files) > 0 {
                self.mode = AppMode::Player;
                self.controller
                    .play_player(self.engine.as_ref(), &self.data, start_idx);
            }
        }
    }

    pub fn sync_volumes(&self) {
        if let Some(e) = &self.engine {
            let s = &self.data.settings;
            e.set_master_volume(s.master_volume);
            e.set_music_volume(s.music_volume);
            e.set_sfx_volume(s.sfx_volume);
            e.set_mixer_state(
                s.music_muted,
                s.sfx_muted,
                s.master_muted,
                s.music_solo,
                s.sfx_solo,
            );
        }
    }

    pub fn sync_master_eq(&self) {
        if let Some(e) = &self.engine {
            e.set_master_eq(&self.data.settings.master_eq);
        }
    }

    pub fn sync_duck(&self) {
        if let Some(e) = &self.engine {
            let s = &self.data.settings;
            e.set_auto_duck(s.auto_duck, s.duck_amount);
            e.set_duck_shape(
                s.duck_threshold_db,
                s.duck_attack_ms,
                s.duck_release_ms,
                s.duck_hold_ms,
                s.duck_sidechain,
            );
        }
    }

    pub fn sync_limiter(&self) {
        if let Some(e) = &self.engine {
            let s = &self.data.settings;
            e.set_limiter(s.auto_limit, s.limit_threshold_db);
            e.set_limiter_shape(s.limiter_attack_ms, s.limiter_release_ms);
        }
    }

    /// 触发闪避试听（约 1.2 秒）
    pub fn trigger_duck_preview(&mut self) {
        self.duck_preview_until = Some(Instant::now() + Duration::from_millis(1200));
    }

    /// 当前手动闪避是否生效（含设置页试听）
    pub fn duck_active(&self) -> bool {
        if self
            .duck_preview_until
            .map(|t| Instant::now() < t)
            .unwrap_or(false)
        {
            return true;
        }
        match self.data.settings.duck_mode {
            DuckMode::Hold => self.duck_button_held || self.duck_held_alt,
            DuckMode::Toggle => self.manual_duck,
        }
    }

    pub fn switch_mode(&mut self, mode: AppMode) {
        if self.mode == mode {
            return;
        }
        // 保留播放与各模式独立的选择状态（不再强制停止播放/清空选择）
        let cur_sel = SelectionSnapshot {
            item: self.selected_item,
            set: self.selected_set.clone(),
            anchor: self.select_anchor,
        };
        match self.mode {
            AppMode::Project => self.project_selection = cur_sel,
            AppMode::Player => self.player_selection = cur_sel,
            AppMode::Home => {}
        }
        self.mode = mode;
        self.data.settings.last_mode = mode;
        let target = match mode {
            AppMode::Project => self.project_selection.clone(),
            AppMode::Player => self.player_selection.clone(),
            AppMode::Home => SelectionSnapshot::default(),
        };
        self.selected_item = target.item;
        self.selected_set = target.set;
        self.select_anchor = target.anchor;
        // 校验恢复的选择是否仍然存在
        self.selected_set.retain(|id| self.data.find_track(*id).is_some());
        if self
            .selected_item
            .map(|id| self.data.find_track(id).is_none())
            .unwrap_or(false)
        {
            self.selected_item = self.selected_set.iter().next().copied();
        }
        self.mark_dirty();
    }

    pub fn current_project(&self) -> Option<&Project> {
        self.selected_project.and_then(|id| self.data.project(id))
    }

    pub fn current_program(&self) -> Option<&Program> {
        self.data
            .program(self.selected_project?, self.selected_program?)
    }

    // ---------- 项目与节目管理 ----------

    pub fn create_project(&mut self, name: String, storage: ProjectStorage) {
        let id = self.data.new_id();
        let project = Project::new(id, name, storage);
        // 立即写入项目存储位置（文件夹模式会创建目录与 project.json）
        if let Err(e) = persist::save_project_to_storage(&project) {
            self.show_toast(ToastKind::Error, format!("无法写入项目存储位置：{e}"));
            return;
        }
        self.data.projects.push(project);
        self.selected_project = Some(id);
        self.selected_program = None;
        self.clear_selection();
        self.sb_page = 0;
        self.expanded_projects.insert(id);
        self.record_recent_project(id);
        self.mark_dirty();
        self.save_now();
        self.show_toast(
            ToastKind::Success,
            match self.data.project(id).map(|p| p.storage.clone()) {
                Some(ProjectStorage::Folder { .. }) => "项目已创建（复制模式：添加的音频会复制到项目文件夹）",
                _ => "项目已创建（引用模式：音频保持原位置）",
            },
        );
    }

    pub fn create_program(&mut self, project_id: u64, name: String) {
        let gid = self.data.new_id();
        if let Some(proj) = self.data.project_mut(project_id) {
            proj.programs.push(Program::new(gid, name));
        } else {
            return;
        }
        self.selected_project = Some(project_id);
        self.selected_program = Some(gid);
        self.clear_selection();
        self.sb_page = 0;
        self.expanded_projects.insert(project_id);
        self.record_recent_project(project_id);
        self.mark_dirty();
    }

    fn stop_if_not_in_program(&mut self) {
        if self.mode != AppMode::Project {
            return;
        }
        let (Some(pid), Some(gid)) = (self.selected_project, self.selected_program) else {
            self.controller.stop(self.engine.as_ref());
            return;
        };
        if !self.controller.is_playing_program(pid, gid) {
            self.controller.stop(self.engine.as_ref());
            if let Some(e) = &self.engine {
                e.stop_all_sfx();
            }
        }
    }

    pub fn select_project(&mut self, pid: u64) {
        if self.mode == AppMode::Home {
            self.mode = AppMode::Project;
            self.data.settings.last_mode = AppMode::Project;
        }
        if self.selected_project == Some(pid) {
            self.record_recent_project(pid);
            return;
        }
        self.selected_project = Some(pid);
        self.expanded_projects.insert(pid);
        self.selected_program = self
            .data
            .project(pid)
            .and_then(|p| p.programs.first().map(|g| g.id));
        self.playlist_search.clear();
        self.clear_selection();
        self.sb_page = 0;
        self.stop_if_not_in_program();
        self.record_recent_project(pid);
        self.mark_dirty();
    }

    pub fn select_program(&mut self, pid: u64, gid: u64) {
        if self.mode == AppMode::Home {
            self.mode = AppMode::Project;
            self.data.settings.last_mode = AppMode::Project;
        }
        if self.selected_project == Some(pid) && self.selected_program == Some(gid) {
            self.record_recent_project(pid);
            return;
        }
        self.selected_project = Some(pid);
        self.selected_program = Some(gid);
        self.playlist_search.clear();
        self.clear_selection();
        self.sb_page = 0;
        self.expanded_projects.insert(pid);
        self.stop_if_not_in_program();
        self.record_recent_project(pid);
        self.mark_dirty();
    }

    pub fn delete_project(&mut self, id: u64) {
        let Some(pos) = self.data.projects.iter().position(|p| p.id == id) else {
            return;
        };
        let removed = self.data.projects.remove(pos);
        // 停止属于该项目的播放与音效
        let playing_in_project = self
            .controller
            .now
            .as_ref()
            .map(|n| match &n.source {
                crate::controller::PlaySource::Project { project_id, .. } => *project_id == id,
                _ => false,
            })
            .unwrap_or(false);
        if playing_in_project {
            self.controller.stop(self.engine.as_ref());
        }
        if let Some(e) = &self.engine {
            for prog in &removed.programs {
                for sfx in &prog.soundboard {
                    e.stop_sfx(sfx.id);
                }
            }
        }
        if self.selected_project == Some(id) {
            self.selected_project = self.data.projects.get(pos.min(self.data.projects.len().saturating_sub(1))).map(|p| p.id);
            if self.data.projects.is_empty() {
                self.selected_project = None;
            }
            self.selected_program = self
                .selected_project
                .and_then(|pid| self.data.project(pid))
                .and_then(|p| p.programs.first().map(|g| g.id));
            self.clear_selection();
            if let Some(pid) = self.selected_project {
                self.expanded_projects.insert(pid);
            }
        }
        self.data.settings.recent_projects.retain(|x| *x != id);
        self.mark_dirty();
    }

    pub fn delete_program(&mut self, project_id: u64, program_id: u64) {
        let Some(proj) = self.data.project_mut(project_id) else { return };
        let Some(pos) = proj.programs.iter().position(|g| g.id == program_id) else { return };
        let removed = proj.programs.remove(pos);
        let playing_here = self.controller.is_playing_program(project_id, program_id);
        if playing_here {
            self.controller.stop(self.engine.as_ref());
        }
        if let Some(e) = &self.engine {
            for sfx in &removed.soundboard {
                e.stop_sfx(sfx.id);
            }
        }
        if self.selected_project == Some(project_id) && self.selected_program == Some(program_id) {
            let next = self
                .data
                .project(project_id)
                .and_then(|p| p.programs.get(pos.min(p.programs.len().saturating_sub(1))))
                .map(|g| g.id);
            self.selected_program = if self.data.project(project_id).map(|p| p.programs.is_empty()).unwrap_or(true) {
                None
            } else {
                next
            };
            self.clear_selection();
        }
        self.mark_dirty();
    }

    pub fn remove_track_by_id(&mut self, id: u64) -> bool {
        for project in &mut self.data.projects {
            for program in &mut project.programs {
                if let Some(pos) = program.playlist.iter().position(|t| t.id == id) {
                    program.playlist.remove(pos);
                    return true;
                }
                if let Some(pos) = program.soundboard.iter().position(|t| t.id == id) {
                    program.soundboard.remove(pos);
                    return true;
                }
            }
        }
        if let Some(pos) = self.data.player.queue.iter().position(|t| t.id == id) {
            self.data.player.queue.remove(pos);
            return true;
        }
        false
    }

    // ---------- 打开项目 ----------

    /// 从项目文件（.json）打开项目
    pub fn open_project_from_file(&mut self, path: &Path) -> Result<(), String> {
        let storage = ProjectStorage::File {
            path: path.to_string_lossy().to_string(),
        };
        self.open_project_from_path(path, storage)
    }

    /// 从项目文件夹（内含 project.json）打开项目
    pub fn open_project_from_folder(&mut self, dir: &Path) -> Result<(), String> {
        let json_path = dir.join("project.json");
        if !json_path.is_file() {
            return Err(trf("该文件夹中没有 project.json：{}", &[&dir.display()]));
        }
        let storage = ProjectStorage::Folder {
            dir: dir.to_string_lossy().to_string(),
        };
        self.open_project_from_path(&json_path, storage)
    }

    fn open_project_from_path(&mut self, json_path: &Path, storage: ProjectStorage) -> Result<(), String> {
        let raw = std::fs::read_to_string(json_path)
            .map_err(|e| format!("无法读取项目文件：{e}"))?;
        let text = raw.trim_start_matches('\u{feff}');
        let mut project: Project =
            serde_json::from_str(text).map_err(|e| format!("项目文件格式无效：{e}"))?;
        if project.name.trim().is_empty() {
            project.name = "未命名项目".into();
        }
        for g in &mut project.programs {
            g.normalize_soundboard_slots();
        }
        // 收集现有 id，判断是否需要重映射
        let mut existing: HashSet<u64> = HashSet::new();
        for p in &self.data.projects {
            existing.insert(p.id);
            for g in &p.programs {
                existing.insert(g.id);
                for grp in &g.groups {
                    existing.insert(grp.id);
                }
                for t in g.playlist.iter().chain(g.soundboard.iter()) {
                    existing.insert(t.id);
                }
            }
        }
        for t in &self.data.player.queue {
            existing.insert(t.id);
        }
        let mut loaded_ids = vec![project.id];
        for g in &project.programs {
            loaded_ids.push(g.id);
            for grp in &g.groups {
                loaded_ids.push(grp.id);
            }
            for t in g.playlist.iter().chain(g.soundboard.iter()) {
                loaded_ids.push(t.id);
            }
        }
        if loaded_ids.iter().any(|id| existing.contains(id)) {
            // 冲突：为打开的项目及其节目/组/曲目分配全新 id
            project.id = self.data.new_id();
            for g in &mut project.programs {
                g.id = self.data.new_id();
                let mut group_map = std::collections::HashMap::new();
                for grp in &mut g.groups {
                    let old = grp.id;
                    grp.id = self.data.new_id();
                    group_map.insert(old, grp.id);
                }
                for t in g.playlist.iter_mut().chain(g.soundboard.iter_mut()) {
                    t.id = self.data.new_id();
                    if let Some(gid) = t.group_id {
                        t.group_id = group_map.get(&gid).copied();
                    }
                }
            }
        } else if let Some(max_id) = loaded_ids.into_iter().max() {
            if self.data.next_id < max_id {
                self.data.next_id = max_id;
            }
        }
        project.storage = storage;
        let name = project.name.clone();
        let pid = project.id;
        self.data.projects.push(project);
        self.expanded_projects.insert(pid);
        self.select_project(pid);
        if self.mode != AppMode::Project {
            self.switch_mode(AppMode::Project);
        }
        self.record_recent_project(pid);
        self.mark_dirty();
        self.save_now();
        self.reset_history();
        self.show_toast(ToastKind::Success, format!("已打开项目「{name}」"));
        Ok(())
    }

    // ---------- 添加文件 ----------

    /// 若项目为文件夹存储模式，把音频复制到 <dir>/audio/ 下并返回副本路径；否则返回原路径
    fn import_audio_path(&mut self, project_id: u64, src: &Path) -> Option<PathBuf> {
        let storage = self.data.project(project_id).map(|p| p.storage.clone());
        match storage {
            Some(ProjectStorage::Folder { dir }) => {
                let audio_dir = Path::new(&dir).join("audio");
                if let Err(e) = std::fs::create_dir_all(&audio_dir) {
                    self.show_toast(ToastKind::Error, format!("无法创建项目音频目录：{e}"));
                    return None;
                }
                let file_name = src.file_name()?.to_string_lossy().to_string();
                let mut dest = audio_dir.join(&file_name);
                if dest.exists() {
                    let same_size = std::fs::metadata(src).map(|m| m.len()).ok()
                        == std::fs::metadata(&dest).map(|m| m.len()).ok();
                    let same_path = match (std::fs::canonicalize(src), std::fs::canonicalize(&dest)) {
                        (Ok(a), Ok(b)) => a == b,
                        _ => false,
                    };
                    if same_path || same_size {
                        return Some(dest);
                    }
                    let stem = src
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| "audio".into());
                    let ext = src
                        .extension()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default();
                    for n in 2..1000 {
                        let name = if ext.is_empty() {
                            format!("{stem} ({n})")
                        } else {
                            format!("{stem} ({n}).{ext}")
                        };
                        let candidate = audio_dir.join(name);
                        if !candidate.exists() {
                            dest = candidate;
                            break;
                        }
                    }
                }
                match std::fs::copy(src, &dest) {
                    Ok(_) => Some(dest),
                    Err(e) => {
                        self.show_toast(ToastKind::Error, format!("复制音频到项目文件夹失败：{e}"));
                        None
                    }
                }
            }
            _ => Some(src.to_path_buf()),
        }
    }

    pub fn add_paths_to_playlist(&mut self, paths: Vec<PathBuf>) -> usize {
        let (Some(pid), Some(gid)) = (self.selected_project, self.selected_program) else {
            return 0;
        };
        let mut new_items = Vec::new();
        for path in paths {
            if !path.is_file() || !is_audio_file(&path) {
                continue;
            }
            let Some(stored) = self.import_audio_path(pid, &path) else {
                continue;
            };
            let id = self.data.new_id();
            let item = TrackItem::new(id, stored.clone());
            new_items.push((item, stored));
        }
        let n = new_items.len();
        if n == 0 {
            return 0;
        }
        if let Some(prog) = self.data.program_mut(pid, gid) {
            for (item, path) in new_items {
                scan::spawn_probe(item.id, path, self.probe_tx.clone());
                prog.playlist.push(item);
            }
        }
        self.mark_dirty();
        self.show_toast(ToastKind::Success, format!("已添加 {n} 首曲目到播放列表"));
        n
    }

    /// 把文件夹拖入播放列表：每个文件夹自动建一个同名音乐组，内部音频归入该组
    /// 返回 (新增曲目数, 新建组数)；同名组已存在时复用该组
    pub fn add_folder_groups(&mut self, folders: Vec<PathBuf>) -> (usize, usize) {
        let (Some(pid), Some(gid)) = (self.selected_project, self.selected_program) else {
            return (0, 0);
        };
        let mut total_items = 0;
        let mut total_groups = 0;
        for folder in folders {
            let mut paths = Vec::new();
            scan::collect_audio_files(&folder, &mut paths);
            if paths.is_empty() {
                continue;
            }
            let name = folder
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "未命名文件夹".to_string());
            // 复用同名组，避免重复拖入产生重复分组
            let existing = self
                .data
                .program(pid, gid)
                .and_then(|p| p.groups.iter().find(|g| g.name == name).map(|g| g.id));
            let group_id = match existing {
                Some(id) => id,
                None => {
                    let id = self.data.new_id();
                    if let Some(prog) = self.data.program_mut(pid, gid) {
                        let mut g = MusicGroup::new(id, name);
                        g.auto_next = true;
                        prog.groups.push(g);
                    }
                    total_groups += 1;
                    id
                }
            };
            let mut new_items = Vec::new();
            for path in paths {
                if !path.is_file() || !is_audio_file(&path) {
                    continue;
                }
                let Some(stored) = self.import_audio_path(pid, &path) else {
                    continue;
                };
                let id = self.data.new_id();
                let mut item = TrackItem::new(id, stored.clone());
                item.group_id = Some(group_id);
                new_items.push((item, stored));
            }
            let n = new_items.len();
            if n == 0 {
                continue;
            }
            if let Some(prog) = self.data.program_mut(pid, gid) {
                for (item, path) in new_items {
                    scan::spawn_probe(item.id, path, self.probe_tx.clone());
                    prog.playlist.push(item);
                }
            }
            total_items += n;
        }
        if total_items > 0 {
            self.mark_dirty();
        }
        (total_items, total_groups)
    }

    /// 拖入播放列表：音频文件直接添加，文件夹自动分组
    fn drop_into_playlist(&mut self, files: Vec<PathBuf>, folders: Vec<PathBuf>) {
        let mut items = 0;
        let mut groups = 0;
        if !files.is_empty() {
            items += self.add_paths_to_playlist(files);
        }
        if !folders.is_empty() {
            let (i, g) = self.add_folder_groups(folders);
            items += i;
            groups += g;
        }
        if items == 0 {
            self.show_toast(ToastKind::Info, tr("未发现支持的音频文件"));
            return;
        }
        let msg = if groups > 0 {
            format!("已添加 {items} 首曲目，自动新建 {groups} 个音乐组")
        } else {
            format!("已添加 {items} 首曲目到播放列表")
        };
        self.show_toast(ToastKind::Success, msg);
    }

    pub fn add_paths_to_soundboard(&mut self, paths: Vec<PathBuf>) -> usize {
        let (Some(pid), Some(gid)) = (self.selected_project, self.selected_program) else {
            return 0;
        };
        let mut new_items = Vec::new();
        for path in paths {
            if !path.is_file() || !is_audio_file(&path) {
                continue;
            }
            let Some(stored) = self.import_audio_path(pid, &path) else {
                continue;
            };
            let id = self.data.new_id();
            let item = TrackItem::new(id, stored.clone());
            new_items.push((item, stored));
        }
        let n = new_items.len();
        if n == 0 {
            return 0;
        }
        if let Some(prog) = self.data.program_mut(pid, gid) {
            for (mut item, path) in new_items {
                scan::spawn_probe(item.id, path, self.probe_tx.clone());
                let slot = prog.next_free_soundboard_slot();
                item.soundboard_slot = Some(slot);
                prog.soundboard.push(item);
            }
        }
        self.mark_dirty();
        self.show_toast(ToastKind::Success, format!("已添加 {n} 个音效到音效板"));
        n
    }

    pub fn add_paths_to_queue(&mut self, paths: Vec<PathBuf>) -> usize {
        let mut new_items = Vec::new();
        for path in paths {
            if !path.is_file() || !is_audio_file(&path) {
                continue;
            }
            let id = self.data.new_id();
            let item = TrackItem::new(id, path.clone());
            new_items.push((item, path));
        }
        let n = new_items.len();
        for (item, path) in new_items {
            scan::spawn_probe(item.id, path, self.probe_tx.clone());
            self.data.player.queue.push(item);
        }
        if n > 0 {
            self.mark_dirty();
            self.show_toast(ToastKind::Success, format!("已添加 {n} 首曲目到播放队列"));
        }
        n
    }

    pub fn add_library_to_queue(&mut self, entries: Vec<LibraryEntry>, play: bool) {
        let mut first_index = None;
        for e in entries {
            let id = self.data.new_id();
            let mut item = TrackItem::new(id, PathBuf::from(&e.path));
            if !e.title.is_empty() {
                item.title = e.title.clone();
            }
            item.artist = e.artist.clone();
            item.album = e.album.clone();
            item.duration = e.duration;
            self.data.player.queue.push(item);
            if first_index.is_none() {
                first_index = Some(self.data.player.queue.len() - 1);
            }
        }
        if let Some(idx) = first_index {
            self.mark_dirty();
            if play {
                self.controller
                    .play_player(self.engine.as_ref(), &self.data, idx);
            }
        }
    }

    pub fn pick_files(&mut self, target: AddTarget) {
        let files = rfd::FileDialog::new()
            .add_filter(
                "音频文件",
                &["mp3", "flac", "wav", "ogg", "oga", "m4a", "mp4", "aac", "aiff", "aif", "caf", "mka", "mkv"],
            )
            .add_filter("所有文件", &["*"])
            .pick_files();
        if let Some(files) = files {
            match target {
                AddTarget::Playlist => {
                    if self.current_program().is_none() {
                        self.show_toast(ToastKind::Info, tr("请先创建项目和节目"));
                        return;
                    }
                    self.add_paths_to_playlist(files);
                }
                AddTarget::Soundboard => {
                    if self.current_program().is_none() {
                        self.show_toast(ToastKind::Info, tr("请先创建项目和节目"));
                        return;
                    }
                    self.add_paths_to_soundboard(files);
                }
                AddTarget::Queue => {
                    self.add_paths_to_queue(files);
                }
            }
        }
    }

    pub fn pick_folder(&mut self, target: AddTarget) {
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            let mut files = Vec::new();
            scan::collect_audio_files(&dir, &mut files);
            files.sort();
            if files.is_empty() {
                self.show_toast(ToastKind::Info, tr("该文件夹中没有找到支持的音频文件"));
                return;
            }
            match target {
                AddTarget::Playlist => {
                    if self.current_program().is_none() {
                        self.show_toast(ToastKind::Info, tr("请先创建项目和节目"));
                        return;
                    }
                    self.add_paths_to_playlist(files);
                }
                AddTarget::Soundboard => {
                    if self.current_program().is_none() {
                        self.show_toast(ToastKind::Info, tr("请先创建项目和节目"));
                        return;
                    }
                    self.add_paths_to_soundboard(files);
                }
                AddTarget::Queue => {
                    self.add_paths_to_queue(files);
                }
            }
        }
    }

    // ---------- 音乐库扫描 ----------

    pub fn add_library_folder(&mut self) {
        if self.scan.running {
            self.show_toast(ToastKind::Info, tr("正在扫描中，请稍候…"));
            return;
        }
        let Some(dir) = rfd::FileDialog::new().pick_folder() else { return };
        let folder = dir.to_string_lossy().to_string();
        if self.data.player.folders.iter().any(|f| f == &folder) {
            self.show_toast(ToastKind::Info, tr("该文件夹已在音乐库中"));
            return;
        }
        self.data.player.folders.push(folder.clone());
        self.mark_dirty();
        self.start_scan(vec![folder], false);
    }

    pub fn start_scan(&mut self, folders: Vec<String>, clear_existing: bool) {
        if self.scan.running {
            self.show_toast(ToastKind::Info, tr("正在扫描中，请稍候…"));
            return;
        }
        if folders.is_empty() {
            self.show_toast(ToastKind::Info, tr("音乐库还没有文件夹"));
            return;
        }
        if clear_existing {
            self.data.player.library.clear();
        }
        let (tx, rx) = channel();
        self.scan = ScanState {
            rx: Some(rx),
            running: true,
            scanned: 0,
        };
        self.mark_dirty();
        // 增量索引：清库时为空，否则按现有条目的 path→mtime
        let existing: std::collections::HashMap<String, u64> = if clear_existing {
            std::collections::HashMap::new()
        } else {
            self.data
                .player
                .library
                .iter()
                .map(|e| (e.path.clone(), e.mtime))
                .collect()
        };
        scan::spawn_scan(folders, existing, tx);
    }

    pub fn rescan_all(&mut self) {
        let folders = self.data.player.folders.clone();
        // 增量重扫：保留播放次数/评分等用户数据，仅更新变更文件
        self.start_scan(folders, false);
    }

    // ---------- 播放操作 ----------

    pub fn play_or_pause(&mut self) {
        if self.controller.now.is_some() && self.music_status.is_some() {
            self.controller.toggle_play_pause(self.engine.as_ref());
        } else {
            self.play_selected_or_first();
        }
    }

    pub fn play_selected_or_first(&mut self) {
        match self.mode {
            AppMode::Project => {
                let (Some(pid), Some(gid)) = (self.selected_project, self.selected_program) else {
                    return;
                };
                let Some(prog) = self.data.program(pid, gid) else { return };
                let index = self
                    .selected_item
                    .and_then(|id| prog.playlist.iter().position(|t| t.id == id))
                    .or_else(|| if prog.playlist.is_empty() { None } else { Some(0) });
                if let Some(idx) = index {
                    self.controller
                        .play_project(self.engine.as_ref(), &self.data, pid, gid, idx);
                }
            }
            AppMode::Player => {
                let idx = self
                    .selected_item
                    .and_then(|id| self.data.player.queue.iter().position(|t| t.id == id))
                    .or_else(|| if self.data.player.queue.is_empty() { None } else { Some(0) });
                if let Some(idx) = idx {
                    self.controller.play_player(self.engine.as_ref(), &self.data, idx);
                } else if let Some(path) = self.library_selected.clone() {
                    if let Some(entry) = self
                        .data
                        .player
                        .library
                        .iter()
                        .find(|e| e.path == path)
                        .cloned()
                    {
                        self.add_library_to_queue(vec![entry], true);
                    }
                }
            }
            AppMode::Home => {}
        }
    }

    /// `id` 所在音效板位置：(项目 id, 节目 id, 槽位)
    pub fn sfx_location(&self, id: u64) -> Option<(u64, u64, Option<usize>)> {
        for p in &self.data.projects {
            for g in &p.programs {
                if let Some(t) = g.soundboard.iter().find(|t| t.id == id) {
                    return Some((p.id, g.id, t.soundboard_slot));
                }
            }
        }
        None
    }

    /// 导出诊断报告（txt / json）
    pub fn export_diagnostics(&mut self, as_json: bool) {
        use diag_log::ReportSection;
        let mut sections = Vec::new();

        // 系统 / 进程
        let mut sec = ReportSection::new("系统");
        sec.add("应用版本", env!("CARGO_PKG_VERSION"));
        sec.add("操作系统", std::env::consts::OS);
        sec.add("架构", std::env::consts::ARCH);
        sec.add("数据目录", persist::data_dir().to_string_lossy().to_string());
        sec.add("CPU 占用", format!("{:.1}%", self.cpu_usage));
        sec.add("内存占用", fmt_mem(self.mem_bytes));
        sec.add("项目数", self.data.projects.len().to_string());
        sections.push(sec);

        // 音频引擎
        let mut sec = ReportSection::new("音频引擎");
        if let Some(e) = &self.engine {
            sec.add("状态", "就绪".to_string());
            sec.add("输出设备", e.device_name.clone());
            sec.add("采样率", format!("{} Hz", e.sample_rate));
            sec.add("声道", e.channels.to_string());
            sec.add("采样格式", e.sample_format.clone());
            sec.add(
                "缓冲",
                e.buffer_frames
                    .map(|n| trf("{} 帧（约 {:.1} ms）", &[&n, &(n as f32 / e.sample_rate.max(1) as f32 * 1000.0)]))
                    .unwrap_or_else(|| "设备默认".into()),
            );
        } else {
            sec.add("状态", "不可用".to_string());
            sec.add("错误", self.engine_error.clone().unwrap_or_else(|| "未知".to_string()));
        }
        sec.add("音量", format!("总 {:.0}% / 音乐 {:.0}% / 音效 {:.0}%",
            self.data.settings.master_volume * 100.0,
            self.data.settings.music_volume * 100.0,
            self.data.settings.sfx_volume * 100.0));
        sec.add("限幅器", if self.data.settings.auto_limit {
            format!("开 · 阈值 {:.1} dB · 启动 {:.1} ms / 释放 {:.0} ms",
                self.data.settings.limit_threshold_db,
                self.data.settings.limiter_attack_ms,
                self.data.settings.limiter_release_ms)
        } else { "关".into() });
        sec.add("闪避", format!("{} · 深度 {:.0}% · 阈值 {:.0} dB · 启动 {:.0} / 释放 {:.0} / 保持 {:.0} ms",
            self.data.settings.duck_sidechain.label(),
            self.data.settings.duck_amount * 100.0,
            self.data.settings.duck_threshold_db,
            self.data.settings.duck_attack_ms,
            self.data.settings.duck_release_ms,
            self.data.settings.duck_hold_ms));
        let clip_text = if self.meter_clip_until.map(|t| Instant::now() < t).unwrap_or(false) {
            "亮（实际削波）".to_string()
        } else {
            "灭".to_string()
        };
        sec.add("削波指示", clip_text);
        sections.push(sec);

        // 电平 / 播放状态
        let mut sec = ReportSection::new("播放状态");
        let mode_text = match self.mode {
            AppMode::Home => tr("首页"), AppMode::Project => tr("项目"), AppMode::Player => tr("播放器"),
        };
        sec.add("模式", mode_text);
        sec.add("当前曲目", self.controller.now.as_ref().map(|n| n.title.clone()).unwrap_or_else(|| "未在播放".into()));
        sec.add("暂停", if self.controller.paused { "是" } else { "否" }.to_string());
        sec.add("电平", format!("音乐 {}（峰值 {}）· 音效 {}（峰值 {}）· L {} / R {}（保持峰值 {}）",
            fmt_meter_db(self.meter_music), fmt_meter_db(self.meter_music_peak),
            fmt_meter_db(self.meter_sfx), fmt_meter_db(self.meter_sfx_peak),
            fmt_meter_db(self.meter_l), fmt_meter_db(self.meter_r), fmt_meter_db(self.meter_peak)));
        sec.add("随机 / 重复", format!("{} / {}",
            if self.data.settings.player_shuffle { "开" } else { "关" },
            match self.data.settings.player_repeat {
                RepeatMode::Off => "关", RepeatMode::All => "列表循环", RepeatMode::One => "单曲循环",
            }));
        sections.push(sec);

        // 远程控制
        let mut sec = ReportSection::new("远程控制");
        sec.add("OSC", if self.data.settings.osc_enabled {
            format!("监听 UDP {} · 输出 {}", self.data.settings.osc_port,
                if self.data.settings.osc_send_host.is_empty() { "关闭".into() }
                else { format!("{}:{}", self.data.settings.osc_send_host, self.data.settings.osc_send_port) })
        } else { "关闭".into() });
        sec.add("MIDI", if self.data.settings.midi_enabled {
            trf("启用 · 设备 {}", &[&if self.data.settings.midi_device.is_empty() { "第一个可用".into() } else { self.data.settings.midi_device.clone() }])
        } else { "关闭".into() });
        sections.push(sec);

        // 数据 / 备份
        let mut sec = ReportSection::new("数据");
        let backups = persist::list_backups();
        sec.add("自动备份", backups.len().to_string());
        sec.add("自动保存", if self.data.settings.auto_save { "开" } else { "关" }.to_string());
        sec.add("演出锁", if self.data.settings.performance_lock { "开" } else { "关" }.to_string());
        for p in backups.iter().take(5) {
            sec.note(trf("备份：{}", &[&p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()]));
        }
        sections.push(sec);

        let generated = chrono_like_now();
        let logs = diag_log::snapshot();
        let (content, ext, filter) = if as_json {
            match diag_log::format_json(env!("CARGO_PKG_VERSION"), &generated, &sections, &logs) {
                Ok(v) => (v, "json", "JSON 诊断报告"),
                Err(e) => {
                    self.show_toast(ToastKind::Error, format!("生成报告失败：{e}"));
                    return;
                }
            }
        } else {
            (
                diag_log::format_text(env!("CARGO_PKG_VERSION"), &generated, &sections, &logs),
                "txt",
                "文本诊断报告",
            )
        };
        let path = rfd::FileDialog::new()
            .set_title("导出诊断报告")
            .set_file_name(&format!("musiclist-diagnostics.{ext}"))
            .add_filter(filter, &[ext])
            .save_file();
        if let Some(path) = path {
            match std::fs::write(&path, content.as_bytes()) {
                Ok(()) => self.show_toast(ToastKind::Success,
                    trf("已导出诊断报告：{}", &[&path.file_name().unwrap_or_default().to_string_lossy()])),
                Err(e) => self.show_toast(ToastKind::Error, format!("写入诊断报告失败：{e}")),
            }
        }
    }

    /// 根据设置启动/停止 OSC 接收器与输出 sink（设置变更时调用）
    fn sync_osc(&mut self) {
        let enabled = self.data.settings.osc_enabled;
        let port = self.data.settings.osc_port;
        // 接收器：端口或开关变化才重建
        let need_restart = match &self.osc_receiver {
            Some(r) => !enabled || r.port != port,
            None => enabled,
        };
        if need_restart {
            self.osc_receiver = None;
            if enabled {
                match remote::OscReceiver::start(port) {
                    Ok(r) => {
                        self.osc_receiver = Some(r);
                        self.show_toast(ToastKind::Success, format!("OSC 监听已启动：UDP {port}"));
                    }
                    Err(e) => self.show_toast(ToastKind::Error, format!("OSC 启动失败：{e}")),
                }
            }
        }
        // 输出 sink：目标变化时重新注册（CueBus 不支持移除，故目标变化提示重启生效）
        let target = if self.data.settings.osc_send_host.trim().is_empty() {
            None
        } else {
            Some(format!(
                "{}:{}",
                self.data.settings.osc_send_host.trim(),
                self.data.settings.osc_send_port
            ))
        };
        if target.is_some() && self.osc_sink_target.is_none() {
            let host = self.data.settings.osc_send_host.clone();
            let sport = self.data.settings.osc_send_port;
            match remote::OscSink::new(&host, sport) {
                Ok(sink) => {
                    self.cue_bus.subscribe(Arc::new(sink));
                    self.osc_sink_target = target.clone();
                }
                Err(e) => self.show_toast(ToastKind::Error, format!("OSC 输出失败：{e}")),
            }
        } else if target.is_none() {
            self.osc_sink_target = None;
        }
    }

    /// 根据设置连接/断开 MIDI 输入
    fn sync_midi(&mut self) {
        let enabled = self.data.settings.midi_enabled;
        let device = self.data.settings.midi_device.clone();
        let want = if enabled { Some(device.clone()) } else { None };
        if self.midi_connected == want {
            return;
        }
        self.midi_receiver = None;
        self.midi_connected = None;
        if !enabled { return; }
        let (tx, rx) = std::sync::mpsc::channel();
        match remote::MidiReceiver::connect(
            if device.trim().is_empty() { None } else { Some(device.trim()) },
            tx,
        ) {
            Ok(receiver) => {
                self.midi_receiver = Some(receiver);
                self.midi_connected = Some(device);
                self.remote_rx = Some(rx);
                self.show_toast(ToastKind::Success, tr("MIDI 输入已连接"));
            }
            Err(e) => self.show_toast(ToastKind::Error, format!("MIDI 连接失败：{e}")),
        }
    }

    /// 处理本帧收到的远程控制命令
    fn handle_remote_commands(&mut self) {
        // 首次帧按需启动（避免改动构造流程）
        if self.osc_receiver.is_none() && self.osc_sink_target.is_none() {
            if self.data.settings.osc_enabled || !self.data.settings.osc_send_host.is_empty() {
                self.sync_osc();
            }
        }
        self.sync_midi();
        let mut cmds = Vec::new();
        if let Some(r) = &self.osc_receiver {
            while let Some(cmd) = r.try_recv() {
                cmds.push(cmd);
            }
        }
        if let Some(r) = &self.remote_rx {
            while let Ok(cmd) = r.try_recv() {
                cmds.push(cmd);
            }
        }
        for cmd in cmds {
            match cmd {
                remote::RemoteCommand::Play => self.play_or_pause(),
                remote::RemoteCommand::Pause => {
                    if self.controller.now.is_some() && !self.controller.paused {
                        self.controller.paused = true;
                        if let Some(e) = &self.engine { e.set_music_paused(true); }
                    }
                }
                remote::RemoteCommand::Stop => self.controller.stop(self.engine.as_ref()),
                remote::RemoteCommand::Next => self.controller.next(self.engine.as_ref(), &self.data),
                remote::RemoteCommand::Prev => self.controller.prev(self.engine.as_ref(), &self.data),
                remote::RemoteCommand::Duck(on) => {
                    self.manual_duck = on;
                }
                remote::RemoteCommand::Go => self.play_or_pause(),
                remote::RemoteCommand::StopAll => {
                    self.controller.stop(self.engine.as_ref());
                    self.stop_all_sfx_items();
                }
                remote::RemoteCommand::Cue(slot) => {
                    let idx = if slot == 0 { 0 } else { (slot - 1) as usize };
                    let abs = self.sb_page * soundboard::SB_PER_PAGE + idx;
                    let id = self
                        .selected_project
                        .zip(self.selected_program)
                        .and_then(|(pid, gid)| self.data.program(pid, gid))
                        .and_then(|p| p.sfx_at_slot(abs).map(|t| t.id));
                    if let Some(id) = id {
                        self.trigger_sfx_item(id);
                    }
                }
            }
        }
    }

    fn emit_cue_event(&self, id: u64, kind: cue_bus::CueEventKind) {
        if let Some((project_id, program_id, slot)) = self.sfx_location(id) {
            self.cue_bus.emit(cue_bus::CueEvent {
                project_id,
                program_id,
                item_id: id,
                slot,
                kind,
            });
        }
    }

    /// 按音效的触发模式触发 cue（点击音效格、数字键或「触发」按钮都走这里）
    pub fn trigger_sfx_item(&mut self, id: u64) {
        let Some(engine) = &self.engine else {
            self.show_toast(ToastKind::Error, tr("音频引擎不可用"));
            return;
        };
        let Some(item) = self.data.find_track(id).cloned() else {
            return;
        };
        let mode = item.effective_sfx_trigger();
        let playing = engine.is_sfx_playing(id);
        let res: Result<bool, String> = match mode {
            SfxTriggerMode::Once => {
                if playing {
                    Ok(false)
                } else {
                    engine.start_sfx(&item, false, false)
                }
            }
            SfxTriggerMode::Loop => {
                if playing {
                    engine.stop_sfx(id);
                    Ok(true)
                } else {
                    engine.start_sfx(&item, true, false)
                }
            }
            SfxTriggerMode::Hold => {
                if playing {
                    Ok(false)
                } else {
                    engine.start_sfx(&item, true, false)
                }
            }
            SfxTriggerMode::Toggle => {
                if playing {
                    engine.stop_sfx(id);
                    Ok(true)
                } else {
                    engine.start_sfx(&item, false, false)
                }
            }
            SfxTriggerMode::StopOthers => {
                engine.stop_other_sfx(id);
                engine.start_sfx(&item, false, true)
            }
            SfxTriggerMode::FadeStop => {
                if playing {
                    engine.stop_sfx(id);
                    Ok(true)
                } else {
                    Ok(false)
                }
            }
        };
        match res {
            Ok(true) => {
                let kind = if mode == SfxTriggerMode::Hold {
                    cue_bus::CueEventKind::HoldStart
                } else if playing
                    && matches!(
                        mode,
                        SfxTriggerMode::Loop | SfxTriggerMode::Toggle | SfxTriggerMode::FadeStop
                    )
                {
                    cue_bus::CueEventKind::Stop
                } else {
                    cue_bus::CueEventKind::Trigger
                };
                self.emit_cue_event(id, kind);
            }
            Ok(false) => {}
            Err(e) => self.show_toast(ToastKind::Error, e),
        }
    }

    /// Hold 模式松开：淡出停止
    pub fn release_sfx_item(&mut self, id: u64) {
        self.sb_hold_mouse.remove(&id);
        self.sb_hold_keys.remove(&id);
        let playing = self
            .engine
            .as_ref()
            .map(|e| e.is_sfx_playing(id))
            .unwrap_or(false);
        if let Some(engine) = &self.engine {
            engine.stop_sfx(id);
        }
        if playing {
            self.emit_cue_event(id, cue_bus::CueEventKind::Release);
        }
    }

    /// 停止单个音效（淡出）
    pub fn stop_sfx_item(&mut self, id: u64) {
        self.sb_hold_mouse.remove(&id);
        self.sb_hold_keys.retain(|k, _| *k != id);
        let playing = self
            .engine
            .as_ref()
            .map(|e| e.is_sfx_playing(id))
            .unwrap_or(false);
        if let Some(engine) = &self.engine {
            engine.stop_sfx(id);
        }
        if playing {
            self.emit_cue_event(id, cue_bus::CueEventKind::Stop);
        }
    }

    /// 停止全部音效（同时清空按住状态）
    pub fn stop_all_sfx_items(&mut self) {
        self.sb_hold_mouse.clear();
        self.sb_hold_keys.clear();
        if let Some(engine) = &self.engine {
            engine.stop_all_sfx();
        }
        self.cue_bus.emit(cue_bus::CueEvent {
            project_id: self.selected_project.unwrap_or(0),
            program_id: self.selected_program.unwrap_or(0),
            item_id: 0,
            slot: None,
            kind: cue_bus::CueEventKind::StopAll,
        });
    }

    /// 按曲目 id 播放（自动判断所在列表：项目播放列表 / 音效板 / 播放器队列）
    pub fn play_track_by_id(&mut self, id: u64) {
        for project in &self.data.projects {
            for program in &project.programs {
                if let Some(idx) = program.playlist.iter().position(|t| t.id == id) {
                    self.controller.play_project(
                        self.engine.as_ref(),
                        &self.data,
                        project.id,
                        program.id,
                        idx,
                    );
                    return;
                }
                if program.soundboard.iter().any(|t| t.id == id) {
                    self.trigger_sfx_item(id);
                    return;
                }
            }
        }
        if let Some(idx) = self.data.player.queue.iter().position(|t| t.id == id) {
            self.controller
                .play_player(self.engine.as_ref(), &self.data, idx);
        }
    }

    // ---------- 标记跳转 ----------

    /// 在当前播放位置添加标记（未播放该曲目时添加到起始点）
    pub fn add_marker_at_playhead(&mut self, item_id: u64) {
        let Some(item) = self.data.find_track(item_id).cloned() else {
            return;
        };
        let playing_this = self.controller.now.as_ref().map(|n| n.item_id) == Some(item_id)
            && self.music_status.is_some();
        let time = if playing_this {
            self.music_status
                .as_ref()
                .map(|s| s.pos_sec)
                .unwrap_or(item.start_time)
        } else {
            item.start_time
        };
        let time = (time.max(0.0) * 1000.0).round() / 1000.0;
        if let Some(t) = self.data.find_track_mut(item_id) {
            if t.markers.iter().any(|m| (m.time - time).abs() < 0.02) {
                self.show_toast(ToastKind::Info, tr("该位置已有标记"));
                return;
            }
            let n = t.markers.len() + 1;
            t.markers.push(TrackMarker {
                time,
                name: format!("标记 {n}"),
            });
            t.markers.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
        }
        self.mark_dirty();
        self.show_toast(ToastKind::Success, trf("已在 {} 添加标记", &[&fmt_time(time)]));
    }

    pub fn remove_marker(&mut self, item_id: u64, index: usize) {
        if let Some(t) = self.data.find_track_mut(item_id) {
            if index < t.markers.len() {
                t.markers.remove(index);
                self.mark_dirty();
            }
        }
    }

    /// 快速跳转到标记：正在播放该曲目则直接跳转，否则开始播放并跳转
    pub fn jump_to_marker(&mut self, item_id: u64, time: f64) {
        let Some(item) = self.data.find_track(item_id).cloned() else {
            return;
        };
        if self.data.is_sfx(item_id) {
            return;
        }
        let is_current = self.controller.now.as_ref().map(|n| n.item_id) == Some(item_id)
            && self.music_status.is_some();
        if !is_current {
            self.play_track_by_id(item_id);
        }
        let target = time.clamp(0.0, item.duration.unwrap_or(time).max(0.0));
        self.controller.seek(self.engine.as_ref(), target);
    }

    /// 打开歌词编辑器（P3-M9）：优先用已存歌词，否则自动查找同目录同名歌词文件
    pub fn open_lyric_editor(&mut self, id: u64) {
        let Some(item) = self.data.find_track(id).cloned() else {
            return;
        };
        let mut lines = item.lyrics.clone();
        let mut source = item.lyrics_source_path.clone();
        if lines.is_empty() {
            if let Some(path) = lyrics::find_sidecar(&item.path) {
                match Self::load_lyrics_from_path(&path) {
                    Ok(loaded) => {
                        lines = loaded;
                        source = path.to_string_lossy().to_string();
                        self.show_toast(ToastKind::Success, trf("已自动加载歌词：{}", &[&path.display()]));
                    }
                    Err(e) => {
                        self.show_toast(ToastKind::Error, format!("歌词加载失败：{e}"));
                    }
                }
            }
        }
        let duration = item.duration.or_else(|| item.effective_end());
        let mut st = lyrics_ui::LyricEditorState::new(id, item.title.clone(), lines, source);
        st.duration = duration;
        self.lyric_editor = Some(st);
    }

    /// 从路径加载歌词（按扩展名分派 .lrc / .mlrc.json）
    fn load_lyrics_from_path(path: &Path) -> Result<Vec<LyricLine>, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let name = path.to_string_lossy().to_ascii_lowercase();
        if name.ends_with(".mlrc.json") {
            let doc = lyrics::parse_mlrc(&text)?;
            Ok(doc.lines)
        } else {
            Ok(lyrics::parse_lrc(&text).lines)
        }
    }

    /// 保存歌词编辑器内容回曲目
    pub fn save_lyric_editor(&mut self) {
        let Some(st) = self.lyric_editor.take() else { return };
        let mut st = st;
        // 在编写阶段直接保存时，先把文本落成行（保留行时间），避免存旧歌词
        if st.phase == lyrics_ui::LyricPhase::Write {
            st.to_rhythm();
        }
        st.validate();
        if !st.validation.is_empty() {
            // 校验不通过则保留编辑器，提示用户
            self.show_toast(ToastKind::Error, trf("歌词校验失败：{}", &[&st.validation.join("；")]));
            self.lyric_editor = Some(st);
            return;
        }
        let track_id = st.track_id;
        if let Some(item) = self.data.find_track_mut(track_id) {
            item.lyrics = st.lines.clone();
            item.lyrics_source_path = st.source_path.clone();
        }
        self.mark_dirty();
        self.show_toast(ToastKind::Success, trf("歌词已保存（{} 行）", &[&st.lines.len()]));
    }

    /// 处理歌词编辑器键盘操作。返回是否消费了按键。
    fn handle_lyric_editor_keys(&mut self, ctx: &egui::Context) -> bool {
        let Some(st) = self.lyric_editor.as_mut() else {
            return false;
        };
        // 编写阶段不拦截按键（文本框正常输入），只有打节奏阶段消费打点键
        if st.phase != lyrics_ui::LyricPhase::Rhythm {
            return false;
        }
        // 输入框聚焦时不拦截
        if ctx.memory(|m| m.focused().is_some()) {
            return false;
        }
        let pos = self.music_status.as_ref().map(|m| m.pos_sec).unwrap_or(0.0);
        let mut consumed = false;
        let mut close = false;
        ctx.input(|i| {
            // 卡拉OK打点：按下=字开始，松开=字结束（按住时长就是唱这个字的时长）
            if i.key_pressed(egui::Key::Space) {
                st.stamp_start(pos);
                consumed = true;
            }
            if i.key_released(egui::Key::Space) {
                st.stamp_end(pos);
                consumed = true;
            }
            if i.key_pressed(egui::Key::ArrowUp) {
                st.selected = st.selected.saturating_sub(1);
                st.char_cursor = 0;
                consumed = true;
            }
            if i.key_pressed(egui::Key::ArrowDown) {
                st.selected = (st.selected + 1).min(st.lines.len().saturating_sub(1));
                st.char_cursor = 0;
                consumed = true;
            }
            if i.key_pressed(egui::Key::ArrowLeft) {
                st.char_cursor = st.char_cursor.saturating_sub(1);
                consumed = true;
            }
            if i.key_pressed(egui::Key::ArrowRight) {
                let n = st.lines.get(st.selected).map(|l| l.char_count()).unwrap_or(0);
                st.char_cursor = (st.char_cursor + 1).min(n);
                consumed = true;
            }
            if i.key_pressed(egui::Key::Backspace) {
                st.undo_stamp();
                consumed = true;
            }
            if i.key_pressed(egui::Key::Enter) {
                // Enter 确认：跳到下一句首字
                st.selected = (st.selected + 1).min(st.lines.len().saturating_sub(1));
                st.char_cursor = 0;
                consumed = true;
            }
            if i.key_pressed(egui::Key::Escape) {
                close = true;
                consumed = true;
            }
        });
        if close {
            self.save_lyric_editor();
        }
        consumed
    }

    /// 当前播放曲目的歌词视图数据（行、当前行、位置、偏移）
    fn current_lyrics(&self) -> Option<(Vec<LyricLine>, lyrics_ui::LyricBarState, f64, i32)> {
        let now_id = self.controller.now.as_ref().map(|n| n.item_id)?;
        let item = self.data.find_track(now_id)?;
        if item.lyrics.is_empty() {
            return None;
        }
        let pos = self.music_status.as_ref().map(|m| m.pos_sec).unwrap_or(0.0);
        let state = lyrics_ui::LyricBarState {
            line: lyrics::current_line(&item.lyrics, pos, item.lyrics_offset_ms),
        };
        Some((item.lyrics.clone(), state, pos, item.lyrics_offset_ms))
    }

    /// vMix GT 字幕推送（P3-M10）：配置变更重建推送器，仅在文本变化时推送。
    fn push_vmix(&mut self) {
        let fp = vmix::VmixSender::fingerprint(&self.data.settings.vmix);
        if fp != self.vmix_fingerprint {
            self.vmix_sender = vmix::VmixSender::new(&self.data.settings.vmix);
            self.vmix_fingerprint = fp;
            self.vmix_last_now.clear();
            self.vmix_last_lyric.clear();
        }
        let cfg = self.data.settings.vmix.clone();
        if !cfg.enabled {
            return;
        }
        let now_title = self.controller.now.as_ref().map(|n| {
            let artist = self.data.find_track(n.item_id).map(|t| t.artist.clone()).unwrap_or_default();
            if artist.is_empty() { n.title.clone() } else { format!("{} - {}", n.title, artist) }
        }).unwrap_or_default();
        let has_music = self.controller.now.is_some() && self.music_status.is_some();

        // 当前播放字段
        if now_title != self.vmix_last_now {
            if has_music || cfg.clear_on_stop {
                self.vmix_sender.send(&cfg.now_field, &now_title);
            }
            self.vmix_last_now = now_title.clone();
        }

        // 歌词字段：当前句，仅文本变化时推送
        let lyric_text = if has_music {
            self.current_lyrics().and_then(|(lines, state, _, _)| {
                state.line.and_then(|i| lines.get(i)).map(|l| l.text.clone())
            }).unwrap_or_default()
        } else {
            String::new()
        };
        if lyric_text != self.vmix_last_lyric {
            if has_music || cfg.clear_on_stop {
                self.vmix_sender.send(&cfg.lyric_field, &lyric_text);
            }
            self.vmix_last_lyric = lyric_text.clone();
        }
    }

    /// 绘制歌词编辑器弹窗
    fn ui_lyric_editor_window(&mut self, ctx: &egui::Context) {
        if self.lyric_editor.is_none() {
            return;
        }
        let p = self.p;
        let pos = self.music_status.as_ref().map(|m| m.pos_sec).unwrap_or(0.0);
        let playing = self.controller.now.is_some() && !self.controller.paused;
        let mut action = lyrics_ui::EditorAction::None;
        let mut import_lrc = false;
        let mut import_mlrc = false;
        let mut export_lrc = false;
        let mut export_mlrc = false;
        let mut window_open = true;
        egui::Window::new(tr("歌词编辑器"))
            .id(egui::Id::new("lyric_editor_window"))
            .open(&mut window_open)
            .resizable(true)
            .default_size(egui::vec2(560.0, 560.0))
            .min_size(egui::vec2(420.0, 380.0))
            .vscroll(false)
            .show(ctx, |ui| {
                if let Some(st) = self.lyric_editor.as_mut() {
                    action = lyrics_ui::ui_lyrics_editor(ui, &p, st, pos, playing);
                }
            });
        match action {
            lyrics_ui::EditorAction::Close => self.lyric_editor = None,
            lyrics_ui::EditorAction::Save => self.save_lyric_editor(),
            lyrics_ui::EditorAction::ImportLrc => import_lrc = true,
            lyrics_ui::EditorAction::ImportMlrc => import_mlrc = true,
            lyrics_ui::EditorAction::ExportLrc => export_lrc = true,
            lyrics_ui::EditorAction::ExportMlrc => export_mlrc = true,
            lyrics_ui::EditorAction::AutoFind => self.auto_find_lyrics(),
            lyrics_ui::EditorAction::PlayPause => {
                // 若当前没在播放编辑曲目，先起播再切换
                let editing_id = self.lyric_editor.as_ref().map(|s| s.track_id);
                if self.controller.now.as_ref().map(|n| n.item_id) != editing_id {
                    if let Some(id) = editing_id {
                        self.play_track_by_id(id);
                    }
                } else {
                    self.controller.toggle_play_pause(self.engine.as_ref());
                }
            }
            lyrics_ui::EditorAction::JumpLineStart => {
                if let Some(st) = self.lyric_editor.as_ref() {
                    let t = st.lines.get(st.selected).map(|l| l.time).unwrap_or(0.0);
                    self.editor_seek_to(t);
                }
            }
            lyrics_ui::EditorAction::JumpCharTime => {
                // 点字仅选中目标；只有编辑曲目正在播放时才把播放头移到该字时间，
                // 避免用户单纯想选字时意外起播。
                let editing_id = self.lyric_editor.as_ref().map(|s| s.track_id);
                let is_playing = self.controller.now.as_ref().map(|n| n.item_id) == editing_id
                    && self.music_status.is_some();
                if is_playing {
                    if let Some(st) = self.lyric_editor.as_ref() {
                        let t = st.lines.get(st.selected).and_then(|l| l.char_times.get(st.char_cursor))
                            .copied()
                            .or_else(|| st.lines.get(st.selected).map(|l| l.time))
                            .unwrap_or(0.0);
                        self.editor_seek_to(t);
                    }
                }
            }
            lyrics_ui::EditorAction::None => {}
        }
        if !window_open {
            self.lyric_editor = None;
        }
        if import_lrc {
            self.import_lyrics(false);
        }
        if import_mlrc {
            self.import_lyrics(true);
        }
        if export_lrc {
            self.export_lyrics(false);
        }
        if export_mlrc {
            self.export_lyrics(true);
        }
    }

    /// 自动查找歌词（重新扫描曲目同目录）
    fn auto_find_lyrics(&mut self) {
        let Some(st) = self.lyric_editor.as_ref() else { return };
        let track_id = st.track_id;
        let Some(item) = self.data.find_track(track_id).cloned() else { return };
        if let Some(path) = lyrics::find_sidecar(&item.path) {
            match Self::load_lyrics_from_path(&path) {
                Ok(loaded) => {
                    if let Some(st) = self.lyric_editor.as_mut() {
                        st.set_lines(loaded.clone());
                        st.source_path = path.to_string_lossy().to_string();
                    }
                    self.show_toast(ToastKind::Success, trf("已查找并载入 {} 行歌词，点「下一步：打节奏」开始打点", &[&loaded.len()]));
                }
                Err(e) => self.show_toast(ToastKind::Error, format!("歌词加载失败：{e}")),
            }
        } else {
            self.show_toast(ToastKind::Info, tr("同目录未找到 .mlrc.json / .lrc 歌词文件"));
        }
    }

    /// 导入歌词文件（private = true 载入私有格式，false 载入 LRC）
    fn import_lyrics(&mut self, private: bool) {
        let mut fd = rfd::FileDialog::new();
        fd = fd.add_filter(if private { "私有歌词" } else { "LRC 歌词" }, if private { &["json"] } else { &["lrc"] });
        let Some(path) = fd.pick_file() else { return };
        match Self::load_lyrics_from_path(&path) {
            Ok(loaded) => {
                if let Some(st) = self.lyric_editor.as_mut() {
                    st.set_lines(loaded.clone());
                    st.source_path = path.to_string_lossy().to_string();
                }
                self.show_toast(ToastKind::Success, trf("已导入 {} 行歌词，点「下一步：打节奏」开始打点", &[&loaded.len()]));
            }
            Err(e) => self.show_toast(ToastKind::Error, format!("歌词导入失败：{e}")),
        }
    }

    /// 导出歌词文件
    fn export_lyrics(&mut self, private: bool) {
        let Some(st) = self.lyric_editor.as_ref() else { return };
        let mut st = st.clone();
        st.sync_text();
        let (text, filter_name, ext) = if private {
            let doc = lyrics::MlrcDoc {
                version: 1,
                title: st.title.clone(),
                artist: String::new(),
                album: String::new(),
                offset_ms: 0,
                lines: st.lines.clone(),
            };
            (lyrics::export_mlrc(&doc).unwrap_or_default(), "私有歌词", "json")
        } else {
            let doc = lyrics::LrcDoc {
                title: st.title.clone(),
                artist: String::new(),
                album: String::new(),
                offset_ms: 0,
                lines: st.lines.clone(),
            };
            (lyrics::export_lrc(&doc), "LRC 歌词", "lrc")
        };
        let suggested = format!("{}.{}", st.title, ext);
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(&suggested)
            .add_filter(filter_name, &[ext])
            .save_file()
        else { return };
        match std::fs::write(&path, text) {
            Ok(()) => self.show_toast(ToastKind::Success, trf("歌词已导出到 {}", &[&path.display()])),
            Err(e) => self.show_toast(ToastKind::Error, format!("歌词导出失败：{e}")),
        }
    }

    /// 跳转到歌词行时间（P3-M9）：播放本曲并 seek 到行时间；考虑歌词偏移。
    pub fn jump_to_lyric_line(&mut self, item_id: u64, time: f64) {
        let Some(item) = self.data.find_track(item_id).cloned() else { return };
        if self.data.is_sfx(item_id) {
            return;
        }
        // 行时间 = 显示时间 - 偏移；seek 用绝对曲目时间
        let shifted = time - item.lyrics_offset_ms as f64 / 1000.0;
        let target = shifted.clamp(0.0, item.duration.unwrap_or(shifted).max(0.0));
        let is_current = self.controller.now.as_ref().map(|n| n.item_id) == Some(item_id)
            && self.music_status.is_some();
        if !is_current {
            self.play_track_by_id(item_id);
        }
        self.controller.seek(self.engine.as_ref(), target);
    }

    /// 歌词编辑器内 seek：确保正在播放编辑曲目后跳到目标时间
    fn editor_seek_to(&mut self, target: f64) {
        let editing_id = self.lyric_editor.as_ref().map(|s| s.track_id);
        let is_current = self.controller.now.as_ref().map(|n| n.item_id) == editing_id
            && self.music_status.is_some();
        if !is_current {
            if let Some(id) = editing_id {
                self.play_track_by_id(id);
            }
        }
        self.controller.seek(self.engine.as_ref(), target.max(0.0));
    }

    /// 跳转到上一个 / 下一个标记（dir < 0 上一个，dir > 0 下一个）
    pub fn jump_adjacent_marker(&mut self, dir: i32) {
        let now_id = self.controller.now.as_ref().map(|n| n.item_id);
        let item_id = now_id.or(self.selected_item);
        let Some(id) = item_id else { return };
        if self.data.is_sfx(id) {
            return;
        }
        let Some(item) = self.data.find_track(id).cloned() else {
            return;
        };
        if item.markers.is_empty() {
            return;
        }
        let mut times: Vec<f64> = item.markers.iter().map(|m| m.time).collect();
        times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let pos = if now_id == Some(id) {
            self.music_status
                .as_ref()
                .map(|s| s.pos_sec)
                .unwrap_or(item.start_time)
        } else {
            item.start_time
        };
        let target = if dir >= 0 {
            times.iter().copied().find(|t| *t > pos + 0.08)
        } else {
            times.iter().rev().copied().find(|t| *t < pos - 0.08)
        };
        if let Some(t) = target {
            self.jump_to_marker(id, t);
        }
    }

    /// 列表重排后，让当前播放索引跟随正在播放的曲目 id
    pub fn sync_playback_index(&mut self) {
        let Some(now) = self.controller.now.clone() else {
            return;
        };
        match now.source {
            crate::controller::PlaySource::Project {
                project_id,
                program_id,
                ..
            } => {
                let new_idx = self
                    .data
                    .program(project_id, program_id)
                    .and_then(|g| g.playlist.iter().position(|t| t.id == now.item_id));
                if let Some(idx) = new_idx {
                    if let Some(n) = &mut self.controller.now {
                        if let crate::controller::PlaySource::Project { index, .. } = &mut n.source {
                            *index = idx;
                        }
                    }
                }
            }
            crate::controller::PlaySource::Player { .. } => {
                let new_idx = self
                    .data
                    .player
                    .queue
                    .iter()
                    .position(|t| t.id == now.item_id);
                if let Some(idx) = new_idx {
                    if let Some(n) = &mut self.controller.now {
                        if let crate::controller::PlaySource::Player { index } = &mut n.source {
                            *index = idx;
                        }
                    }
                }
            }
        }
    }

    // ---------- 对话框与提示 ----------

    pub fn open_input_dialog(&mut self, title: &str, hint: &str, value: &str, action: DialogAction) {
        self.dialog = Some(InputDialog {
            title: title.to_string(),
            hint: hint.to_string(),
            value: value.to_string(),
            action,
            focus: true,
        });
    }

    pub fn open_confirm(&mut self, title: &str, message: &str, confirm_label: &str, action: ConfirmAction) {
        self.confirm = Some(ConfirmDialog {
            title: title.to_string(),
            message: message.to_string(),
            confirm_label: confirm_label.to_string(),
            action,
        });
    }

    fn apply_dialog_action(&mut self, action: DialogAction, value: String) {
        match action {
            DialogAction::RenameProject(id) => {
                if let Some(p) = self.data.project_mut(id) {
                    p.name = value;
                }
                self.mark_dirty();
            }
            DialogAction::NewProgram(pid) => self.create_program(pid, value),
            DialogAction::RenameProgram(pid, gid) => {
                if let Some(g) = self.data.program_mut(pid, gid) {
                    g.name = value;
                }
                self.mark_dirty();
            }
            DialogAction::RenameTrack(id) => {
                if let Some(t) = self.data.find_track_mut(id) {
                    t.title = value;
                }
                self.mark_dirty();
            }
            DialogAction::NewGroup {
                project_id,
                program_id,
            } => {
                let new_gid = self.data.new_id();
                let selected_id = self.selected_item;
                if let Some(prog) = self.data.program_mut(project_id, program_id) {
                    let mut g = MusicGroup::new(new_gid, value);
                    g.auto_next = true;
                    prog.groups.push(g);
                    // 当前选中的曲目若在播放列表中，自动移入新组
                    if let Some(sel) = selected_id {
                        if let Some(pos) = prog.playlist.iter().position(|t| t.id == sel) {
                            let mut item = prog.playlist.remove(pos);
                            item.group_id = Some(new_gid);
                            prog.playlist.push(item);
                        }
                    }
                }
                self.mark_dirty();
                self.sync_playback_index();
            }
            DialogAction::RenameGroup {
                project_id,
                program_id,
                group_id,
            } => {
                if let Some(prog) = self.data.program_mut(project_id, program_id) {
                    if let Some(g) = prog.groups.iter_mut().find(|g| g.id == group_id) {
                        g.name = value;
                    }
                }
                self.mark_dirty();
            }
            DialogAction::RenameSfxPage {
                project_id,
                program_id,
                page,
            } => {
                if let Some(prog) = self.data.program_mut(project_id, program_id) {
                    prog.page_mut(page).name = value.trim().to_string();
                }
                self.mark_dirty();
            }
            DialogAction::EditSfxPageNotes {
                project_id,
                program_id,
                page,
            } => {
                if let Some(prog) = self.data.program_mut(project_id, program_id) {
                    prog.page_mut(page).notes = value;
                }
                self.mark_dirty();
            }
        }
    }

    fn apply_confirm_action(&mut self, action: ConfirmAction) {
        match action {
            ConfirmAction::DeleteProject(id) => self.delete_project(id),
            ConfirmAction::DeleteProgram {
                project_id,
                program_id,
            } => self.delete_program(project_id, program_id),
            ConfirmAction::ClearPlaylist {
                project_id,
                program_id,
            } => {
                if self.controller.is_playing_program(project_id, program_id) {
                    self.controller.stop(self.engine.as_ref());
                }
                if let Some(prog) = self.data.program_mut(project_id, program_id) {
                    prog.playlist.clear();
                }
                self.selected_set.retain(|id| self.data.find_track(*id).is_some());
                if self
                    .selected_item
                    .map(|id| self.data.find_track(id).is_none())
                    .unwrap_or(false)
                {
                    self.selected_item = self.selected_set.iter().next().copied();
                }
                self.mark_dirty();
            }
            ConfirmAction::ClearQueue => {
                if self.mode == AppMode::Player
                    && matches!(
                        self.controller.now.as_ref().map(|n| &n.source),
                        Some(crate::controller::PlaySource::Player { .. })
                    )
                {
                    self.controller.stop(self.engine.as_ref());
                }
                self.data.player.queue.clear();
                self.clear_selection();
                self.mark_dirty();
            }
            ConfirmAction::RemoveFolder(folder) => {
                self.data.player.folders.retain(|f| f != &folder);
                self.data.player.library.retain(|e| e.folder != folder);
                if self.selected_folder.as_deref() == Some(folder.as_str()) {
                    self.selected_folder = None;
                }
                if self
                    .library_selected
                    .as_ref()
                    .map(|p| !self.data.player.library.iter().any(|e| &e.path == p))
                    .unwrap_or(false)
                {
                    self.library_selected = None;
                }
                self.mark_dirty();
            }
            ConfirmAction::ExitApp => {
                self.allow_close = true;
                self.save_now();
                self.request_close = true;
            }
            ConfirmAction::UnlockPerformance => {
                self.data.settings.performance_lock = false;
                self.mark_dirty();
                self.show_toast(ToastKind::Success, tr("演出锁已解除：可以继续编辑"));
            }
            ConfirmAction::ImportRundown { project_id, program } => {
                self.finish_import_rundown(project_id, program);
            }
        }
    }

    // ---------- 节目单导入导出 ----------

    /// 导出当前选中节目单（JSON / CSV / 可打印 cue 表）
    pub fn export_rundown(&mut self, kind: crate::app::rundown::RundownFormat) {
        let (Some(pid), Some(gid)) = (self.selected_project, self.selected_program) else {
            self.show_toast(ToastKind::Info, tr("请先选择一个节目"));
            return;
        };
        let Some(prog) = self.data.program(pid, gid).cloned() else {
            self.show_toast(ToastKind::Error, tr("节目不存在"));
            return;
        };
        let safe_name: String = prog
            .name
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect();
        let (ext, filter, content) = match kind {
            crate::app::rundown::RundownFormat::Json => (
                "rundown.json",
                "JSON 节目单",
                match crate::app::rundown::export_json(&prog) {
                    Ok(v) => v,
                    Err(e) => {
                        self.show_toast(ToastKind::Error, format!("导出失败：{e}"));
                        return;
                    }
                },
            ),
            crate::app::rundown::RundownFormat::Csv => (
                "csv",
                "CSV 表格",
                crate::app::rundown::export_csv(&prog),
            ),
            crate::app::rundown::RundownFormat::CueHtml => (
                "html",
                "可打印 cue 表 (HTML)",
                crate::app::rundown::export_cue_html(&prog),
            ),
        };
        let path = rfd::FileDialog::new()
            .set_title(&trf("导出节目单 · {}", &[&prog.name]))
            .set_file_name(&format!("{safe_name}.{ext}"))
            .add_filter(filter, &[ext])
            .save_file();
        let Some(path) = path else { return };
        match std::fs::write(&path, content.as_bytes()) {
            Ok(()) => self.show_toast(
                ToastKind::Success,
                trf("已导出：{}", &[&path.file_name().unwrap_or_default().to_string_lossy()]),
            ),
            Err(e) => self.show_toast(ToastKind::Error, format!("写入失败：{e}")),
        }
    }

    /// 从 JSON / CSV 导入节目单，确认后作为新节目追加到当前项目
    pub fn import_rundown(&mut self) {
        if self.data.settings.performance_lock {
            self.show_toast(ToastKind::Info, tr("演出锁已开启，请先解锁"));
            return;
        }
        let Some(pid) = self.selected_project else {
            self.show_toast(ToastKind::Info, tr("请先选择一个项目"));
            return;
        };
        let path = rfd::FileDialog::new()
            .set_title("导入节目单（JSON / CSV）")
            .add_filter("节目单", &["json", "csv"])
            .pick_file();
        let Some(path) = path else { return };
        let prog = match crate::app::rundown::import_auto(&path) {
            Ok(p) => p,
            Err(e) => {
                self.show_toast(ToastKind::Error, format!("导入失败：{e}"));
                return;
            }
        };
        self.open_confirm(
            "导入节目单",
            &format!(
                "将「{}」作为新节目导入到当前项目：{} 首音乐、{} 条音效。
导入后需要重新链接音频文件（CSV 仅含文件名）。",
                prog.name,
                prog.playlist.len(),
                prog.soundboard.len()
            ),
            "导入",
            ConfirmAction::ImportRundown { project_id: pid, program: prog },
        );
    }

    fn finish_import_rundown(&mut self, project_id: u64, mut program: crate::model::Program) {
        // 重新分配所有 id，避免与现有项目/曲目冲突
        let gid = self.data.new_id();
        program.id = gid;
        let old_groups = program.groups.clone();
        let mut id_map = std::collections::HashMap::new();
        for g in &mut program.groups {
            let old = g.id;
            g.id = self.data.new_id();
            id_map.insert(old, g.id);
        }
        for t in program.playlist.iter_mut().chain(program.soundboard.iter_mut()) {
            t.id = self.data.new_id();
            if let Some(gid) = t.group_id {
                t.group_id = id_map.get(&gid).copied();
            }
        }
        let _ = old_groups;
        let name = program.name.clone();
        let counts = (program.playlist.len(), program.soundboard.len());
        if let Some(proj) = self.data.project_mut(project_id) {
            proj.programs.push(program);
        } else {
            return;
        }
        self.selected_project = Some(project_id);
        self.selected_program = Some(gid);
        self.clear_selection();
        self.sb_page = 0;
        self.expanded_projects.insert(project_id);
        self.record_recent_project(project_id);
        self.mark_dirty();
        self.show_toast(
            ToastKind::Success,
            trf("已导入节目「{name}」：{} 首音乐 / {} 条音效（请重链音频文件）", &[&counts.0, &counts.1]),
        );
    }

    // ---------- 每帧轮询 ----------

    fn poll_engine(&mut self) {
        if let Some(engine) = &self.engine {
            engine.set_manual_duck(self.duck_active());
            self.controller.poll(Some(engine), &self.data);
            self.music_status = engine.music_status();
            self.sfx_states = engine.sfx_status();
            let m = engine.meter_levels();
            self.meter_l += (m.left - self.meter_l) * 0.35;
            self.meter_r += (m.right - self.meter_r) * 0.35;
            self.meter_music += (m.music - self.meter_music) * 0.35;
            self.meter_sfx += (m.sfx - self.meter_sfx) * 0.35;
            self.limiter_gr = m.limiter_gr;
            let now = Instant::now();
            let hold = self.data.settings.meter_peak_hold_ms;
            update_meter_peak(
                &mut self.meter_peak,
                &mut self.meter_peak_at,
                m.left.max(m.right),
                now,
                hold,
            );
            update_meter_peak(
                &mut self.meter_music_peak,
                &mut self.meter_music_peak_at,
                m.music,
                now,
                hold,
            );
            update_meter_peak(
                &mut self.meter_sfx_peak,
                &mut self.meter_sfx_peak_at,
                m.sfx,
                now,
                hold,
            );
            if m.clip_seq != self.last_clip_seq {
                self.last_clip_seq = m.clip_seq;
                self.meter_clip_until = Some(now + Duration::from_millis(1500));
            }
        } else {
            self.music_status = None;
            self.sfx_states.clear();
            self.meter_l = 0.0;
            self.meter_r = 0.0;
            self.meter_music = 0.0;
            self.meter_sfx = 0.0;
            self.meter_peak = 0.0;
            self.meter_music_peak = 0.0;
            self.meter_sfx_peak = 0.0;
            self.limiter_gr = 0.0;
        }
        if let Some(err) = self.controller.last_error.take() {
            self.show_toast(ToastKind::Error, err);
        }
    }

    fn poll_background(&mut self) {
        // 设备热插拔：诊断/设备弹窗打开时每 2 秒刷新一次设备列表
        if self.show_device_popup
            && self.audio_devices_checked.elapsed() > Duration::from_secs(2)
        {
            self.audio_devices_checked = Instant::now();
            let list = AudioEngine::list_devices();
            if list != self.audio_devices {
                self.audio_devices = list;
            }
        }
        // 音乐库扫描消息
        let mut scan_msgs = Vec::new();
        if let Some(rx) = &self.scan.rx {
            while let Ok(m) = rx.try_recv() {
                scan_msgs.push(m);
            }
        }
        let mut scan_done = false;
        for m in scan_msgs {
            match m {
                ScanMsg::Entry(entry) => {
                    if let Some(old) = self
                        .data
                        .player
                        .library
                        .iter_mut()
                        .find(|e| e.path == entry.path)
                    {
                        // 保留用户数据（评分/播放次数/最近播放）
                        let rating = old.rating;
                        let play_count = old.play_count;
                        let last_played = old.last_played;
                        *old = entry;
                        old.rating = rating;
                        old.play_count = play_count;
                        old.last_played = last_played;
                    } else {
                        self.data.player.library.push(entry);
                        self.scan.scanned += 1;
                    }
                }
                ScanMsg::Unchanged => {}
                ScanMsg::Done => scan_done = true,
            }
        }
        if scan_done {
            self.scan.running = false;
            self.scan.rx = None;
            let n = self.scan.scanned;
            self.mark_dirty();
            self.show_toast(ToastKind::Success, format!("音乐库扫描完成，共 {n} 首"));
        }
        // 曲目探测结果
        let mut probes = Vec::new();
        while let Ok(m) = self.probe_rx.try_recv() {
            probes.push(m);
        }
        if !probes.is_empty() {
            for msg in probes {
                if let Some(t) = self.data.find_track_mut(msg.id) {
                    if t.duration.is_none() {
                        t.duration = msg.duration;
                    }
                    if let Some(title) = msg.title {
                        let stem = t
                            .path
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_default();
                        if t.title == stem {
                            t.title = title;
                        }
                    }
                    if t.artist.is_empty() {
                        if let Some(artist) = msg.artist {
                            t.artist = artist;
                        }
                    }
                    if t.album.is_empty() {
                        if let Some(album) = msg.album {
                            t.album = album;
                        }
                    }
                    if msg.replay_gain_db.is_some() {
                        t.replay_gain_db = msg.replay_gain_db;
                    }
                    if msg.replay_peak.is_some() {
                        t.replay_peak = msg.replay_peak;
                    }
                }
            }
            self.mark_dirty();
        }
        // 缺失文件自动查找结果
        let mut search_done: Option<Vec<(u64, PathBuf)>> = None;
        let mut search_failed = false;
        if let Some(dlg) = &mut self.missing_dialog {
            if let Some(rx) = &dlg.search_rx {
                match rx.try_recv() {
                    Ok(list) => {
                        dlg.searching = false;
                        dlg.search_rx = None;
                        search_done = Some(list);
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        dlg.searching = false;
                        dlg.search_rx = None;
                        search_failed = true;
                    }
                }
            }
        }
        if let Some(list) = search_done {
            if let Some(dlg) = &mut self.missing_dialog {
                dlg.found = list.into_iter().collect();
            }
        }
        if search_failed {
            if let Some(dlg) = &mut self.missing_dialog {
                dlg.error = Some("自动查找意外中断，请重试".to_string());
            }
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let (hovered, dropped, pointer) = ctx.input(|i| {
            (
                i.raw
                    .hovered_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect::<Vec<_>>(),
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect::<Vec<_>>(),
                i.pointer.latest_pos(),
            )
        });
        if !hovered.is_empty() {
            self.paint_file_drop_feedback(ctx, pointer);
        }
        if dropped.is_empty() {
            return;
        }
        if self.block_edit("拖入文件") {
            return;
        }
        let mut files = Vec::new();
        let mut folders = Vec::new();
        for path in dropped {
            if path.is_dir() {
                folders.push(path);
            } else if is_audio_file(&path) {
                files.push(path);
            }
        }
        if files.is_empty() && folders.is_empty() {
            self.show_toast(ToastKind::Info, tr("未发现支持的音频文件"));
            return;
        }
        let pos = pointer.unwrap_or(egui::Pos2::ZERO);
        match self.mode {
            AppMode::Project => {
                if self.current_program().is_none() {
                    self.show_toast(ToastKind::Info, tr("请先创建项目和节目，再拖入音频文件"));
                    return;
                }
                // 根据释放位置判断：落在音效板区域 → 音效；落在播放列表区域 → 音乐
                let into_soundboard = self.soundboard_rect.contains(pos);
                let into_playlist = self.playlist_rect.contains(pos);
                if into_soundboard && !into_playlist {
                    // 文件夹作为音效来源时展开为其中的音频，逐个添加为音效
                    let mut all = files;
                    for f in &folders {
                        scan::collect_audio_files(f, &mut all);
                    }
                    if all.is_empty() {
                        self.show_toast(ToastKind::Info, tr("未发现支持的音频文件"));
                        return;
                    }
                    self.add_paths_to_soundboard(all);
                } else {
                    self.drop_into_playlist(files, folders);
                }
            }
            AppMode::Player => {
                let mut all = files;
                for f in &folders {
                    scan::collect_audio_files(f, &mut all);
                }
                if all.is_empty() {
                    self.show_toast(ToastKind::Info, tr("未发现支持的音频文件"));
                    return;
                }
                self.add_paths_to_queue(all);
            }
            AppMode::Home => {
                self.switch_mode(AppMode::Player);
                let mut all = files;
                for f in &folders {
                    scan::collect_audio_files(f, &mut all);
                }
                if !all.is_empty() {
                    self.add_paths_to_queue(all);
                }
            }
        }
    }

    /// 外部文件拖入悬停时的目标区域高亮与提示
    fn paint_file_drop_feedback(&self, ctx: &egui::Context, pointer: Option<egui::Pos2>) {
        let p = self.p;
        let pos = pointer.unwrap_or(egui::Pos2::ZERO);
        let (highlight, text): (Rect, &str) = match self.mode {
            AppMode::Project => {
                let into_soundboard = self.soundboard_rect.contains(pos);
                let into_playlist = self.playlist_rect.contains(pos);
                if into_soundboard && !into_playlist {
                    (
                        self.soundboard_rect,
                        "松手后添加到音效板（文件夹内音频逐个添加为音效）",
                    )
                } else {
                    (
                        self.playlist_rect,
                        "松手后添加到播放列表（拖入文件夹会自动按文件夹分组）",
                    )
                }
            }
            AppMode::Player => (self.queue_rect, "松手后添加到播放队列"),
            AppMode::Home => (
                Rect::NOTHING,
                "松手后添加到播放队列（将进入播放器模式）",
            ),
        };
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("file-drop-feedback"),
        ));
        if highlight.width() > 0.0 && highlight.height() > 0.0 {
            let tint = Color32::from_rgba_unmultiplied(
                p.accent.r(),
                p.accent.g(),
                p.accent.b(),
                if p.dark { 34 } else { 22 },
            );
            painter.rect_filled(highlight, CornerRadius::same(10), tint);
            painter.rect_stroke(
                highlight,
                CornerRadius::same(10),
                Stroke::new(2.0_f32, p.accent),
                StrokeKind::Inside,
            );
        }
        let galley = painter.layout_no_wrap(
            text.to_string(),
            FontId::proportional(13.0),
            p.text,
        );
        let size = galley.size() + egui::vec2(22.0, 12.0);
        let mut top_left = pos + egui::vec2(16.0, 16.0);
        let screen = ctx.input(|i| i.screen_rect());
        if top_left.x + size.x > screen.right() - 8.0 {
            top_left.x = (screen.right() - 8.0 - size.x).max(screen.left() + 8.0);
        }
        if top_left.y + size.y > screen.bottom() - 8.0 {
            top_left.y = pos.y - size.y - 12.0;
        }
        let badge = Rect::from_min_size(top_left, size);
        painter.rect_filled(badge, CornerRadius::same(8), p.card_bg);
        painter.rect_stroke(
            badge,
            CornerRadius::same(8),
            Stroke::new(1.5_f32, p.accent),
            StrokeKind::Inside,
        );
        painter.galley(
            badge.min + egui::vec2(11.0, 6.0),
            galley,
            p.text,
        );
    }

    /// 处理快捷键录制（在 update 早期调用）
    fn handle_hotkey_recording(&mut self, ctx: &egui::Context) -> bool {
        let Some(target) = self.recording.clone() else {
            return false;
        };
        let ev = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        if let Some((key, modifiers)) = ev {
            if key == egui::Key::Escape && modifiers.is_none() {
                self.recording = None;
                return true;
            }
            let binding = if matches!(key, egui::Key::Backspace | egui::Key::Delete)
                && modifiers.is_none()
            {
                String::new()
            } else {
                hotkeys::format_binding(key, modifiers)
            };
            self.apply_hotkey_binding(&target, binding);
            self.recording = None;
        }
        true
    }

    pub fn apply_hotkey_binding(&mut self, target: &HotkeyTarget, binding: String) {
        if let HotkeyTarget::Track(track_id) = target {
            let id = *track_id;
            if !binding.trim().is_empty() {
                if let Err(e) = hotkeys::validate_track_binding(&self.data, &binding, id) {
                    self.show_toast(ToastKind::Error, e);
                    return;
                }
            }
            let title = self
                .data
                .find_track(id)
                .map(|t| t.title.clone())
                .unwrap_or_default();
            if let Some(t) = self.data.find_track_mut(id) {
                t.hotkey = if binding.trim().is_empty() {
                    None
                } else {
                    Some(binding.clone())
                };
            }
            self.mark_dirty();
            if binding.trim().is_empty() {
                self.show_toast(ToastKind::Info, format!("已清除「{title}」的按钮绑定"));
            } else {
                self.show_toast(
                    ToastKind::Success,
                    format!("已为「{title}」绑定 {binding}"),
                );
            }
            return;
        }
        match target {
            HotkeyTarget::PlayPause => self.data.settings.hotkeys.play_pause = binding,
            HotkeyTarget::Stop => self.data.settings.hotkeys.stop = binding,
            HotkeyTarget::PrevTrack => self.data.settings.hotkeys.prev_track = binding,
            HotkeyTarget::NextTrack => self.data.settings.hotkeys.next_track = binding,
            HotkeyTarget::AddFiles => self.data.settings.hotkeys.add_files = binding,
            HotkeyTarget::SfxPagePrev => self.data.settings.hotkeys.sfx_page_prev = binding,
            HotkeyTarget::SfxPageNext => self.data.settings.hotkeys.sfx_page_next = binding,
            HotkeyTarget::RegionStart => {
                self.data.settings.hotkeys.region_start_to_playhead = binding
            }
            HotkeyTarget::RegionEnd => {
                self.data.settings.hotkeys.region_end_to_playhead = binding
            }
            HotkeyTarget::Program {
                project_id,
                program_id,
            } => {
                if let Some(p) = self.data.program_mut(*project_id, *program_id) {
                    p.hotkey = if binding.trim().is_empty() {
                        None
                    } else {
                        Some(binding)
                    };
                }
            }
            HotkeyTarget::Group { project_id, program_id, group_id } => {
                if let Some(g) = self
                    .data
                    .program_mut(*project_id, *program_id)
                    .and_then(|p| p.groups.iter_mut().find(|g| g.id == *group_id))
                {
                    g.hotkey = if binding.trim().is_empty() {
                        None
                    } else {
                        Some(binding.clone())
                    };
                }
            }
            HotkeyTarget::Track(_) => {}
        }
        self.mark_dirty();
    }

    /// 音效板翻页（delta = -1 上一页 / +1 下一页）
    pub fn sfx_page(&mut self, delta: i32) {
        let Some(program) = self.current_program() else {
            return;
        };
        // 始终保留一个尾部空白页，便于把音效拖到新的一页
        let pages = program.soundboard_page_count();
        let cur = self.sb_page as i32;
        let next = (cur + delta).clamp(0, pages as i32 - 1);
        self.sb_page = next as usize;
    }

    /// 数字键 1-9（含小键盘）触发当前页对应音效
    fn handle_sfx_number_keys(&mut self, ctx: &egui::Context) {
        let start = self.sb_page * soundboard::SB_PER_PAGE;
        // 当前页 9 格的 (id, 有效触发模式)
        let infos: Vec<(u64, SfxTriggerMode)> = self
            .current_program()
            .map(|program| {
                (0..soundboard::SB_PER_PAGE)
                    .filter_map(|k| {
                        program
                            .sfx_at_slot(start + k)
                            .map(|t| (t.id, t.effective_sfx_trigger()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let current_ids: HashSet<u64> = infos.iter().map(|(id, _)| *id).collect();
        let keys = [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
            egui::Key::Num7,
            egui::Key::Num8,
            egui::Key::Num9,
        ];
        let (to_trigger, hold_start, hold_release) = ctx.input(|i| {
            let mut trig: Vec<u64> = Vec::new();
            let mut hstart: Vec<(u64, egui::Key)> = Vec::new();
            let mut hrel: Vec<u64> = Vec::new();
            // 松开/换页：释放不再按住的保持键
            for (id, key) in self.sb_hold_keys.iter() {
                if !i.key_down(*key) || !current_ids.contains(id) {
                    hrel.push(*id);
                }
            }
            if i.modifiers.ctrl || i.modifiers.alt {
                return (trig, hstart, hrel);
            }
            for (slot, (id, mode)) in infos.iter().enumerate() {
                let key = keys[slot];
                if *mode == SfxTriggerMode::Hold {
                    if i.key_down(key) && !self.sb_hold_keys.contains_key(id) {
                        hstart.push((*id, key));
                    }
                } else if i.key_pressed(key) {
                    trig.push(*id);
                }
            }
            (trig, hstart, hrel)
        });
        for (id, key) in hold_start {
            self.sb_hold_keys.insert(id, key);
            self.select_single(id);
            self.trigger_sfx_item(id);
        }
        for id in hold_release {
            self.sb_hold_keys.remove(&id);
            self.release_sfx_item(id);
        }
        for id in to_trigger {
            self.select_single(id);
            self.trigger_sfx_item(id);
        }
    }

    /// 检查节目快捷键，返回被触发的节目
    fn match_program_hotkey(&self, ctx: &egui::Context) -> Option<(u64, u64)> {
        for project in &self.data.projects {
            for program in &project.programs {
                if let Some(hk) = &program.hotkey {
                    if hotkeys::is_pressed(ctx, hk) {
                        return Some((project.id, program.id));
                    }
                }
            }
        }
        None
    }

    /// 组快捷键（M13）：跳到该组并播放组内第一首
    fn handle_group_hotkeys(&mut self, ctx: &egui::Context) -> bool {
        let mut hit: Option<(u64, u64, u64, usize)> = None;
        'outer: for project in &self.data.projects {
            for program in &project.programs {
                for g in &program.groups {
                    let Some(hk) = &g.hotkey else { continue };
                    if !hotkeys::is_pressed(ctx, hk) { continue; }
                    if let Some(idx) = program.playlist.iter().position(|t| t.group_id == Some(g.id)) {
                        hit = Some((project.id, program.id, g.id, idx));
                        break 'outer;
                    }
                }
            }
        }
        let Some((pid, gid, group_id, idx)) = hit else { return false };
        self.select_program(pid, gid);
        if let Some(name) = self.data.program(pid, gid)
            .and_then(|p| p.groups.iter().find(|g| g.id == group_id))
            .map(|g| g.name.clone())
        {
            if let Some(t) = self.data.program(pid, gid).and_then(|p| p.playlist.get(idx)) {
                self.select_single(t.id);
            }
            self.controller.play_project(self.engine.as_ref(), &self.data, pid, gid, idx);
            self.show_toast(ToastKind::Success, format!("组快捷键播放：{name}"));
        }
        true
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if !self.data.settings.onboarded
            || self.recording.is_some()
            || self.dialog.is_some()
            || self.confirm.is_some()
            || self.new_project.is_some()
            || self.open_project.is_some()
            || self.wave_editor.is_some()
        {
            return;
        }
        // Ctrl+S 手动保存
        if ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::S)) {
            self.manual_save();
        }
        // Ctrl+F 搜索音乐（项目：播放列表；播放器：播放队列；首页：切到播放器并聚焦搜索）
        if ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::F)) {
            if self.mode == AppMode::Home {
                self.switch_mode(AppMode::Player);
            }
            self.focus_search = true;
        }
        // Ctrl+, 打开/关闭设置中心（P3-M11）
        if ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::Comma)) {
            self.show_settings = !self.show_settings;
        }
        // Ctrl+K 命令面板（开关；打开时拦截其他全局快捷键）
        if ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::K)) {
            self.show_palette = !self.show_palette;
            if self.show_palette {
                self.palette_query.clear();
                self.palette_selected = 0;
                self.palette_focus = true;
            }
        }
        if self.show_palette {
            return;
        }
        let wants_kb = ctx.wants_keyboard_input();
        let hk = self.data.settings.hotkeys.clone();
        if hotkeys::is_pressed(ctx, &hk.add_files) {
            match self.mode {
                AppMode::Project => self.pick_files(AddTarget::Playlist),
                AppMode::Player => self.pick_files(AddTarget::Queue),
                AppMode::Home => {}
            }
        }
        if !wants_kb {
            // 撤销 / 重做（输入框聚焦时不拦截文本编辑）
            let ctrl = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command);
            let shift = ctx.input(|i| i.modifiers.shift);
            if ctrl && !shift && ctx.input(|i| i.key_pressed(egui::Key::Z)) {
                self.undo();
            }
            if ctrl
                && (ctx.input(|i| i.key_pressed(egui::Key::Y))
                    || (shift && ctx.input(|i| i.key_pressed(egui::Key::Z))))
            {
                self.redo();
            }
            if hotkeys::is_pressed(ctx, &hk.play_pause) {
                self.play_or_pause();
            }
            if hotkeys::is_pressed(ctx, &hk.stop) {
                self.controller.stop(self.engine.as_ref());
            }
            if hotkeys::is_pressed(ctx, &hk.prev_track) {
                self.controller.prev(self.engine.as_ref(), &self.data);
            }
            if hotkeys::is_pressed(ctx, &hk.next_track) {
                self.controller.next(self.engine.as_ref(), &self.data);
            }
            // 标记快速跳转：< 上一个标记 / > 下一个标记（逗号 / 句号键，兼容 Shift 输入的 < >）
            // Ctrl+, 已用于设置中心，排除组合键
            if ctx.input(|i| i.key_pressed(egui::Key::Comma)
                && !i.modifiers.ctrl && !i.modifiers.command) {
                self.jump_adjacent_marker(-1);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Period)) {
                self.jump_adjacent_marker(1);
            }
            // 组快捷键优先（组级 GO）
            let mut program_matched = self.handle_group_hotkeys(ctx);
            // 节目快捷键
            if !program_matched {
                if let Some((pid, gid)) = self.match_program_hotkey(ctx) {
                    self.select_program(pid, gid);
                    program_matched = true;
                }
            }
            if !program_matched && self.mode == AppMode::Project {
                if hotkeys::is_pressed(ctx, &hk.sfx_page_prev) {
                    self.sfx_page(-1);
                }
                if hotkeys::is_pressed(ctx, &hk.sfx_page_next) {
                    self.sfx_page(1);
                }
                // PageUp / PageDown 固定翻页（额外于可配置的 ↑ / ↓）
                let page_turn = ctx.input(|i| {
                    if i.key_pressed(egui::Key::PageUp) {
                        -1
                    } else if i.key_pressed(egui::Key::PageDown) {
                        1
                    } else {
                        0
                    }
                });
                if page_turn != 0 {
                    self.sfx_page(page_turn);
                }
                if self.data.settings.sfx_keys_enabled {
                    self.handle_sfx_number_keys(ctx);
                }
            }
            // 单曲按钮绑定（属性面板配置；不与设置快捷键冲突）
            self.handle_track_hotkeys(ctx);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.show_settings {
                self.show_settings = false;
            } else if self.show_device_popup {
                self.show_device_popup = false;
            } else if self.marker_popup.is_some() {
                self.marker_popup = None;
                self.marker_popup_suppressed = true;
            } else if self.group_props.is_some() {
                self.group_props = None;
            } else if self.open_project.is_some() {
                self.open_project = None;
            } else {
                self.clear_selection();
            }
        }
    }

    // ---------- 快速序号播放 / 单曲按钮绑定 ----------

    /// 当前列表（项目播放列表 / 播放器队列）的序列表述：(总长度, 第 n 首 (从 1 起) 的索引与标题)
    fn quick_index_lookup(&self, n: usize) -> (usize, Option<(usize, String)>) {
        match self.mode {
            AppMode::Project => {
                let prog = self.current_program();
                let len = prog.map(|g| g.playlist.len()).unwrap_or(0);
                let hit = if n >= 1 && n <= len {
                    prog.and_then(|g| g.playlist.get(n - 1))
                        .map(|t| (n - 1, t.title.clone()))
                } else {
                    None
                };
                (len, hit)
            }
            AppMode::Player => {
                let len = self.data.player.queue.len();
                let hit = if n >= 1 && n <= len {
                    self.data
                        .player
                        .queue
                        .get(n - 1)
                        .map(|t| (n - 1, t.title.clone()))
                } else {
                    None
                };
                (len, hit)
            }
            AppMode::Home => (0, None),
        }
    }

    /// 提交快速序号输入：按当前模式播放对应曲目
    fn commit_quick_index(&mut self) {
        let text = std::mem::take(&mut self.quick_index_input);
        let Ok(n) = text.parse::<usize>() else {
            self.show_toast(ToastKind::Info, tr("请输入有效的序号"));
            return;
        };
        if n == 0 {
            self.show_toast(ToastKind::Info, tr("序号从 1 开始"));
            return;
        }
        let (len, hit) = self.quick_index_lookup(n);
        let Some((idx, title)) = hit else {
            self.show_toast(
                ToastKind::Error,
                format!("序号 {n} 超出范围（当前共 {len} 首）"),
            );
            return;
        };
        match self.mode {
            AppMode::Project => {
                if let (Some(pid), Some(gid)) = (self.selected_project, self.selected_program) {
                    if let Some(id) = self
                        .data
                        .program(pid, gid)
                        .and_then(|g| g.playlist.get(idx))
                        .map(|t| t.id)
                    {
                        self.select_single(id);
                    }
                    self.controller.play_project(
                        self.engine.as_ref(),
                        &self.data,
                        pid,
                        gid,
                        idx,
                    );
                }
            }
            AppMode::Player => {
                if let Some(id) = self.data.player.queue.get(idx).map(|t| t.id) {
                    self.select_single(id);
                }
                self.controller
                    .play_player(self.engine.as_ref(), &self.data, idx);
            }
            AppMode::Home => {}
        }
        self.show_toast(ToastKind::Success, format!("▶ 第 {n} 首：{title}"));
    }

    /// 按住 Shift 输入序号：Enter 或松开 Shift 播放，Esc 取消（直到松开 Shift）
    /// 返回 true 表示本帧由快速序号输入占用，应跳过其他全局快捷键
    fn handle_quick_index(&mut self, ctx: &egui::Context) -> bool {
        let (shift_down, alt_down, esc, enter, backspace, focused, digits) =
            ctx.input(|i| {
                let shift = i.modifiers.shift;
                let ctrl = i.modifiers.ctrl || i.modifiers.command;
                let alt = i.modifiers.alt;
                let esc = i.key_pressed(egui::Key::Escape);
                let enter = i.key_pressed(egui::Key::Enter);
                let backspace = i.key_pressed(egui::Key::Backspace);
                let focused = i.focused;
                let mut digits: Vec<char> = Vec::new();
                // Shift+数字 输入序号（Ctrl/Alt 同时按下时视为普通组合键，不输入）
                // 关键：egui 的 key_pressed 用的是「逻辑键」，Shift+1 时逻辑键变成 '!'，
                // 检测不到 Num1。这里改扫 events 的 physical_key（物理位置，忽略键盘映射），
                // 这样 Shift+主键盘数字、Shift+小键盘数字都能识别。
                if shift && !ctrl && !alt {
                    for ev in &i.events {
                        if let egui::Event::Key {
                            key, physical_key,
                            pressed: true, repeat: false, ..
                        } = ev {
                            // 优先物理键，回退逻辑键（部分平台 physical_key 为 None）
                            if let Some(ch) = key_to_digit(physical_key.unwrap_or(*key)) {
                                digits.push(ch);
                            }
                        }
                    }
                }
                (shift, alt, esc, enter, backspace, focused, digits)
            });
        // 窗口失焦：立即取消并清空，绝不把修饰键丢失误判成「松开 Shift」而提交播放
        if !focused {
            let was_active = self.quick_index_shift_was_down
                && (!self.quick_index_input.is_empty() || self.quick_index_cancelled);
            self.quick_index_input.clear();
            self.quick_index_shift_was_down = false;
            self.quick_index_cancelled = false;
            return was_active;
        }
        let blocked = !matches!(self.mode, AppMode::Project | AppMode::Player)
            || self.dialog.is_some()
            || self.confirm.is_some()
            || self.new_project.is_some()
            || self.open_project.is_some()
            || self.recording.is_some()
            || self.show_palette
            || self.show_settings
            || self.wave_editor.is_some()
            || ctx.wants_keyboard_input();
        if blocked {
            self.quick_index_input.clear();
            self.quick_index_shift_was_down = shift_down;
            self.quick_index_cancelled = false;
            return false;
        }
        // Esc 取消输入（Shift+Esc 不是系统保留组合）；Backspace 仅用于退格
        if self.quick_index_shift_was_down
            && !self.quick_index_cancelled
            && esc
            && !self.quick_index_input.is_empty()
        {
            self.quick_index_input.clear();
            self.quick_index_cancelled = true;
            return true;
        }
        if self.quick_index_shift_was_down && self.quick_index_cancelled {
            // 已取消：等待 Shift 松开后复位，期间不提交
            if !shift_down {
                self.quick_index_shift_was_down = false;
                self.quick_index_cancelled = false;
            }
            return true;
        }
        if !shift_down || alt_down {
            let commit = self.quick_index_shift_was_down
                && !self.quick_index_cancelled
                && !self.quick_index_input.is_empty()
                && !alt_down;
            let was_active = self.quick_index_shift_was_down
                && (!self.quick_index_input.is_empty() || self.quick_index_cancelled);
            self.quick_index_shift_was_down = false;
            self.quick_index_cancelled = false;
            if commit {
                self.commit_quick_index();
                return true;
            }
            if alt_down {
                self.quick_index_input.clear();
            }
            return was_active;
        }
        // Shift 按下中
        if !self.quick_index_shift_was_down {
            self.quick_index_input.clear();
            self.quick_index_cancelled = false;
            self.quick_index_shift_was_down = true;
        }
        if self.quick_index_cancelled {
            return true;
        }
        // Backspace：退格（删除最后一位序号），不做取消
        if backspace && !self.quick_index_input.is_empty() {
            self.quick_index_input.pop();
            return true;
        }
        let mut active = !self.quick_index_input.is_empty();
        for ch in digits {
            if self.quick_index_input.len() < 6 {
                self.quick_index_input.push(ch);
                active = true;
            }
        }
        if enter && !self.quick_index_input.is_empty() {
            self.commit_quick_index();
            return true;
        }
        active
    }

    /// 快速序号输入浮层（顶部居中）
    fn ui_quick_index_overlay(&mut self, ctx: &egui::Context) {
        let show = self.quick_index_shift_was_down
            && (!self.quick_index_input.is_empty() || self.quick_index_cancelled);
        if !show {
            return;
        }
        let p = self.p;
        let cancelled = self.quick_index_cancelled;
        let input = self.quick_index_input.clone();
        let parsed = input.parse::<usize>().ok();
        let mode_label = match self.mode {
            AppMode::Project => "项目播放列表",
            AppMode::Player => "播放队列",
            AppMode::Home => "当前列表",
        };
        let preview = match parsed {
            Some(n) if n >= 1 => {
                let (len, hit) = self.quick_index_lookup(n);
                match hit {
                    Some((_, title)) => (format!("第 {n} 首 · {title}"), p.success),
                    None => (format!("序号 {n} 超出范围（共 {len} 首）"), p.danger),
                }
            }
            Some(_) => ("序号从 1 开始".to_string(), p.danger),
            None => (format!("在「{mode_label}」中输入要播放的序号"), p.text_tertiary),
        };
        egui::Area::new(egui::Id::new("quick-index-overlay"))
            .anchor(Align2::CENTER_TOP, [0.0, 64.0])
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(p.card_bg)
                    .stroke(Stroke::new(
                        1.0_f32,
                        if cancelled { p.warning } else { p.accent },
                    ))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(18, 12))
                    .show(ui, |ui| {
                        ui.set_min_width(300.0);
                        ui.vertical_centered(|ui| {
                            if cancelled {
                                ui.label(
                                    RichText::new(tr("已取消输入 · 松开 Shift 后重新按住可再次输入"))
                                        .size(13.0)
                                        .color(p.warning),
                                );
                            } else {
                                ui.label(
                                    RichText::new(trf("快速播放 · {}", &[&mode_label]))
                                        .size(11.0)
                                        .color(p.text_tertiary),
                                );
                                ui.label(
                                    RichText::new(format!("{input}▌"))
                                        .size(26.0)
                                        .strong()
                                        .monospace()
                                        .color(p.accent),
                                );
                                ui.label(
                                    RichText::new(&preview.0)
                                        .size(13.0)
                                        .color(preview.1),
                                );
                                ui.label(
                                    RichText::new(tr("Enter 或松开 Shift 播放 · Esc 取消 · Backspace 退格"))
                                        .size(10.5)
                                        .color(p.text_tertiary),
                                );
                            }
                        });
                    });
            });
    }

    /// 处理属性面板配置的单曲按钮绑定（当前节目播放列表 / 播放器队列）
    fn handle_track_hotkeys(&mut self, ctx: &egui::Context) {
        if self.show_settings
            || self.show_palette
            || self.wave_editor.is_some()
            || self.recording.is_some()
            || self.dialog.is_some()
            || self.confirm.is_some()
            || self.new_project.is_some()
            || self.open_project.is_some()
        {
            return;
        }
        if self.mode == AppMode::Project {
            let (Some(pid), Some(gid)) = (self.selected_project, self.selected_program) else {
                return;
            };
            let hit = self.data.program(pid, gid).and_then(|prog| {
                prog.playlist.iter().enumerate().find_map(|(i, t)| {
                    t.hotkey.as_deref().and_then(|b| {
                        if hotkeys::is_pressed(ctx, b) {
                            Some((i, t.id, t.title.clone()))
                        } else {
                            None
                        }
                    })
                })
            });
            if let Some((idx, id, title)) = hit {
                self.select_single(id);
                self.controller
                    .play_project(self.engine.as_ref(), &self.data, pid, gid, idx);
                self.show_toast(ToastKind::Success, format!("快捷键播放：{title}"));
            }
            return;
        }
        if self.mode == AppMode::Player {
            let hit = self
                .data
                .player
                .queue
                .iter()
                .enumerate()
                .find_map(|(i, t)| {
                    t.hotkey.as_deref().and_then(|b| {
                        if hotkeys::is_pressed(ctx, b) {
                            Some((i, t.id, t.title.clone()))
                        } else {
                            None
                        }
                    })
                });
            if let Some((idx, id, title)) = hit {
                self.select_single(id);
                self.controller
                    .play_player(self.engine.as_ref(), &self.data, idx);
                self.show_toast(ToastKind::Success, format!("快捷键播放：{title}"));
            }
        }
    }

    // ---------- 顶栏 ----------

    fn ui_topbar(&mut self, ui: &mut Ui) {
        let p = self.p;
        ui.horizontal_centered(|ui| {
            ui.add_space(6.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), Sense::hover());
            ui.painter()
                .rect_filled(rect, CornerRadius::same(7), p.accent);
            paint_icon(ui.painter(), rect.shrink(4.0), Icon::Music, p.accent_text);
            ui.add_space(2.0);
            ui.label(RichText::new("MusicList").size(15.0).strong().color(p.text));
            ui.add_space(14.0);
            // 工作区切换：首页 / 项目 / 播放器 + 最近项目
            let recent: Vec<(u64, String)> = self
                .data
                .settings
                .recent_projects
                .iter()
                .filter_map(|id| self.data.project(*id).map(|p| (*id, p.name.clone())))
                .take(6)
                .collect();
            let mut new_mode: Option<AppMode> = None;
            let mut open_recent: Option<u64> = None;
            ui.label(RichText::new(tr("工作区")).size(11.0).color(p.text_tertiary));
            ui.add_space(2.0);
            egui::ComboBox::from_id_salt("workspace_switch")
                .width(116.0)
                .selected_text(
                    RichText::new(match self.mode {
                        AppMode::Home => tr("首页"),
                        AppMode::Project => tr("项目"),
                        AppMode::Player => tr("播放器"),
                    })
                    .size(13.5)
                    .color(p.text),
                )
                .show_ui(ui, |ui| {
                    ui.set_min_width(220.0);
                    ui.label(RichText::new(tr("切换工作区")).size(11.0).color(p.text_tertiary));
                    if ui
                        .selectable_label(self.mode == AppMode::Home, "首页")
                        .clicked()
                    {
                        new_mode = Some(AppMode::Home);
                        ui.close_menu();
                    }
                    if ui
                        .selectable_label(self.mode == AppMode::Project, "项目模式")
                        .clicked()
                    {
                        new_mode = Some(AppMode::Project);
                        ui.close_menu();
                    }
                    if ui
                        .selectable_label(self.mode == AppMode::Player, "播放器模式")
                        .clicked()
                    {
                        new_mode = Some(AppMode::Player);
                        ui.close_menu();
                    }
                    ui.separator();
                    ui.label(RichText::new(tr("最近项目")).size(11.0).color(p.text_tertiary));
                    if recent.is_empty() {
                        ui.label(RichText::new(tr("暂无最近项目")).size(11.5).color(p.text_tertiary));
                    } else {
                        for (pid, name) in &recent {
                            let selected =
                                self.mode == AppMode::Project && self.selected_project == Some(*pid);
                            if ui
                                .selectable_label(selected, format!("{name}  ·  项目 {pid}"))
                                .clicked()
                            {
                                open_recent = Some(*pid);
                                ui.close_menu();
                            }
                        }
                    }
                });
            if let Some(m) = new_mode {
                self.switch_mode(m);
            }
            if let Some(pid) = open_recent {
                self.open_project_workspace(pid);
            }
            ui.add_space(4.0);
            // 布局菜单：底栏折叠 / 属性检查器停靠、折叠、重置宽度
            let mut toggle_transport = false;
            let mut set_dock: Option<crate::model::PropsDock> = None;
            let mut toggle_props_collapsed = false;
            let mut reset_props_width = false;
            ui.menu_button(RichText::new(tr("布局")).size(12.0), |ui| {
                ui.set_min_width(180.0);
                let collapsed = self.data.settings.transport_collapsed;
                if ui
                    .button(if collapsed { "展开底栏" } else { "折叠底栏" })
                    .clicked()
                {
                    toggle_transport = true;
                    ui.close_menu();
                }
                ui.separator();
                ui.label(RichText::new(tr("属性面板（播放器）")).size(11.0).color(p.text_tertiary));
                let dock = self.data.settings.props_dock;
                if ui
                    .selectable_label(dock == crate::model::PropsDock::Right, "停靠右侧")
                    .clicked()
                {
                    set_dock = Some(crate::model::PropsDock::Right);
                    ui.close_menu();
                }
                if ui
                    .selectable_label(dock == crate::model::PropsDock::Bottom, "停靠底部")
                    .clicked()
                {
                    set_dock = Some(crate::model::PropsDock::Bottom);
                    ui.close_menu();
                }
                if ui
                    .button(if self.data.settings.props_collapsed {
                        "展开属性面板"
                    } else {
                        "折叠属性面板"
                    })
                    .clicked()
                {
                    toggle_props_collapsed = true;
                    ui.close_menu();
                }
                if ui.button(tr("重置属性面板宽度")).clicked() {
                    reset_props_width = true;
                    ui.close_menu();
                }
            });
            if toggle_transport {
                self.data.settings.transport_collapsed = !self.data.settings.transport_collapsed;
                self.mark_dirty();
            }
            if let Some(dock) = set_dock {
                self.data.settings.props_dock = dock;
                self.mark_dirty();
            }
            if toggle_props_collapsed {
                self.data.settings.props_collapsed = !self.data.settings.props_collapsed;
                self.mark_dirty();
            }
            if reset_props_width {
                self.data.settings.props_width = 324.0;
                self.mark_dirty();
            }
            // 中央：命令面板直接入口（Ctrl+K）
            let win_w = ui.ctx().screen_rect().width();
            let missing_n = self.missing_cache.len();
            let right_reserved = if missing_n > 0 { 452.0 } else { 286.0 };
            let mid_left = ui.cursor().min.x;
            let mid_w = (ui.available_width() - right_reserved).max(0.0);
            let cmd_w = 240.0f32;
            if mid_w > cmd_w + 12.0 {
                let want_x = win_w / 2.0 - cmd_w / 2.0;
                let offset = (want_x - mid_left).clamp(6.0, (mid_w - cmd_w - 6.0).max(6.0));
                ui.allocate_ui_with_layout(
                    egui::vec2(mid_w, 32.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add_space(offset);
                        if command_palette_entry(ui, &p, cmd_w) {
                            self.show_palette = true;
                            self.palette_query.clear();
                            self.palette_selected = 0;
                            self.palette_focus = true;
                        }
                    },
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(8.0);
                if icon_button(ui, Icon::Settings, 30.0, &p, self.show_settings, "设置").clicked() {
                    self.show_settings = !self.show_settings;
                }
                // 输出设备切换器：直接显示当前输出设备名
                let device_name = self
                    .engine
                    .as_ref()
                    .map(|e| e.device_name.clone())
                    .or_else(|| self.data.settings.audio_device.clone())
                    .unwrap_or_else(|| "系统默认设备".to_string());
                if device_selector_button(ui, &p, &device_name, self.show_device_popup).clicked() {
                    self.show_device_popup = !self.show_device_popup;
                    if self.show_device_popup {
                        self.audio_devices = AudioEngine::list_devices();
                    }
                }
                let dark = self.data.settings.theme == ThemeMode::Dark;
                let theme_label = if dark { "深色" } else { "浅色" };
                if btn_small(ui, theme_label, &p)
                    .on_hover_text(&tr("切换浅色 / 深色主题"))
                    .clicked()
                {
                    self.data.settings.theme = if dark {
                        ThemeMode::Light
                    } else {
                        ThemeMode::Dark
                    };
                    self.mark_dirty();
                }
                // 演出锁：一键锁定编辑，仅保留播放 / 音效 / 闪避
                let locked = self.data.settings.performance_lock;
                let lock_label = if locked { tr("已锁定") } else { tr("演出锁") };
                if btn_small(ui, &lock_label, &p)
                    .on_hover_text(if locked {
                        "演出锁已开启：曲目、节目与音效的编辑已禁用，点击可解锁"
                    } else {
                        "开启演出锁：禁止一切编辑，仅保留播放 / 音效 / 闪避 / GO"
                    })
                    .clicked()
                {
                    if locked {
                        self.confirm = Some(ConfirmDialog {
                            title: "解除演出锁".to_string(),
                            message: "解除后可以继续编辑曲目、节目与音效。确认要解除演出锁吗？"
                                .to_string(),
                            confirm_label: "解除锁定".to_string(),
                            action: ConfirmAction::UnlockPerformance,
                        });
                    } else {
                        self.data.settings.performance_lock = true;
                        self.mark_dirty();
                        self.show_toast(
                            ToastKind::Success,
                            "演出锁已开启：编辑已禁用，播放与音效不受影响",
                        );
                    }
                }
                // 缺失文件：有曲目路径不存在时提示，点击打开重链弹窗
                if missing_n > 0
                    && btn_small(ui, &i18n::trf("缺失 {missing_n} 个文件", &[&missing_n]), &p)
                        .on_hover_text(&tr("有曲目文件路径不存在，点击打开缺失文件重链"))
                        .clicked()
                {
                    self.open_missing_dialog();
                }
            });
        });
    }

    // ---------- 底栏 ----------

    fn primary_play_button(&self, ui: &mut Ui, icon: Icon) -> Response {
        let p = self.p;
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), Sense::click());
        let hovered = resp.hovered();
        let painter = ui.painter();
        let bg = if !ui.is_enabled() {
            p.accent.gamma_multiply(0.4)
        } else if hovered {
            p.accent_hover
        } else {
            p.accent
        };
        painter.circle_filled(rect.center(), 17.5, bg);
        paint_icon(
            painter,
            egui::Rect::from_center_size(rect.center(), egui::vec2(19.0, 19.0)),
            icon,
            p.accent_text,
        );
        resp
    }

    fn ui_bottombar(&mut self, ui: &mut Ui) {
        let p = self.p;
        let rect = ui.max_rect();
        ui.painter()
            .line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0_f32, p.divider));
        ui.add_space(4.0);
        let collapsed = self.data.settings.transport_collapsed;
        let avail_w = ui.available_width();
        let right_w = if collapsed { 0.0 } else { 300.0 };
        let bar_h = if collapsed { 60.0 } else { 160.0 };
        let toggle_w = 28.0;
        // 当前播放曲目的标记（时间轴显示 / 上下标记跳转）
        let playing_item_id = self.controller.now.as_ref().map(|n| n.item_id);
        let timeline_markers: Vec<(f64, String)> = playing_item_id
            .and_then(|id| self.data.find_track(id))
            .map(|t| {
                let mut v: Vec<(f64, String)> = t
                    .markers
                    .iter()
                    .map(|m| (m.time, m.name.clone()))
                    .collect();
                v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                v
            })
            .unwrap_or_default();
        let has_markers = !timeline_markers.is_empty();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(10.0);
            let gap = if collapsed { 4.0 } else { 12.0 };
            let left_w = (avail_w - 10.0 - gap - right_w - 8.0 - toggle_w).max(240.0);
            // 左侧：紧凑单行传输条（在底栏高度内垂直居中）
            ui.allocate_ui_with_layout(
                egui::vec2(left_w, bar_h),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let has_track = self.controller.now.is_some() && self.music_status.is_some();
                    let paused = self.controller.paused;
                    let prev = icon_button(ui, Icon::Prev, 28.0, &p, false, "上一首");
                    let play = self.primary_play_button(
                        ui,
                        if has_track && !paused { Icon::Pause } else { Icon::Play },
                    );
                    let stop = icon_button(ui, Icon::Stop, 28.0, &p, false, "停止");
                    let next = icon_button(ui, Icon::Next, 28.0, &p, false, "下一首");
                    if prev.clicked() {
                        self.controller.prev(self.engine.as_ref(), &self.data);
                    }
                    if play.on_hover_text(tr("播放 / 暂停")).clicked() {
                        self.play_or_pause();
                    }
                    if stop.clicked() {
                        self.controller.stop(self.engine.as_ref());
                    }
                    if next.clicked() {
                        self.controller.next(self.engine.as_ref(), &self.data);
                    }
                    // 手动闪避
                    let duck_mode = self.data.settings.duck_mode;
                    let duck_active = self.duck_active();
                    let duck_resp = duck_button(ui, &p, duck_active);
                    self.duck_button_held = duck_resp.is_pointer_button_down_on();
                    let duck_resp = duck_resp.on_hover_text(match duck_mode {
                        DuckMode::Hold => "手动闪避：按住生效（快捷键：按住左 / 右 Alt）",
                        DuckMode::Toggle => "手动闪避：点击切换开关（快捷键：按左 / 右 Alt 切换）",
                    });
                    if duck_mode == DuckMode::Toggle && duck_resp.clicked() {
                        self.manual_duck = !self.manual_duck;
                    }
                    // 未保存指示（小圆点，可点击保存）
                    if self.dirty {
                        let (dr, dresp) = ui.allocate_exact_size(egui::vec2(14.0, 24.0), Sense::click());
                        ui.painter().circle_filled(dr.center(), 4.5, p.warning);
                        if dresp
                            .on_hover_text(&tr("有尚未保存的修改，点击保存（Ctrl+S）"))
                            .clicked()
                        {
                            self.manual_save();
                        }
                    }
                    // 当前曲目 / 引擎错误
                    let (title, title_color) = if let Some(err) = &self.engine_error {
                        (format!("音频引擎不可用：{err}"), p.danger)
                    } else if let Some(now) = &self.controller.now {
                        let mut t = now.title.clone();
                        if matches!(now.source, crate::controller::PlaySource::Player { .. }) {
                            if let Some(item) = self.data.find_track(now.item_id) {
                                if !item.artist.is_empty() {
                                    t = format!("{} · {}", t, item.artist);
                                }
                            }
                        }
                        (t, p.text)
                    } else {
                        ("未在播放".to_string(), p.text_tertiary)
                    };
                    ui.allocate_ui_with_layout(
                        egui::vec2(128.0, 24.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_max_width(128.0);
                            ui.add(
                                egui::Label::new(RichText::new(title).size(12.5).color(title_color))
                                    .truncate(),
                            );
                        },
                    );
                    let (pos, dur) = match &self.music_status {
                        Some(s) => (s.pos_sec, s.duration_sec),
                        None => (0.0, 0.0),
                    };
                    let time_w = 94.0;
                    let jump_w = 92.0;
                    let marker_btn_w = 52.0;
                    let slider_w =
                        (ui.available_width() - time_w - jump_w - marker_btn_w - 16.0).max(70.0);
                    let mut new_pos = pos;
                    let seekable = dur > 0.0 && has_track;
                    // 曲目切换时重置「跳至」输入框编辑状态
                    if self.jump_item != playing_item_id {
                        self.jump_item = playing_item_id;
                        self.jump_editing = false;
                    }
                    let (tl_resp, marker_click) = ui
                        .add_enabled_ui(seekable, |ui| {
                            progress_slider(
                                ui,
                                &mut new_pos,
                                0.0,
                                dur.max(1.0),
                                slider_w,
                                &p,
                                p.accent,
                                &timeline_markers,
                            )
                        })
                        .inner;
                    if tl_resp.changed() && seekable {
                        self.controller.seek(self.engine.as_ref(), new_pos);
                    }
                    match marker_click {
                        MarkerClick::Jump(t) => {
                            if let Some(id) = playing_item_id {
                                self.jump_to_marker(id, t);
                            }
                        }
                        MarkerClick::Cluster(entries, mpos) => {
                            if let Some(id) = playing_item_id {
                                self.marker_popup_suppressed = false;
                                self.marker_popup = Some(MarkerPopup {
                                    item_id: id,
                                    entries,
                                    pos: mpos,
                                    opened: Instant::now(),
                                });
                            }
                        }
                        MarkerClick::HoverCluster(entries, mpos) => {
                            // 悬停直接列出；已被手动关闭（鼠标未离开簇）时不再反复弹出
                            if !self.marker_popup_suppressed {
                                if let Some(id) = playing_item_id {
                                    self.marker_popup = Some(MarkerPopup {
                                        item_id: id,
                                        entries,
                                        pos: mpos,
                                        opened: Instant::now(),
                                    });
                                }
                            }
                        }
                        MarkerClick::None => {
                            // 鼠标离开标记簇后解除抑制，下次悬停可再次弹出
                            self.marker_popup_suppressed = false;
                        }
                    }
                    // 上一个 / 下一个标记按钮
                    ui.add_enabled_ui(has_markers && has_track, |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if icon_button(ui, Icon::Prev, 22.0, &p, false, "上一个标记（<）")
                            .clicked()
                        {
                            self.jump_adjacent_marker(-1);
                        }
                        if icon_button(ui, Icon::Next, 22.0, &p, false, "下一个标记（>）")
                            .clicked()
                        {
                            self.jump_adjacent_marker(1);
                        }
                    });
                    ui.add_space(2.0);
                    // 时间码：点击切换 已播 / 剩余 / 总时长
                    let time_text = if has_track && dur > 0.0 {
                        match self.time_display_mode % 3 {
                            0 => format!("{} / {}", fmt_time(pos), fmt_time(dur)),
                            1 => format!("-{}", fmt_time((dur - pos).max(0.0))),
                            _ => fmt_time(dur),
                        }
                    } else if has_track {
                        format!("{} / --:--", fmt_time(pos))
                    } else {
                        "0:00 / 0:00".to_string()
                    };
                    // 时间码固定宽度：长时间码（如 123:45 / 200:00）不推动后续混音器
                    let time_resp = ui
                        .allocate_ui_with_layout(
                            egui::vec2(time_w, 24.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.set_max_width(time_w);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(time_text)
                                            .size(12.0)
                                            .color(p.text_secondary)
                                            .monospace(),
                                    )
                                    .truncate()
                                    .sense(Sense::click()),
                                )
                            },
                        )
                        .inner;
                    if time_resp
                        .on_hover_text(&tr("点击切换时间显示：已播 / 剩余 / 总时长"))
                        .clicked()
                    {
                        self.time_display_mode = (self.time_display_mode + 1) % 3;
                    }
                    // 跳转器固定宽度容器：三位数秒数（如 123 s）撑开 DragValue 时，
                    // 只在本容器内裁剪，父级光标仍按 jump_w 固定推进，混音器不会右移
                    ui.allocate_ui_with_layout(
                        egui::vec2(jump_w, 24.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_max_width(jump_w);
                            ui.add_enabled_ui(seekable, |ui| {
                                ui.label(RichText::new(tr("跳至")).size(11.0).color(p.text_tertiary));
                                // 编辑中保留用户输入值，避免被实时播放位置覆盖
                                let mut jump = if self.jump_editing {
                                    self.jump_value
                                } else {
                                    pos.clamp(0.0, dur.max(1.0))
                                };
                                let resp = ui
                                    .add_sized(
                                        egui::vec2(58.0, 18.0),
                                        egui::DragValue::new(&mut jump)
                                            .range(0.0..=dur.max(1.0))
                                            .speed(1.0)
                                            .fixed_decimals(0)
                                            .suffix(" s"),
                                    )
                                    .on_hover_text(&tr("输入秒数（精确到秒）并回车，或拖动跳转"));
                                if resp.has_focus() || resp.dragged() {
                                    self.jump_value = jump;
                                    self.jump_editing = true;
                                } else {
                                    self.jump_editing = false;
                                }
                                if resp.changed() {
                                    self.controller.seek(self.engine.as_ref(), jump);
                                }
                            });
                        },
                    );
                },
            );
            ui.add_space(gap);
            if !collapsed {
            // 右侧：混音器（音乐 / 音效 / 总输出三列：竖推子 + 电平条 + 静音/独奏 + 百分比输入）
            ui.allocate_ui_with_layout(
                egui::vec2(right_w, bar_h),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add_space(4.0);
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let now = Instant::now();
                    let clip = self.meter_clip_until.map(|t| now < t).unwrap_or(false);
                    let mut changed = false;

                    let mut music = self.data.settings.music_volume;
                    let mut music_muted = self.data.settings.music_muted;
                    let mut music_solo = self.data.settings.music_solo;
                    if mixer_strip(
                        ui,
                        &p,
                        &tr("音乐"),
                        &mut music,
                        self.meter_music,
                        self.meter_music_peak,
                        &mut music_muted,
                        Some(&mut music_solo),
                        None,
                    ) {
                        self.data.settings.music_volume = music;
                        self.data.settings.music_muted = music_muted;
                        self.data.settings.music_solo = music_solo;
                        changed = true;
                    }

                    let mut sfx = self.data.settings.sfx_volume;
                    let mut sfx_muted = self.data.settings.sfx_muted;
                    let mut sfx_solo = self.data.settings.sfx_solo;
                    if mixer_strip(
                        ui,
                        &p,
                        &tr("音效"),
                        &mut sfx,
                        self.meter_sfx,
                        self.meter_sfx_peak,
                        &mut sfx_muted,
                        Some(&mut sfx_solo),
                        None,
                    ) {
                        self.data.settings.sfx_volume = sfx;
                        self.data.settings.sfx_muted = sfx_muted;
                        self.data.settings.sfx_solo = sfx_solo;
                        changed = true;
                    }

                    let mut master = self.data.settings.master_volume;
                    let mut master_muted = self.data.settings.master_muted;
                    if mixer_strip(
                        ui,
                        &p,
                        &tr("总输出"),
                        &mut master,
                        self.meter_l.max(self.meter_r),
                        self.meter_peak,
                        &mut master_muted,
                        None,
                        Some(clip),
                    ) {
                        self.data.settings.master_volume = master;
                        self.data.settings.master_muted = master_muted;
                        changed = true;
                    }

                    if changed {
                        self.sync_volumes();
                        self.mark_dirty();
                    }
                },
            );
            }
            // 折叠 / 展开底栏
            let mut toggle_collapse = false;
            ui.allocate_ui_with_layout(
                egui::vec2(toggle_w, bar_h),
                Layout::left_to_right(Align::Center),
                |ui| {
                    let icon = if collapsed {
                        Icon::ChevronUp
                    } else {
                        Icon::ChevronDown
                    };
                    let tip = if collapsed { "展开底栏" } else { "折叠底栏" };
                    if icon_button(ui, icon, 22.0, &p, false, tip).clicked() {
                        toggle_collapse = true;
                    }
                },
            );
            if toggle_collapse {
                self.data.settings.transport_collapsed = !self.data.settings.transport_collapsed;
                self.mark_dirty();
            }
            ui.add_space(8.0);
        });
    }

    // ---------- 对话框 / 提示 ----------

    fn ui_dialogs(&mut self, ctx: &egui::Context) {
        let p = self.p;
        if let Some(dialog) = &mut self.dialog {
            let title = dialog.title.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new(title)
                .collapsible(false)
                .resizable(false)
                .default_width(340.0)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(RichText::new(&dialog.hint).size(12.0).color(p.text_secondary));
                    ui.add_space(6.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut dialog.value)
                            .desired_width(f32::INFINITY)
                            .hint_text(&tr("输入名称")),
                    );
                    if dialog.focus {
                        resp.request_focus();
                        dialog.focus = false;
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        submit = true;
                    }
                    ui.add_space(10.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if btn_primary(ui, &tr("确定"), &p).clicked() {
                            submit = true;
                        }
                        if btn(ui, &tr("取消"), &p).clicked() {
                            cancel = true;
                        }
                    });
                });
            if submit {
                let value = dialog.value.trim().to_string();
                if !value.is_empty() {
                    let action = dialog.action.clone();
                    self.dialog = None;
                    self.apply_dialog_action(action, value);
                }
            } else if cancel {
                self.dialog = None;
            }
        }
        if let Some(confirm) = &self.confirm {
            let title = confirm.title.clone();
            let message = confirm.message.clone();
            let confirm_label = confirm.confirm_label.clone();
            let mut ok = false;
            let mut cancel = false;
            egui::Window::new(title)
                .collapsible(false)
                .resizable(false)
                .default_width(360.0)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(RichText::new(message).size(13.0).color(p.text_secondary));
                    ui.add_space(12.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if btn_danger(ui, &confirm_label, &p).clicked() {
                            ok = true;
                        }
                        if btn(ui, &tr("取消"), &p).clicked() {
                            cancel = true;
                        }
                    });
                });
            if ok {
                if let Some(c) = self.confirm.take() {
                    self.apply_confirm_action(c.action);
                }
            } else if cancel {
                self.confirm = None;
            }
        }
    }

    fn ui_toast(&mut self, ctx: &egui::Context) {
        let Some(toast) = self.toast.clone() else { return };
        if Instant::now() >= toast.until {
            self.toast = None;
            return;
        }
        let p = self.p;
        // Toast 淡入 + 轻微下滑（P3-M12）；每个 toast 用唯一 id 保证每次都从 0 开始
        let anim_id = format!("toast_{toast:?}");
        let appear = animation::anim_bool(
            ctx,
            self.data.settings.animation_enabled,
            self.data.settings.reduced_motion,
            &anim_id,
            true,
            0.18,
        );
        let y_offset = 56.0 - 10.0 * animation::alpha_at(appear);
        egui::Area::new(egui::Id::new("musiclist-toast"))
            .anchor(Align2::RIGHT_TOP, [-16.0, y_offset])
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                ui.set_opacity(animation::alpha_at(appear));
                Frame::new()
                    .fill(p.card_bg)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (icon, color) = match toast.kind {
                                ToastKind::Info => (Icon::Check, p.accent),
                                ToastKind::Success => (Icon::Check, p.success),
                                ToastKind::Error => (Icon::Close, p.danger),
                            };
                            let (r, _) =
                                ui.allocate_exact_size(egui::vec2(15.0, 15.0), Sense::hover());
                            paint_icon(ui.painter(), r, icon, color);
                            ui.label(RichText::new(&toast.text).size(13.0).color(p.text));
                        });
                    });
            });
        ctx.request_repaint_after(Duration::from_millis(200));
    }

    // ---------- 音频设备 / 系统占用 ----------

    pub fn switch_audio_device(&mut self, device: Option<String>) {
        diag_log::info(format!(
            "切换音频设备：{}",
            device.clone().unwrap_or_else(|| "系统默认设备".into())
        ));
        self.controller.stop(self.engine.as_ref());
        if let Some(e) = &self.engine {
            e.stop_all_sfx();
        }
        match AudioEngine::new(device.as_deref()) {
            Ok(engine) => {
                engine.set_master_volume(self.data.settings.master_volume);
                engine.set_music_volume(self.data.settings.music_volume);
                engine.set_sfx_volume(self.data.settings.sfx_volume);
                engine.set_mixer_state(
                    self.data.settings.music_muted,
                    self.data.settings.sfx_muted,
                    self.data.settings.master_muted,
                    self.data.settings.music_solo,
                    self.data.settings.sfx_solo,
                );
                engine.set_master_eq(&self.data.settings.master_eq);
                engine.set_auto_duck(self.data.settings.auto_duck, self.data.settings.duck_amount);
                engine.set_duck_shape(
                    self.data.settings.duck_threshold_db,
                    self.data.settings.duck_attack_ms,
                    self.data.settings.duck_release_ms,
                    self.data.settings.duck_hold_ms,
                    self.data.settings.duck_sidechain,
                );
                engine.set_manual_duck(self.duck_active());
                engine.set_limiter(
                    self.data.settings.auto_limit,
                    self.data.settings.limit_threshold_db,
                );
                engine.set_limiter_shape(
                    self.data.settings.limiter_attack_ms,
                    self.data.settings.limiter_release_ms,
                );
                let name = engine.device_name.clone();
                self.engine = Some(engine);
                self.engine_error = None;
                self.data.settings.audio_device = device;
                self.show_device_popup = false;
                self.mark_dirty();
                self.show_toast(ToastKind::Success, format!("已切换到音频设备：{name}"));
            }
            Err(e) => {
                self.show_toast(ToastKind::Error, format!("切换音频设备失败：{e}"));
            }
        }
    }

    /// 时间轴聚合标记悬浮选择列表
    fn ui_marker_popup(&mut self, ctx: &egui::Context) {
        let Some(popup) = self.marker_popup.clone() else {
            return;
        };
        let p = self.p;
        let mut jump: Option<f64> = None;
        let mut close = false;
        let screen_w = ctx.screen_rect().width();
        let x = popup.pos.x.clamp(90.0, (screen_w - 90.0).max(90.0));
        let area = egui::Area::new(egui::Id::new("marker_cluster_popup"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(pos2(x, popup.pos.y - 4.0))
            .show(ctx, |ui| {
                egui::Frame::popup(&ctx.style())
                    .fill(p.card_bg)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_min_width(170.0);
                        ui.label(
                            RichText::new(trf("选择要跳转的标记（{}）", &[&popup.entries.len()]))
                                .size(11.0)
                                .color(p.text_tertiary),
                        );
                        ui.add_space(2.0);
                        // 列表超高时滚动，避免撑出屏幕
                        egui::ScrollArea::vertical()
                            .max_height(280.0)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                scroll_pad_top(ui);
                                for (time, name) in &popup.entries {
                                    let label = if name.trim().is_empty() {
                                        trf("{}  未命名标记", &[&fmt_time(*time)])
                                    } else {
                                        format!("{}  {}", fmt_time(*time), name.trim())
                                    };
                                    let btn = egui::Button::new(
                                        RichText::new(label).size(12.0).color(p.text),
                                    )
                                    .fill(p.tile_bg)
                                    .stroke(Stroke::new(1.0_f32, p.border));
                                    if ui.add_sized(egui::vec2(164.0, 24.0), btn).clicked() {
                                        jump = Some(*time);
                                        close = true;
                                    }
                                }
                                scroll_bottom_pad(ui);
                            });
                    });
            });
        let hover = ctx.input(|i| i.pointer.hover_pos());
        let inside = hover
            .map(|hp| area.response.rect.contains(hp))
            .unwrap_or(false);
        let any_click = ctx.input(|i| i.pointer.any_click());
        if any_click && !inside && popup.opened.elapsed().as_millis() > 150 {
            close = true;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        if let Some(t) = jump {
            self.jump_to_marker(popup.item_id, t);
        }
        if close {
            self.marker_popup = None;
            // 手动关闭后暂不自动重弹，直到鼠标离开标记簇（分发处 None 分支解除）
            self.marker_popup_suppressed = true;
        }
    }

    /// 音乐组属性编辑弹窗
    fn hex_to_rgb_local(hex: &str) -> [u8; 3] {
        let h = hex.trim_start_matches('#');
        if h.len() >= 6 {
            let r = u8::from_str_radix(&h[0..2], 16).unwrap_or(80);
            let g = u8::from_str_radix(&h[2..4], 16).unwrap_or(130);
            let b = u8::from_str_radix(&h[4..6], 16).unwrap_or(190);
            [r, g, b]
        } else {
            [80, 130, 190]
        }
    }

    fn ui_group_props(&mut self, ctx: &egui::Context) {
        let Some(target) = self.group_props else { return };
        let p = self.p;
        let Some(mut group) = self
            .data
            .program(target.project_id, target.program_id)
            .and_then(|prog| prog.groups.iter().find(|g| g.id == target.group_id))
            .cloned()
        else {
            self.group_props = None;
            return;
        };
        let mut open = true;
        let mut close_clicked = false;
        let mut changed = false;
        let mut audio_changed = false;
        let mut delete = false;
        let (count, total): (usize, f64) = self
            .data
            .program(target.project_id, target.program_id)
            .map(|prog| {
                let items: Vec<_> = prog
                    .playlist
                    .iter()
                    .filter(|t| t.group_id == Some(target.group_id))
                    .collect();
                (
                    items.len(),
                    items.iter().filter_map(|t| t.clip_len()).sum(),
                )
            })
            .unwrap_or((0, 0.0));
        egui::Window::new(tr("音乐组属性"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([380.0, 620.0])
            .min_width(340.0)
            .min_height(420.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("group_props_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        crate::app::widgets::scroll_pad_top(ui);
                        // 基础
                        ui.label(RichText::new(tr("基础")).size(12.0).strong().color(p.accent));
                        ui.add_space(3.0);
                        ui.label(RichText::new(tr("名称")).size(11.5).color(p.text_tertiary));
                        if ui.add(egui::TextEdit::singleline(&mut group.name).desired_width(f32::INFINITY)).changed() {
                            changed = true;
                        }
                        ui.add_space(4.0);
                        ui.label(RichText::new(tr("备注（主持提示 / 曲目背景）")).size(11.5).color(p.text_tertiary));
                        if ui.add(egui::TextEdit::multiline(&mut group.notes).desired_rows(2).desired_width(f32::INFINITY)).changed() {
                            changed = true;
                        }
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr("组颜色")).size(11.5).color(p.text_secondary));
                            let mut rgb = Self::hex_to_rgb_local(&group.color);
                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                group.color = format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
                                changed = true;
                            }
                            if ui.button(tr("清除")).clicked() {
                                group.color.clear();
                                changed = true;
                            }
                        });
                        ui.label(
                            RichText::new(format!(
                                "包含 {} 首曲目 · 总时长 {}",
                                count,
                                fmt_time(total)
                            ))
                            .size(11.5)
                            .color(p.text_tertiary),
                        );
                        ui.add_space(8.0);
                        hline(ui, &p);
                        ui.add_space(6.0);

                        // 播放
                        ui.label(RichText::new(tr("播放")).size(12.0).strong().color(p.accent));
                        ui.add_space(3.0);
                        if toggle(ui, &mut group.auto_next, &tr("组内自动下一首"), &p)
                            .on_hover_text(&tr("开启后组内曲目播完自动播放组内下一首"))
                            .changed()
                        {
                            changed = true;
                        }
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr("组播放模式")).size(11.5).color(p.text_secondary));
                            egui::ComboBox::from_id_salt("group_play_mode")
                                .selected_text(match group.play_mode {
                                    GroupPlayMode::Normal => "正常",
                                    GroupPlayMode::LoopGroup => "循环本组",
                                    GroupPlayMode::StopAfter => "组末停止",
                                })
                                .show_ui(ui, |ui| {
                                    if ui.selectable_label(group.play_mode == GroupPlayMode::Normal, "正常").clicked() {
                                        group.play_mode = GroupPlayMode::Normal;
                                        changed = true;
                                    }
                                    if ui.selectable_label(group.play_mode == GroupPlayMode::LoopGroup, "循环本组").clicked() {
                                        group.play_mode = GroupPlayMode::LoopGroup;
                                        changed = true;
                                    }
                                    if ui.selectable_label(group.play_mode == GroupPlayMode::StopAfter, "组末停止").clicked() {
                                        group.play_mode = GroupPlayMode::StopAfter;
                                        changed = true;
                                    }
                                });
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr("整组重复")).size(11.5).color(p.text_secondary));
                            ui.add(egui::DragValue::new(&mut group.repeat).range(1..=99).speed(0.1));
                            ui.label(RichText::new(tr("次")).size(11.0).color(p.text_tertiary));
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr("组后延时")).size(11.5).color(p.text_secondary));
                            ui.add(egui::DragValue::new(&mut group.delay_sec).range(0.0..=3600.0).speed(0.1).suffix(" 秒"));
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr("组快捷键")).size(11.5).color(p.text_secondary));
                            if ui.button(group.hotkey.clone().unwrap_or_else(|| "未绑定".into())).clicked() {
                                // 录制：Esc 取消 / Backspace 清除
                                self.recording = Some(HotkeyTarget::Group { project_id: target.project_id, program_id: target.program_id, group_id: target.group_id });
                            }
                        });
                        ui.add_space(8.0);
                        hline(ui, &p);
                        ui.add_space(6.0);

                        // 音量
                        ui.label(RichText::new(tr("音量")).size(12.0).strong().color(p.accent));
                        ui.add_space(3.0);
                        ui.horizontal(|ui| {
                            let mut g = group.gain_db;
                            if h_slider(ui, &mut g, -24.0, 12.0, 130.0, &p, p.accent).changed() {
                                group.gain_db = (g * 10.0).round() / 10.0;
                                changed = true;
                                audio_changed = true;
                            }
                            if drag_f32(ui, &mut group.gain_db, -24.0..=12.0, 0.5, " dB", 1, 64.0).changed() {
                                group.gain_db = (group.gain_db * 10.0).round() / 10.0;
                                changed = true;
                                audio_changed = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            if toggle(ui, &mut group.muted, &tr("静音 (M)"), &p).changed() {
                                changed = true;
                                audio_changed = true;
                            }
                            if toggle(ui, &mut group.solo, &tr("独奏 (S)"), &p).changed() {
                                changed = true;
                                audio_changed = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr("淡入")).size(11.5).color(p.text_secondary));
                            ui.add(egui::DragValue::new(&mut group.fade_in).range(0.0..=30.0).speed(0.1).suffix(" s"));
                            ui.label(RichText::new(tr("淡出")).size(11.5).color(p.text_secondary));
                            ui.add(egui::DragValue::new(&mut group.fade_out).range(0.0..=30.0).speed(0.1).suffix(" s"));
                            changed = true;
                            audio_changed = true;
                        });
                        ui.add_space(8.0);
                        hline(ui, &p);
                        ui.add_space(6.0);

                        // 均衡器
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr("均衡器")).size(12.0).strong().color(p.accent));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                egui::ComboBox::from_id_salt("group_eq_mode")
                                    .selected_text(match group.eq_mode {
                                        TrackEqMode::Additive => "叠加",
                                        TrackEqMode::Override => "覆盖总 EQ",
                                    })
                                    .show_ui(ui, |ui| {
                                        if ui.selectable_label(group.eq_mode == TrackEqMode::Additive, "叠加（总→组→单曲）").clicked() {
                                            group.eq_mode = TrackEqMode::Additive;
                                            changed = true;
                                            audio_changed = true;
                                        }
                                        if ui.selectable_label(group.eq_mode == TrackEqMode::Override, "覆盖总 EQ").clicked() {
                                            group.eq_mode = TrackEqMode::Override;
                                            changed = true;
                                            audio_changed = true;
                                        }
                                    });
                            });
                        });
                        if toggle(ui, &mut group.eq.enabled, &tr("启用组均衡器"), &p).changed() {
                            changed = true;
                            audio_changed = true;
                        }
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr("前级")).size(11.0).color(p.text_tertiary));
                            if ui.add(egui::DragValue::new(&mut group.eq.preamp_db).range(-24.0..=24.0).speed(0.1).suffix(" dB")).changed() {
                                changed = true;
                                audio_changed = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            for (i, band) in group.eq.bands_db.iter_mut().enumerate() {
                                ui.vertical(|ui| {
                                    let mut v = *band;
                                    if ui.add(egui::Slider::new(&mut v, -12.0..=12.0).vertical().show_value(false)).changed() {
                                        *band = (v * 10.0).round() / 10.0;
                                        changed = true;
                                        audio_changed = true;
                                    }
                                    ui.label(RichText::new(EQ_LABELS[i]).size(9.0).color(p.text_tertiary));
                                });
                            }
                        });
                        if btn_small(ui, &tr("重置组 EQ"), &p).clicked() {
                            group.eq.reset();
                            changed = true;
                            audio_changed = true;
                        }
                        ui.add_space(10.0);
                        hline(ui, &p);
                        ui.add_space(6.0);
                        crate::app::widgets::scroll_bottom_pad(ui);
                        ui.horizontal(|ui| {
                            if btn(ui, &tr("删除音乐组（曲目保留）"), &p).clicked() {
                                delete = true;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if btn_primary(ui, &tr("完成"), &p).clicked() {
                                    close_clicked = true;
                                }
                            });
                        });
                    });
            });
        if changed {
            if let Some(prog) = self.data.program_mut(target.project_id, target.program_id) {
                if let Some(g) = prog.groups.iter_mut().find(|g| g.id == target.group_id) {
                    *g = group;
                }
            }
            self.mark_dirty();
            if audio_changed {
                self.controller.refresh_params(self.engine.as_ref(), &self.data);
            }
        }
        if delete {
            if let Some(prog) = self.data.program_mut(target.project_id, target.program_id) {
                for item in &mut prog.playlist {
                    if item.group_id == Some(target.group_id) {
                        item.group_id = None;
                    }
                }
                prog.groups.retain(|g| g.id != target.group_id);
            }
            self.mark_dirty();
            self.controller.refresh_params(self.engine.as_ref(), &self.data);
            open = false;
        }
        if close_clicked {
            open = false;
        }
        if !open {
            self.group_props = None;
        }
    }

    /// 崩溃恢复：采用恢复的数据并重置选择与音频状态
    fn adopt_recovered_data(&mut self, ctx: &egui::Context, data: AppData) {
        self.data = data;
        self.p = crate::app::theme::apply(ctx, self.data.settings.theme);
        self.applied_theme = self.data.settings.theme;
        let _ = i18n::reload(&self.data.settings.language);
        self.applied_language = self.data.settings.language.clone();
        self.selected_item = None;
        self.selected_set.clear();
        self.select_anchor = None;
        self.selected_project = self.data.projects.first().map(|p| p.id);
        self.selected_program = self.selected_project.and_then(|pid| {
            self.data
                .project(pid)
                .and_then(|p| p.programs.first().map(|g| g.id))
        });
        self.selected_folder = None;
        self.library_selected = None;
        self.marker_popup = None;
        self.group_props = None;
        self.sync_volumes();
        self.mark_dirty();
        self.refresh_missing();
    }

    /// 崩溃恢复提示：上次未正常退出时列出可恢复的备份
    fn ui_recovery(&mut self, ctx: &egui::Context) {
        let Some(dlg) = self.recovery.clone() else {
            return;
        };
        let p = self.p;
        let mut open = true;
        let mut close = false;
        let mut restore: Option<PathBuf> = None;
        egui::Window::new(tr("检测到上次未正常退出"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(440.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(
                    RichText::new(
                        "程序上次可能异常退出（未正常关闭）。你可以从自动备份恢复数据，或继续使用当前数据。",
                    )
                    .size(12.0)
                    .color(p.text_secondary),
                );
                ui.add_space(8.0);
                if dlg.backups.is_empty() {
                    ui.label(
                        RichText::new(tr("暂无可恢复的备份，将继续使用当前数据。"))
                            .size(11.5)
                            .color(p.text_tertiary),
                    );
                } else {
                    ui.label(RichText::new(tr("可用备份")).size(11.5).strong().color(p.text));
                    for (path, when) in &dlg.backups {
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                egui::vec2(150.0, 20.0),
                                egui::Label::new(
                                    RichText::new(format!("备份 · {when}"))
                                        .size(11.5)
                                        .color(p.text_secondary),
                                ),
                            );
                            if btn_small(ui, &tr("恢复"), &p).clicked() {
                                restore = Some(path.clone());
                            }
                        });
                    }
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(tr("恢复前会自动备份当前数据，可再次回退。"))
                            .size(11.0)
                            .color(p.text_tertiary),
                    );
                }
                if let Some(err) = &dlg.error {
                    ui.add_space(4.0);
                    ui.colored_label(p.danger, RichText::new(err).size(11.5));
                }
                ui.add_space(10.0);
                hline(ui, &p);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if btn_primary(ui, &tr("继续使用当前数据"), &p).clicked() {
                        close = true;
                    }
                });
            });
        if let Some(path) = restore {
            match persist::restore_from(&path) {
                Ok(data) => {
                    self.adopt_recovered_data(ctx, data);
                    self.recovery = None;
                    self.show_toast(ToastKind::Success, tr("已从备份恢复数据"));
                }
                Err(e) => {
                    if let Some(r) = &mut self.recovery {
                        r.error = Some(e);
                    }
                }
            }
            return;
        }
        if !open || close {
            self.recovery = None;
        }
    }

    // ---------- 缺失文件重链 ----------

    /// 扫描项目播放列表、音效板与播放队列，收集路径不存在的曲目
    pub fn refresh_missing(&mut self) {
        let mut out = Vec::new();
        for project in &self.data.projects {
            for program in &project.programs {
                for item in &program.playlist {
                    if !item.path.is_file() {
                        out.push(MissingEntry {
                            item_id: item.id,
                            title: item.title.clone(),
                            path: item.path.clone(),
                            location: trf("{} / {} / 播放列表", &[&project.name, &program.name]),
                        });
                    }
                }
                for item in &program.soundboard {
                    if !item.path.is_file() {
                        out.push(MissingEntry {
                            item_id: item.id,
                            title: item.title.clone(),
                            path: item.path.clone(),
                            location: trf("{} / {} / 音效板", &[&project.name, &program.name]),
                        });
                    }
                }
            }
        }
        for item in &self.data.player.queue {
            if !item.path.is_file() {
                out.push(MissingEntry {
                    item_id: item.id,
                    title: item.title.clone(),
                    path: item.path.clone(),
                    location: "播放器 / 播放队列".to_string(),
                });
            }
        }
        self.missing_cache = out;
        self.missing_checked = Instant::now();
        // 已重链或不再缺失的条目，从自动查找结果中移除
        let cache = &self.missing_cache;
        if let Some(dlg) = &mut self.missing_dialog {
            dlg.found.retain(|id, _| cache.iter().any(|e| e.item_id == *id));
        }
    }

    /// 打开缺失文件重链弹窗，并自动开始查找同名文件
    fn open_missing_dialog(&mut self) {
        self.refresh_missing();
        self.missing_dialog = Some(MissingDialog {
            found: HashMap::new(),
            searching: false,
            search_rx: None,
            error: None,
        });
        self.start_missing_search();
    }

    /// 候选搜索根目录：去重、限制数量，并跳过已包含在其他根目录内的子目录
    fn add_search_root(roots: &mut Vec<PathBuf>, p: &Path) {
        if roots.len() >= 24 || !p.is_dir() {
            return;
        }
        let p = p.to_path_buf();
        if roots.iter().any(|r| p.starts_with(r)) {
            return;
        }
        roots.retain(|r| !r.starts_with(&p));
        roots.push(p);
    }

    /// 后台自动查找：在缺失项原目录、音乐库文件夹与其他现有曲目目录中按文件名（不区分大小写）匹配
    fn start_missing_search(&mut self) {
        if self.missing_cache.is_empty() {
            return;
        }
        let Some(dlg) = &mut self.missing_dialog else {
            return;
        };
        if dlg.searching {
            return;
        }
        let mut roots: Vec<PathBuf> = Vec::new();
        for e in &self.missing_cache {
            if let Some(parent) = e.path.parent() {
                Self::add_search_root(&mut roots, parent);
            }
        }
        for folder in &self.data.player.folders {
            Self::add_search_root(&mut roots, Path::new(folder));
        }
        for project in &self.data.projects {
            for program in &project.programs {
                for item in program.playlist.iter().chain(program.soundboard.iter()) {
                    if let Some(parent) = item.path.parent() {
                        Self::add_search_root(&mut roots, parent);
                    }
                }
            }
        }
        for item in &self.data.player.queue {
            if let Some(parent) = item.path.parent() {
                Self::add_search_root(&mut roots, parent);
            }
        }
        let targets: Vec<(u64, String)> = self
            .missing_cache
            .iter()
            .map(|e| {
                let name = e
                    .path
                    .file_name()
                    .map(|s| s.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                (e.item_id, name)
            })
            .collect();
        let (tx, rx) = channel::<Vec<(u64, PathBuf)>>();
        std::thread::spawn(move || {
            let result = find_missing_candidates(&roots, &targets);
            let _ = tx.send(result);
        });
        dlg.searching = true;
        dlg.found.clear();
        dlg.error = None;
        dlg.search_rx = Some(rx);
    }

    /// 重链实现：更新路径、重新探测时长、停止正在播放的该项并清理波形缓存；不刷新缺失列表
    fn relink_track_impl(&mut self, id: u64, new_path: PathBuf) -> Result<String, String> {
        if !new_path.is_file() {
            return Err(trf("文件不存在：{}", &[&new_path.display()]));
        }
        let probe_tx = self.probe_tx.clone();
        let title = {
            let Some(item) = self.data.find_track_mut(id) else {
                return Err("曲目已不存在".to_string());
            };
            item.path = new_path.clone();
            item.duration = None;
            let title = item.title.clone();
            scan::spawn_probe(id, new_path, probe_tx);
            title
        };
        self.mark_dirty();
        // 正在播放该曲目：停止播放，避免继续读取旧路径
        if self.controller.now.as_ref().map(|n| n.item_id) == Some(id) {
            self.controller.stop(self.engine.as_ref());
        }
        // 内嵌波形缓存对应此曲目时清除，下次重新计算
        if self.inline_wave.as_ref().map(|w| w.item_id) == Some(id) {
            self.inline_wave = None;
        }
        Ok(title)
    }

    /// 重链指定曲目到新文件路径并提示结果
    pub fn relink_track(&mut self, id: u64, new_path: PathBuf) -> bool {
        match self.relink_track_impl(id, new_path) {
            Ok(title) => {
                self.refresh_missing();
                self.show_toast(ToastKind::Success, format!("已重新链接「{title}」"));
                true
            }
            Err(e) => {
                self.show_toast(ToastKind::Error, e);
                false
            }
        }
    }

    /// 缺失文件重链弹窗：列出缺失项，支持自动查找、重新定位与重新检查
    fn ui_missing_dialog(&mut self, ctx: &egui::Context) {
        if self.missing_dialog.is_none() {
            return;
        }
        let p = self.p;
        let mut open = true;
        let mut close_clicked = false;
        let mut recheck = false;
        let mut auto_search = false;
        let mut apply_all = false;
        let mut apply_one: Option<(u64, PathBuf)> = None;
        let mut pick_one: Option<u64> = None;
        let entries = self.missing_cache.clone();
        let (found, searching, error) = match &self.missing_dialog {
            Some(d) => (d.found.clone(), d.searching, d.error.clone()),
            None => return,
        };
        let found_count = entries.iter().filter(|e| found.contains_key(&e.item_id)).count();
        egui::Window::new(tr("缺失文件重链"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(660.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(640.0);
                if entries.is_empty() {
                    ui.label(
                        RichText::new(tr("所有曲目文件均已找到，没有缺失文件。"))
                            .size(12.5)
                            .color(p.text_secondary),
                    );
                } else {
                    ui.label(
                        RichText::new(format!(
                            "检测到 {} 个曲目文件路径不存在，可能已被移动、重命名或所在磁盘未连接。",
                            entries.len()
                        ))
                        .size(12.0)
                        .color(p.text_secondary),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if searching {
                            ui.label(
                                RichText::new(tr("正在自动查找同名文件…"))
                                    .size(11.5)
                                    .color(p.text_tertiary),
                            );
                        } else if btn_small(ui, &tr("自动查找"), &p).clicked() {
                            auto_search = true;
                        }
                        if found_count > 0
                            && btn_small(ui, &i18n::trf("应用全部找到项（{found_count}）", &[&found_count]), &p).clicked()
                        {
                            apply_all = true;
                        }
                        if btn_small(ui, &tr("重新检查"), &p).clicked() {
                            recheck = true;
                        }
                    });
                    ui.add_space(6.0);
                    hline(ui, &p);
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("missing_scroll")
                        .max_height(360.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            scroll_pad_top(ui);
                            for e in &entries {
                                let alt = found.get(&e.item_id);
                                Frame::new()
                                    .fill(p.tile_bg)
                                    .stroke(Stroke::new(1.0_f32, p.border))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::same(10))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            ui.vertical(|ui| {
                                                ui.set_width(430.0);
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&e.title)
                                                            .size(13.0)
                                                            .strong()
                                                            .color(p.text),
                                                    )
                                                    .truncate(),
                                                );
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&e.location)
                                                            .size(11.0)
                                                            .color(p.text_secondary),
                                                    )
                                                    .truncate(),
                                                );
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(e.path.display().to_string())
                                                            .size(11.0)
                                                            .color(p.text_tertiary),
                                                    )
                                                    .truncate(),
                                                );
                                            });
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if btn_small(ui, &tr("重新定位…"), &p).clicked() {
                                                    pick_one = Some(e.item_id);
                                                }
                                                if let Some(path) = alt {
                                                    if btn_small(ui, &tr("应用"), &p).clicked() {
                                                        apply_one = Some((e.item_id, path.clone()));
                                                    }
                                                }
                                            });
                                        });
                                        if let Some(path) = alt {
                                            ui.add_space(2.0);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(format!(
                                                        "自动找到：{}",
                                                        path.display()
                                                    ))
                                                    .size(11.0)
                                                    .color(p.accent),
                                                )
                                                .truncate(),
                                            );
                                        }
                                    });
                                ui.add_space(6.0);
                            }
                        });
                scroll_bottom_pad(ui);
                }
                if let Some(err) = &error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).size(11.5).color(p.danger));
                }
                ui.add_space(8.0);
                hline(ui, &p);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if btn_primary(ui, &tr("关闭"), &p).clicked() {
                        close_clicked = true;
                    }
                    if searching {
                        ui.label(RichText::new(tr("查找中…")).size(11.0).color(p.text_tertiary));
                    }
                });
            });
        if auto_search {
            self.start_missing_search();
        }
        if recheck {
            self.refresh_missing();
            if !self.missing_cache.is_empty() {
                self.start_missing_search();
            }
        }
        if let Some(id) = pick_one {
            if !self.block_edit("重链文件") {
                let start_dir = self
                    .data
                    .find_track(id)
                    .and_then(|t| t.path.parent().map(|d| d.to_path_buf()))
                    .filter(|d| d.is_dir());
                let mut fd = rfd::FileDialog::new()
                    .add_filter(
                        "音频文件",
                        &[
                            "mp3", "flac", "wav", "ogg", "oga", "m4a", "mp4", "aac", "aiff", "aif",
                            "caf", "mka", "mkv",
                        ],
                    )
                    .add_filter("所有文件", &["*"]);
                if let Some(dir) = start_dir {
                    fd = fd.set_directory(dir);
                }
                if let Some(path) = fd.pick_file() {
                    self.relink_track(id, path);
                }
            }
        }
        if let Some((id, path)) = apply_one {
            if !self.block_edit("重链文件") {
                self.relink_track(id, path);
            }
        }
        if apply_all && !self.block_edit("重链文件") {
            let list: Vec<(u64, PathBuf)> = entries
                .iter()
                .filter_map(|e| found.get(&e.item_id).map(|p| (e.item_id, p.clone())))
                .collect();
            let mut n = 0;
            for (id, path) in list {
                if self.relink_track_impl(id, path).is_ok() {
                    n += 1;
                }
            }
            if n > 0 {
                self.refresh_missing();
                self.show_toast(ToastKind::Success, format!("已重新链接 {n} 个文件"));
            }
        }
        if !open || close_clicked {
            self.missing_dialog = None;
        }
    }

    fn refresh_sysinfo(&mut self) {
        if self.sys_last.elapsed() < Duration::from_millis(1000) {
            return;
        }
        self.sys_last = Instant::now();
        self.sys.refresh_process(self.sys_pid);
        if let Some(p) = self.sys.process(self.sys_pid) {
            self.cpu_usage = p.cpu_usage();
            self.mem_bytes = p.memory();
        }
    }

    fn ui_device_popup(&mut self, ctx: &egui::Context) {
        let p = self.p;
        let mut open = self.show_device_popup;
        let mut pick: Option<Option<String>> = None;
        let mut retry_engine = false;
        let current = self.data.settings.audio_device.clone();
        let active_name = self.engine.as_ref().map(|e| e.device_name.clone());
        egui::Window::new(tr("音频输出与诊断"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(360.0)
            .anchor(Align2::RIGHT_TOP, [-16.0, 52.0])
            .show(ctx, |ui| {
                ui.set_width(330.0);
                ui.label(
                    RichText::new(tr("选择音频输出设备（切换后当前播放会停止）"))
                        .size(11.5)
                        .color(p.text_tertiary),
                );
                ui.add_space(6.0);
                if device_row(
                    ui,
                    &p,
                    "系统默认设备",
                    current.is_none(),
                    active_name.as_deref(),
                ) {
                    pick = Some(None);
                }
                let devices = self.audio_devices.clone();
                for d in &devices {
                    let selected = current.as_deref() == Some(d.as_str());
                    if device_row(ui, &p, d, selected, None) {
                        pick = Some(Some(d.clone()));
                    }
                }
                if devices.is_empty() {
                    ui.label(
                        RichText::new(tr("未枚举到输出设备")).size(12.0).color(p.text_tertiary),
                    );
                }
                ui.add_space(6.0);
                hline(ui, &p);
                ui.add_space(4.0);
                if let Some(e) = &self.engine {
                    ui.label(
                        RichText::new(format!(
                            "当前输出：{} · {} Hz · {} 声道",
                            e.device_name, e.sample_rate, e.channels
                        ))
                        .size(11.5)
                        .color(p.text_secondary),
                    );
                    let ch_text = match e.channels {
                        1 => "单声道",
                        2 => "立体声（左 / 右）",
                        _ => "仅前 2 声道输出，其余声道静音",
                    };
                    ui.label(
                        RichText::new(format!(
                            "格式：{} · 通道映射：{} · 设备 {}",
                            e.sample_format, ch_text, e.device_name
                        ))
                        .size(11.0)
                        .color(p.text_tertiary),
                    );
                    let buf_text = match e.buffer_frames {
                        Some(n) => {
                            let ms = n as f32 / e.sample_rate.max(1) as f32 * 1000.0;
                            format!(
                                "缓冲：{} 帧（约 {:.1} ms 单程输出缓冲，延迟随设备而定）",
                                n, ms
                            )
                        }
                        None => "缓冲：设备默认（无法精确估算延迟；如出现爆音可在系统音频设置减小缓冲）"
                            .to_string(),
                    };
                    ui.label(RichText::new(buf_text).size(11.0).color(p.text_secondary));
                } else if let Some(err) = &self.engine_error {
                    ui.label(
                        RichText::new(format!("音频引擎不可用：{err}"))
                            .size(11.5)
                            .color(p.danger),
                    );
                    if btn_small(ui, &tr("重试启动音频引擎"), &p).clicked() {
                        retry_engine = true;
                    }
                }
                ui.add_space(4.0);
                hline(ui, &p);
                ui.add_space(4.0);
                ui.label(RichText::new(tr("诊断")).size(12.0).strong().color(p.text_secondary));
                ui.label(
                    RichText::new(format!(
                        "CPU {:.1}% · 内存 {} · 削波指示 {}",
                        self.cpu_usage,
                        fmt_mem(self.mem_bytes),
                        if self
                            .meter_clip_until
                            .map(|t| Instant::now() < t)
                            .unwrap_or(false)
                        {
                            "亮（实际削波）"
                        } else {
                            "灭"
                        }
                    ))
                    .size(11.0)
                    .color(p.text_tertiary),
                );
                ui.label(
                    RichText::new(format!(
                        "电平  音乐 {}（峰值 {}）· 音效 {}（峰值 {}）· 输出 L {} / R {}（保持峰值 {}）",
                        fmt_meter_db(self.meter_music),
                        fmt_meter_db(self.meter_music_peak),
                        fmt_meter_db(self.meter_sfx),
                        fmt_meter_db(self.meter_sfx_peak),
                        fmt_meter_db(self.meter_l),
                        fmt_meter_db(self.meter_r),
                        fmt_meter_db(self.meter_peak),
                    ))
                    .size(11.0)
                    .color(p.text_tertiary),
                );
                let lim_txt = if self.data.settings.auto_limit {
                    format!(
                        "限幅器：开启 · 阈值 {:.1} dB · 启动 {:.1} ms / 释放 {:.0} ms · GR -{:.1} dB",
                        self.data.settings.limit_threshold_db,
                        self.data.settings.limiter_attack_ms,
                        self.data.settings.limiter_release_ms,
                        self.limiter_gr
                    )
                } else {
                    "限幅器：关闭".to_string()
                };
                ui.label(RichText::new(lim_txt).size(11.0).color(p.text_tertiary));
                ui.label(
                    RichText::new(format!(
                        "闪避：{} · 深度 {:.0}% · 阈值 {:.0} dB · 启动 {:.0} / 释放 {:.0} / 保持 {:.0} ms · {}",
                        self.data.settings.duck_sidechain.label(),
                        self.data.settings.duck_amount * 100.0,
                        self.data.settings.duck_threshold_db,
                        self.data.settings.duck_attack_ms,
                        self.data.settings.duck_release_ms,
                        self.data.settings.duck_hold_ms,
                        if self.duck_active() {
                            "手动压低中"
                        } else {
                            "手动未触发"
                        }
                    ))
                    .size(11.0)
                    .color(p.text_tertiary),
                );
                ui.label(
                    RichText::new(tr("设备列表每 2 秒自动刷新，支持热插拔；切换设备会停止当前播放。"))
                        .size(10.5)
                        .color(p.text_tertiary),
                );
                ui.horizontal(|ui| {
                    if btn_small(ui, &tr("刷新设备列表"), &p).clicked() {
                        self.audio_devices = AudioEngine::list_devices();
                    }
                    if btn_small(ui, &tr("导出诊断报告…"), &p).clicked() {
                        self.export_diagnostics(false);
                    }
                    if btn_small(ui, &tr("清空日志"), &p).clicked() {
                        diag_log::clear();
                        self.show_toast(ToastKind::Info, tr("诊断日志已清空"));
                    }
                })
            });
        self.show_device_popup = open;
        if retry_engine {
            let dev = self.data.settings.audio_device.clone();
            self.switch_audio_device(dev);
            self.show_device_popup = true;
        }
        if let Some(dev) = pick {
            self.switch_audio_device(dev);
        }
    }

    // ---------- 新建项目对话框 ----------

    fn ui_new_project_dialog(&mut self, ctx: &egui::Context) {
        let p = self.p;
        let Some(dlg) = &mut self.new_project else {
            return;
        };
        let mut submit = false;
        let mut cancel = false;
        let mut pick_file = false;
        let mut pick_folder = false;
        egui::Window::new(tr("新建项目"))
            .collapsible(false)
            .resizable(false)
            .default_width(470.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(450.0);
                ui.label(RichText::new(tr("项目名称")).size(12.0).color(p.text_secondary));
                ui.add_space(3.0);
                ui.add(
                    egui::TextEdit::singleline(&mut dlg.name)
                        .desired_width(f32::INFINITY)
                        .hint_text(&tr("例如：元旦晚会")),
                );
                ui.add_space(10.0);
                ui.label(RichText::new(tr("存储位置（必选）")).size(12.0).color(p.text_secondary));
                ui.add_space(4.0);
                let card_w = ((ui.available_width() - 8.0) / 2.0).max(120.0);
                ui.horizontal(|ui| {
                    let file_sel = dlg.mode == NewProjectMode::File;
                    if mode_card(
                        ui,
                        &p,
                        card_w,
                        78.0,
                        "引用模式 · 项目文件",
                        "保存为单个项目文件，音频保持原位置引用",
                        file_sel,
                    ) {
                        dlg.mode = NewProjectMode::File;
                        dlg.path.clear();
                        dlg.error = None;
                    }
                    let folder_sel = dlg.mode == NewProjectMode::Folder;
                    if mode_card(
                        ui,
                        &p,
                        card_w,
                        78.0,
                        "复制模式 · 项目文件夹",
                        "保存到项目文件夹，音频复制到该文件夹内",
                        folder_sel,
                    ) {
                        dlg.mode = NewProjectMode::Folder;
                        dlg.path.clear();
                        dlg.error = None;
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let label = if dlg.mode == NewProjectMode::File {
                        "选择项目文件…"
                    } else {
                        "选择项目文件夹…"
                    };
                    if btn(ui, label, &p).clicked() {
                        if dlg.mode == NewProjectMode::File {
                            pick_file = true;
                        } else {
                            pick_folder = true;
                        }
                    }
                    if !dlg.path.is_empty() && btn_small(ui, &tr("清除"), &p).clicked() {
                        dlg.path.clear();
                    }
                });
                ui.add_space(4.0);
                if dlg.path.is_empty() {
                    ui.label(
                        RichText::new(tr("尚未选择存储位置")).size(11.5).color(p.warning),
                    );
                } else {
                    ui.add(
                        egui::Label::new(
                            RichText::new(trf("位置：{}", &[&dlg.path]))
                                .size(11.5)
                                .color(p.text_secondary),
                        )
                        .wrap(),
                    );
                }
                if let Some(err) = &dlg.error {
                    ui.add_space(2.0);
                    ui.label(RichText::new(err).size(11.5).color(p.danger));
                }
                ui.add_space(12.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn_primary(ui, &tr("创建项目"), &p).clicked() {
                        submit = true;
                    }
                    if btn(ui, &tr("取消"), &p).clicked() {
                        cancel = true;
                    }
                });
            });
        if pick_file {
            let default_name = if dlg.name.trim().is_empty() {
                "新项目".to_string()
            } else {
                dlg.name.trim().to_string()
            };
            if let Some(path) = rfd::FileDialog::new()
                .set_file_name(format!("{default_name}.musiclist.json"))
                .add_filter("项目文件", &["json"])
                .save_file()
            {
                let mut pth = path.to_string_lossy().to_string();
                if !pth.to_ascii_lowercase().ends_with(".json") {
                    pth.push_str(".json");
                }
                dlg.path = pth;
                dlg.error = None;
            }
        }
        if pick_folder {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                dlg.path = dir.to_string_lossy().to_string();
                dlg.error = None;
            }
        }
        if submit {
            let name = dlg.name.trim().to_string();
            let path = dlg.path.trim().to_string();
            let mode = dlg.mode;
            if name.is_empty() {
                dlg.error = Some("请输入项目名称".into());
            } else if path.is_empty() {
                dlg.error = Some("请选择项目存储位置（项目文件或项目文件夹）".into());
            } else {
                let storage = match mode {
                    NewProjectMode::File => ProjectStorage::File { path },
                    NewProjectMode::Folder => ProjectStorage::Folder { dir: path },
                };
                self.new_project = None;
                self.create_project(name, storage);
            }
        } else if cancel {
            self.new_project = None;
        }
    }

    // ---------- 打开项目对话框 ----------

    fn ui_open_project_dialog(&mut self, ctx: &egui::Context) {
        let p = self.p;
        if self.open_project.is_none() {
            return;
        }
        let mut pick_file = false;
        let mut pick_folder = false;
        let mut cancel = false;
        let error = self.open_project.as_ref().and_then(|d| d.error.clone());
        egui::Window::new(tr("打开项目"))
            .collapsible(false)
            .resizable(false)
            .default_width(430.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(410.0);
                ui.label(
                    RichText::new(
                        "选择之前保存的 MusicList 项目文件（.json），或包含 project.json 的项目文件夹。打开后会加入项目列表并切换到项目模式。",
                    )
                    .size(12.0)
                    .color(p.text_secondary),
                );
                ui.add_space(12.0);
                if btn_primary(ui, &tr("选择项目文件（.json）…"), &p).clicked() {
                    pick_file = true;
                }
                ui.add_space(6.0);
                if btn(ui, &tr("选择项目文件夹…"), &p).clicked() {
                    pick_folder = true;
                }
                if let Some(err) = &error {
                    ui.add_space(8.0);
                    ui.label(RichText::new(err).size(11.5).color(p.danger));
                }
                ui.add_space(12.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn(ui, &tr("取消"), &p).clicked() {
                        cancel = true;
                    }
                });
            });
        if pick_file {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("项目文件", &["json"])
                .add_filter("所有文件", &["*"])
                .pick_file()
            {
                match self.open_project_from_file(&path) {
                    Ok(()) => self.open_project = None,
                    Err(e) => {
                        if let Some(d) = &mut self.open_project {
                            d.error = Some(e);
                        }
                    }
                }
            }
        }
        if pick_folder {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                match self.open_project_from_folder(&dir) {
                    Ok(()) => self.open_project = None,
                    Err(e) => {
                        if let Some(d) = &mut self.open_project {
                            d.error = Some(e);
                        }
                    }
                }
            }
        }
        if cancel {
            self.open_project = None;
        }
    }

    // ---------- 初次启动引导 ----------

    fn ui_onboarding(&mut self, ctx: &egui::Context) {
        if self.data.settings.onboarded {
            return;
        }
        let p = self.p;
        let mut finish = false;
        let mut pick_project = false;
        let mut pick_player = false;
        egui::Window::new(tr("欢迎使用 MusicList"))
            .collapsible(false)
            .resizable(false)
            .default_width(620.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(600.0);
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), Sense::hover());
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(9), p.accent);
                    paint_icon(ui.painter(), rect.shrink(6.0), Icon::Music, p.accent_text);
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(tr("MusicList 初始设置")).size(18.0).strong().color(p.text));
                        ui.label(
                            RichText::new(tr("开始之前，请告诉我们你主要打算如何使用它"))
                                .size(12.0)
                                .color(p.text_secondary),
                        );
                    });
                });
                ui.add_space(12.0);
                ui.label(RichText::new(tr("用途")).size(12.5).strong().color(p.text_secondary));
                ui.add_space(4.0);
                let card_w = ((ui.available_width() - 10.0) / 2.0).max(180.0);
                ui.horizontal(|ui| {
                    if mode_card(
                        ui,
                        &p,
                        card_w,
                        112.0,
                        "排歌 / 演出 · 项目模式",
                        "按项目和节目组织播放列表与音效板，每首曲目可单独设置音量、区段与均衡器",
                        self.onboarding_choice == AppMode::Project,
                    ) {
                        pick_project = true;
                    }
                    if mode_card(
                        ui,
                        &p,
                        card_w,
                        112.0,
                        "日常听歌 · 播放器模式",
                        "扫描本地音乐库，像普通播放器一样管理播放队列与音质属性",
                        self.onboarding_choice == AppMode::Player,
                    ) {
                        pick_player = true;
                    }
                });
                ui.add_space(12.0);
                hline(ui, &p);
                ui.add_space(10.0);
                ui.label(RichText::new(tr("文件关联")).size(12.5).strong().color(p.text_secondary));
                ui.add_space(4.0);
                if toggle(
                    ui,
                    &mut self.onboarding_assoc,
                    "关联音频文件格式（.mp3 / .flac / .wav / .ogg / .m4a 等）",
                    &p,
                )
                .changed()
                {
                    // 仅记录选择，完成引导后统一写入注册表
                }
                ui.add_space(2.0);
                ui.label(
                    RichText::new(tr("开启后双击音频文件会用 MusicList 打开；仅写入当前用户注册表，不会覆盖你已有的默认关联，可随时在设置中关闭。"))
                        .size(11.0)
                        .color(p.text_tertiary),
                );
                ui.add_space(14.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn_primary(ui, &tr("开始使用"), &p).clicked() {
                        finish = true;
                    }
                });
            });
        if pick_project {
            self.onboarding_choice = AppMode::Project;
        }
        if pick_player {
            self.onboarding_choice = AppMode::Player;
        }
        if finish {
            self.data.settings.onboarded = true;
            self.mode = self.onboarding_choice;
            self.data.settings.last_mode = self.mode;
            if self.onboarding_assoc {
                match integration::register_audio_associations() {
                    Ok(res) => {
                        self.assoc_status = integration::association_status();
                        self.show_toast(
                            ToastKind::Success,
                            format!(
                                "已关联 {} 种音频格式{}",
                                res.linked,
                                if res.skipped > 0 {
                                    trf("（跳过 {} 种已有默认关联的格式）", &[&res.skipped])
                                } else {
                                    String::new()
                                }
                            ),
                        );
                    }
                    Err(e) => self.show_toast(ToastKind::Error, format!("关联音频格式失败：{e}")),
                }
            }
            self.mark_dirty();
            self.save_now();
        }
    }

    fn ui_recording_overlay(&mut self, ctx: &egui::Context) {
        let p = self.p;
        egui::Area::new(egui::Id::new("recording-overlay"))
            .anchor(Align2::CENTER_TOP, [0.0, 56.0])
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(p.card_bg)
                    .stroke(Stroke::new(1.0_f32, p.accent))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        let text = match &self.recording {
                            Some(HotkeyTarget::Track(id)) => {
                                let title = self
                                    .data
                                    .find_track(*id)
                                    .map(|t| t.title.clone())
                                    .unwrap_or_else(|| "曲目".into());
                                format!(
                                    "请为「{title}」按下绑定按键…（Esc 取消，Backspace 清除；主键盘 1-9 与已用快捷键不可用）"
                                )
                            }
                            _ => "请按下要绑定的快捷键…（Esc 取消，Backspace 清除绑定）".to_string(),
                        };
                        ui.label(RichText::new(text).size(13.0).color(p.accent));
                    });
            });
    }

    // ---------- 拖拽排序 / 跨列表移动 ----------

    pub fn start_drag_track(&mut self, source: DragSource, item_id: u64) {
        let Some(item) = self.data.find_track(item_id) else {
            return;
        };
        let label = item.title.clone();
        if matches!(source, DragSource::Soundboard { .. }) {
            self.sb_drag_flip_last = Instant::now() - Duration::from_secs(2);
        }
        self.drag = Some(DragState {
            source,
            item_id,
            label,
        });
    }

    fn resolve_drop_target(&self, pos: egui::Pos2) -> Option<DropTarget> {
        self.drag.as_ref()?;
        if self.mode == AppMode::Project {
            let (Some(pid), Some(gid)) = (self.selected_project, self.selected_program) else {
                return None;
            };
            if !self.soundboard_slot_rects.is_empty() && self.soundboard_rect.contains(pos) {
                let slot = grid_slot_at(&self.soundboard_slot_rects, pos);
                return Some(DropTarget::Soundboard {
                    project_id: pid,
                    program_id: gid,
                    slot,
                });
            }
            if self.playlist_rect.contains(pos) {
                let prog = self.data.program(pid, gid)?;
                // 悬停在组头上：加入该音乐组（空组也支持）
                if let Some((group_id, _)) = self
                    .playlist_group_rects
                    .iter()
                    .find(|(_, r)| r.contains(pos))
                {
                    let index = prog
                        .playlist
                        .iter()
                        .position(|t| t.group_id == Some(*group_id))
                        .unwrap_or(prog.playlist.len());
                    return Some(DropTarget::Playlist {
                        project_id: pid,
                        program_id: gid,
                        index,
                        group_hint: Some(GroupDropHint::Join(*group_id)),
                    });
                }
                let visible_pos = list_insert_index(&self.playlist_rows, pos);
                // 搜索过滤时可见行索引映射回完整播放列表索引
                let index = self
                    .playlist_visible_indices
                    .get(visible_pos)
                    .copied()
                    .unwrap_or(prog.playlist.len());
                // 根据悬停的曲目行判断音乐组归属
                let hovered_row = self
                    .playlist_rows
                    .iter()
                    .find(|(_, r)| pos.y >= r.top() && pos.y <= r.bottom())
                    .or_else(|| self.playlist_rows.get(visible_pos))
                    .or_else(|| self.playlist_rows.last());
                let group_hint = hovered_row.and_then(|(row_id, _)| {
                    prog.playlist
                        .iter()
                        .find(|t| t.id == *row_id)
                        .map(|t| match t.group_id {
                            Some(g) => GroupDropHint::Join(g),
                            None => GroupDropHint::Leave,
                        })
                });
                return Some(DropTarget::Playlist {
                    project_id: pid,
                    program_id: gid,
                    index,
                    group_hint,
                });
            }
            None
        } else if self.mode != AppMode::Home && self.queue_rect.contains(pos) {
            let visible_pos = list_insert_index(&self.queue_rows, pos);
            let index = self
                .queue_visible_indices
                .get(visible_pos)
                .copied()
                .unwrap_or(self.data.player.queue.len());
            Some(DropTarget::Queue { index })
        } else {
            None
        }
    }

    fn stop_if_moved_playing(&mut self, id: u64) {
        if self.controller.now.as_ref().map(|n| n.item_id) == Some(id) {
            self.controller.stop(self.engine.as_ref());
        }
        if let Some(e) = &self.engine {
            e.stop_sfx(id);
        }
    }

    fn perform_drop(&mut self, drag: DragState, target: DropTarget) {
        let id = drag.item_id;
        let Some(mut item) = self.data.find_track(id).cloned() else {
            return;
        };
        match target {
            DropTarget::Playlist {
                project_id,
                program_id,
                index,
                group_hint,
            } => {
                let same = matches!(
                    &drag.source,
                    DragSource::Playlist { project_id: p, program_id: g }
                        if *p == project_id && *g == program_id
                );
                let old_idx = if same {
                    let Some(prog) = self.data.program_mut(project_id, program_id) else {
                        return;
                    };
                    let Some(pos) = prog.playlist.iter().position(|t| t.id == id) else {
                        return;
                    };
                    prog.playlist.remove(pos);
                    Some(pos)
                } else {
                    self.remove_track_by_id(id);
                    self.stop_if_moved_playing(id);
                    None
                };
                let Some(prog) = self.data.program_mut(project_id, program_id) else {
                    return;
                };
                // 先按移除前的位置修正插入索引，再按移除后的长度截断
                let mut idx = index;
                if let Some(old) = old_idx {
                    if old < idx {
                        idx -= 1;
                    }
                }
                let idx = idx.min(prog.playlist.len());
                item.group_id = match group_hint {
                    Some(GroupDropHint::Join(g)) => {
                        if prog.groups.iter().any(|x| x.id == g) {
                            Some(g)
                        } else {
                            None
                        }
                    }
                    Some(GroupDropHint::Leave) => None,
                    None => {
                        // 未提供组提示时按相邻曲目判断组归属
                        let prev_group = if idx > 0 {
                            prog.playlist.get(idx - 1).and_then(|t| t.group_id)
                        } else {
                            None
                        };
                        let next_group = prog.playlist.get(idx).and_then(|t| t.group_id);
                        match (prev_group, next_group) {
                            (Some(a), Some(b)) if a == b => Some(a),
                            (Some(_), None) => None,
                            (None, Some(b)) => Some(b),
                            (Some(_), Some(b)) => Some(b),
                            (None, None) => None,
                        }
                    }
                };
                prog.playlist.insert(idx, item);
                self.select_single(id);
                self.mark_dirty();
                self.sync_playback_index();
            }
            DropTarget::Soundboard {
                project_id,
                program_id,
                slot,
            } => {
                let same = matches!(
                    &drag.source,
                    DragSource::Soundboard { project_id: p, program_id: g }
                        if *p == project_id && *g == program_id
                );
                if same {
                    self.move_soundboard_item_to_slot(project_id, program_id, id, slot);
                } else {
                    self.remove_track_by_id(id);
                    self.stop_if_moved_playing(id);
                    let Some(prog) = self.data.program_mut(project_id, program_id) else {
                        return;
                    };
                    // 目标格已有音效时，把原有音效移到最小空闲格，避免丢失
                    if let Some(occupied) = prog
                        .soundboard
                        .iter()
                        .position(|t| t.soundboard_slot == Some(slot))
                    {
                        let used: HashSet<usize> = prog
                            .soundboard
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| *i != occupied)
                            .filter_map(|(_, t)| t.soundboard_slot)
                            .collect();
                        let mut free = 0usize;
                        while used.contains(&free) {
                            free += 1;
                        }
                        prog.soundboard[occupied].soundboard_slot = Some(free);
                    }
                    item.soundboard_slot = Some(slot);
                    prog.soundboard.push(item);
                    self.mark_dirty();
                }
                self.select_single(id);
            }
            DropTarget::Queue { index } => {
                let same = matches!(drag.source, DragSource::Queue);
                let old_idx = if same {
                    let Some(pos) = self.data.player.queue.iter().position(|t| t.id == id) else {
                        return;
                    };
                    self.data.player.queue.remove(pos);
                    Some(pos)
                } else {
                    self.remove_track_by_id(id);
                    self.stop_if_moved_playing(id);
                    None
                };
                let mut idx = index;
                if let Some(old) = old_idx {
                    if old < idx {
                        idx -= 1;
                    }
                }
                let idx = idx.min(self.data.player.queue.len());
                self.data.player.queue.insert(idx, item);
                self.select_single(id);
                self.mark_dirty();
                self.sync_playback_index();
            }
        }
    }

    fn paint_drop_indicator(&self, ctx: &egui::Context, target: &DropTarget) {
        let p = self.p;
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("drop-indicator"),
        ));
        match target {
            DropTarget::Playlist { index, group_hint, .. } => {
                if let Some(GroupDropHint::Join(gid)) = group_hint {
                    if let Some((_, r)) = self.playlist_group_rects.iter().find(|(id, _)| id == gid) {
                        painter.rect_filled(*r, CornerRadius::same(6), p.selection);
                        painter.rect_stroke(
                            *r,
                            CornerRadius::same(6),
                            Stroke::new(1.5_f32, p.accent),
                            StrokeKind::Inside,
                        );
                    }
                }
                let rows = &self.playlist_rows;
                let y = if rows.is_empty() {
                    self.playlist_rect.center().y
                } else if *index < rows.len() {
                    rows[*index].1.top()
                } else {
                    rows.last().map(|r| r.1.bottom()).unwrap_or(0.0)
                };
                let l = self.playlist_rect.left() + 8.0;
                let r = self.playlist_rect.right() - 8.0;
                painter.rect_filled(
                    Rect::from_min_max(egui::pos2(l, y - 1.0), egui::pos2(r, y + 1.0)),
                    CornerRadius::same(1),
                    p.accent,
                );
                painter.circle_filled(egui::pos2(l, y), 3.5, p.accent);
            }
            DropTarget::Soundboard { slot, .. } => {
                if let Some((_, r)) = self
                    .soundboard_slot_rects
                    .iter()
                    .find(|(s, _)| s == slot)
                {
                    painter.rect_filled(*r, CornerRadius::same(8), p.selection);
                    painter.rect_stroke(
                        *r,
                        CornerRadius::same(8),
                        Stroke::new(1.5_f32, p.accent),
                        StrokeKind::Inside,
                    );
                }
            }
            DropTarget::Queue { index } => {
                let rows = &self.queue_rows;
                let y = if rows.is_empty() {
                    self.queue_rect.center().y
                } else if *index < rows.len() {
                    rows[*index].1.top()
                } else {
                    rows.last().map(|r| r.1.bottom()).unwrap_or(0.0)
                };
                let l = self.queue_rect.left() + 8.0;
                let r = self.queue_rect.right() - 8.0;
                painter.rect_filled(
                    Rect::from_min_max(egui::pos2(l, y - 1.0), egui::pos2(r, y + 1.0)),
                    CornerRadius::same(1),
                    p.accent,
                );
                painter.circle_filled(egui::pos2(l, y), 3.5, p.accent);
            }
        }
    }

    fn drop_hint_text(&self, target: &DropTarget, drag: &DragState) -> Option<String> {
        match target {
            DropTarget::Playlist {
                project_id,
                program_id,
                group_hint,
                ..
            } => match group_hint {
                Some(GroupDropHint::Join(gid)) => {
                    let name = self
                        .data
                        .program(*project_id, *program_id)
                        .and_then(|p| p.groups.iter().find(|g| g.id == *gid))
                        .map(|g| g.name.clone())?;
                    Some(format!("松手后加入「{name}」"))
                }
                Some(GroupDropHint::Leave) => {
                    let in_group = match &drag.source {
                        DragSource::Playlist {
                            project_id: sp,
                            program_id: sg,
                        } => self
                            .data
                            .program(*sp, *sg)
                            .and_then(|p| p.playlist.iter().find(|t| t.id == drag.item_id))
                            .and_then(|t| t.group_id)
                            .is_some(),
                        _ => false,
                    };
                    if in_group {
                        Some("松手后移出音乐组".to_string())
                    } else {
                        Some("松手后移到此处".to_string())
                    }
                }
                None => Some("松手后移到此处".to_string()),
            },
            DropTarget::Soundboard {
                project_id,
                program_id,
                slot,
            } => {
                let mut msg = trf("松手后移到音效板第 {} 格", &[&(slot + 1)]);
                if let Some(prog) = self.data.program(*project_id, *program_id) {
                    let occupant = prog
                        .soundboard
                        .iter()
                        .find(|t| t.soundboard_slot == Some(*slot) && t.id != drag.item_id);
                    let same = matches!(
                        &drag.source,
                        DragSource::Soundboard { project_id: p, program_id: g }
                            if *p == *project_id && *g == *program_id
                    );
                    if let Some(occ) = occupant {
                        if same {
                            if let Some(cur_slot) = self
                                .data
                                .find_track(drag.item_id)
                                .and_then(|t| t.soundboard_slot)
                            {
                                msg = format!(
                                    "松手后与「{}」交换：原音效将移至第 {} 格",
                                    occ.title,
                                    cur_slot + 1
                                );
                            }
                        } else {
                            // 与落位处理逻辑一致：原音效移到最小空闲格
                            let used: HashSet<usize> = prog
                                .soundboard
                                .iter()
                                .filter(|t| t.id != occ.id)
                                .filter_map(|t| t.soundboard_slot)
                                .collect();
                            let mut free = 0usize;
                            while used.contains(&free) {
                                free += 1;
                            }
                            msg = format!(
                                "原音效「{}」将移至第 {} 格",
                                occ.title,
                                free + 1
                            );
                        }
                    }
                }
                Some(msg)
            }
            DropTarget::Queue { .. } => Some("松手后移到播放队列".to_string()),
        }
    }

    /// 音效板内拖动时实时移动槽位（鼠标到哪一格就放到哪一格；目标格有音效则交换）
    fn move_soundboard_item_to_slot(
        &mut self,
        pid: u64,
        gid: u64,
        item_id: u64,
        target_slot: usize,
    ) {
        let Some(prog) = self.data.program_mut(pid, gid) else {
            return;
        };
        let Some(cur_idx) = prog.soundboard.iter().position(|t| t.id == item_id) else {
            return;
        };
        let cur_slot = prog.soundboard[cur_idx].soundboard_slot.unwrap_or(0);
        if cur_slot == target_slot {
            return;
        }
        if let Some(other_idx) = prog
            .soundboard
            .iter()
            .position(|t| t.id != item_id && t.soundboard_slot == Some(target_slot))
        {
            prog.soundboard[other_idx].soundboard_slot = Some(cur_slot);
        }
        prog.soundboard[cur_idx].soundboard_slot = Some(target_slot);
        self.mark_dirty();
    }

    fn live_reorder_soundboard(&mut self, pid: u64, gid: u64, item_id: u64, slot: usize) {
        self.move_soundboard_item_to_slot(pid, gid, item_id, slot);
    }

    fn handle_drag_drop(&mut self, ctx: &egui::Context) {
        let Some(drag) = self.drag.clone() else {
            self.drag_hover = None;
            return;
        };
        if self.is_locked() {
            // 演出锁定：取消内部拖拽（排序 / 跨列表移动）
            if ctx.input(|i| i.pointer.any_released()) {
                self.drag = None;
                self.drag_hover = None;
            }
            return;
        }
        let (pointer, released, down) = ctx.input(|i| {
            (
                i.pointer
                    .interact_pos()
                    .or(i.pointer.latest_pos()),
                i.pointer.any_released(),
                i.pointer.primary_down(),
            )
        });
        // 拖动音效到音效板顶部/底部边缘时自动翻页（带冷却）
        let mut flipped = false;
        if let Some(pos) = pointer {
            if self.mode == AppMode::Project
                && matches!(drag.source, DragSource::Soundboard { .. })
                && self.soundboard_rect.contains(pos)
            {
                let grid = if self.soundboard_grid_rect.width() > 0.0 {
                    self.soundboard_grid_rect
                } else {
                    self.soundboard_rect
                };
                let near_top = pos.y < grid.top() + 8.0;
                let near_bottom = pos.y > grid.bottom() - 8.0;
                if (near_top || near_bottom)
                    && self.sb_drag_flip_last.elapsed() > Duration::from_millis(550)
                {
                    let before = self.sb_page;
                    self.sfx_page(if near_top { -1 } else { 1 });
                    self.sb_drag_flip_last = Instant::now();
                    if self.sb_page != before {
                        flipped = true;
                        self.sb_scroll_acc = 0.0;
                    }
                }
            }
        }
        if flipped {
            self.drag_hover = None;
        } else if let Some(pos) = pointer {
            self.drag_hover = self.resolve_drop_target(pos);
        }
        // 音效板内拖动：实时跟随鼠标移动到目标格
        if let Some(DropTarget::Soundboard {
            project_id,
            program_id,
            slot,
        }) = self.drag_hover.clone()
        {
            if let DragSource::Soundboard {
                project_id: sp,
                program_id: sg,
            } = &drag.source
            {
                if *sp == project_id && *sg == program_id {
                    self.live_reorder_soundboard(*sp, *sg, drag.item_id, slot);
                }
            }
        }
        if let Some(target) = &self.drag_hover {
            self.paint_drop_indicator(ctx, target);
        }
        if let Some(pos) = pointer {
            let p = self.p;
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                egui::Id::new("drag-layer"),
            ));
            let hint = self
                .drag_hover
                .as_ref()
                .and_then(|t| self.drop_hint_text(t, &drag));
            let g = painter.layout_no_wrap(
                drag.label.clone(),
                FontId::proportional(12.5),
                p.text,
            );
            let hg = hint.as_ref().map(|h| {
                painter.layout_no_wrap(h.clone(), FontId::proportional(11.5), p.accent)
            });
            let g_size = g.size();
            let w = g_size
                .x
                .max(hg.as_ref().map(|h| h.size().x).unwrap_or(0.0))
                + 18.0;
            let h = g_size.y
                + hg.as_ref().map(|h| h.size().y + 4.0).unwrap_or(0.0)
                + 10.0;
            let rect = Rect::from_min_size(
                egui::pos2(pos.x + 14.0, pos.y + 10.0),
                egui::vec2(w, h),
            );
            painter.rect_filled(rect, CornerRadius::same(6), p.card_bg);
            painter.rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(1.0_f32, p.accent),
                StrokeKind::Inside,
            );
            painter.galley(rect.min + egui::vec2(9.0, 5.0), g, p.text);
            if let Some(hg) = hg {
                painter.galley(
                    rect.min + egui::vec2(9.0, 5.0 + g_size.y + 4.0),
                    hg,
                    p.accent,
                );
            }
        }
        if released {
            if let Some(t) = self.drag_hover.clone() {
                self.perform_drop(drag, t);
            }
            self.drag = None;
            self.drag_hover = None;
        } else if !down {
            self.drag = None;
            self.drag_hover = None;
        }
        ctx.request_repaint();
    }
}

/// 把 egui 的按键转成数字字符（主键盘与小键盘的 Num0..Num9 都映射到同一枚举）。
/// 用于 Shift+数字快速序号：egui 的 `key_pressed` 读逻辑键，Shift+1 会变成 '!'，
/// 必须读 Event::Key 的 physical_key 才能识别物理数字键。
fn key_to_digit(key: egui::Key) -> Option<char> {
    match key {
        egui::Key::Num0 => Some('0'),
        egui::Key::Num1 => Some('1'),
        egui::Key::Num2 => Some('2'),
        egui::Key::Num3 => Some('3'),
        egui::Key::Num4 => Some('4'),
        egui::Key::Num5 => Some('5'),
        egui::Key::Num6 => Some('6'),
        egui::Key::Num7 => Some('7'),
        egui::Key::Num8 => Some('8'),
        egui::Key::Num9 => Some('9'),
        _ => None,
    }
}

fn list_insert_index(rows: &[(u64, Rect)], pos: egui::Pos2) -> usize {
    for (i, (_id, rect)) in rows.iter().enumerate() {
        if pos.y < rect.center().y {
            return i;
        }
    }
    rows.len()
}

/// 根据指针位置返回音效板目标槽位（命中格子直接返回，否则取最近格子）
fn grid_slot_at(slots: &[(usize, Rect)], pos: egui::Pos2) -> usize {
    if slots.is_empty() {
        return 0;
    }
    if let Some((slot, _)) = slots.iter().find(|(_, r)| r.contains(pos)) {
        return *slot;
    }
    let mut best: Option<(usize, f32)> = None;
    for (slot, rect) in slots {
        let d = (pos - rect.center()).length();
        if best.map(|(_, bd)| d < bd).unwrap_or(true) {
            best = Some((*slot, d));
        }
    }
    best.map(|(s, _)| s).unwrap_or(0)
}

/// 峰值保持：输入创新高立即刷新，否则保持 hold_ms 后按帧衰减
fn update_meter_peak(peak: &mut f32, at: &mut Instant, input: f32, now: Instant, hold_ms: f32) {
    if input >= *peak {
        if input > *peak + 0.0001 || *peak <= 0.0001 {
            *at = now;
        }
        *peak = input;
    } else if now.duration_since(*at).as_secs_f32() * 1000.0 > hold_ms.clamp(50.0, 10000.0) {
        *peak = (*peak * 0.96).max(input);
        if *peak <= 0.0002 {
            *peak = 0.0;
        }
    }
}

fn device_row(
    ui: &mut Ui,
    p: &Palette,
    name: &str,
    selected: bool,
    active_name: Option<&str>,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), Sense::click());
    let bg = if selected {
        p.selection
    } else if resp.hovered() {
        p.hover
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, CornerRadius::same(6), bg);
    }
    if selected {
        paint_icon(
            painter,
            Rect::from_center_size(egui::pos2(rect.left() + 16.0, rect.center().y), egui::vec2(12.0, 12.0)),
            Icon::Check,
            p.accent,
        );
    }
    let text_color = if selected { p.accent } else { p.text };
    let clip = Rect::from_min_max(
        egui::pos2(rect.left() + 28.0, rect.top()),
        egui::pos2(rect.right() - 8.0, rect.bottom()),
    );
    let clipped = painter.with_clip_rect(clip);
    let g = clipped.layout_no_wrap(name.to_string(), FontId::proportional(13.0), text_color);
    clipped.galley(
        egui::pos2(rect.left() + 28.0, rect.center().y - g.size().y / 2.0),
        g,
        text_color,
    );
    if let Some(active) = active_name {
        if active == name {
            painter.text(
                egui::pos2(rect.right() - 8.0, rect.center().y),
                Align2::RIGHT_CENTER,
                "当前",
                FontId::proportional(11.0),
                p.text_tertiary,
            );
        }
    }
    resp.clicked()
}

fn mode_card(
    ui: &mut Ui,
    p: &Palette,
    w: f32,
    height: f32,
    title: &str,
    desc: &str,
    selected: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, height), Sense::click());
    let painter = ui.painter();
    let bg = if selected {
        p.selection
    } else if resp.hovered() {
        p.tile_hover
    } else {
        p.tile_bg
    };
    painter.rect_filled(rect, CornerRadius::same(8), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(
            if selected { 1.5_f32 } else { 1.0_f32 },
            if selected { p.accent } else { p.border },
        ),
        StrokeKind::Inside,
    );
    let cy = rect.top() + 17.0;
    painter.circle_stroke(
        egui::pos2(rect.left() + 14.0, cy),
        6.0,
        Stroke::new(
            1.5_f32,
            if selected { p.accent } else { p.text_tertiary },
        ),
    );
    if selected {
        painter.circle_filled(egui::pos2(rect.left() + 14.0, cy), 3.0, p.accent);
    }
    // 标题按可用宽度裁剪，避免超出卡片
    let title_color = if selected { p.text } else { p.text_secondary };
    let title_clip = Rect::from_min_max(
        pos2(rect.left() + 28.0, rect.top() + 4.0),
        pos2(rect.right() - 6.0, rect.top() + 30.0),
    );
    let title_painter = painter.with_clip_rect(title_clip);
    let tg = title_painter.layout_no_wrap(title.to_string(), FontId::proportional(12.5), title_color);
    title_painter.galley(
        pos2(rect.left() + 28.0, cy - tg.size().y / 2.0),
        tg,
        title_color,
    );
    let desc_rect = Rect::from_min_max(
        pos2(rect.left() + 10.0, rect.top() + 32.0),
        pos2(rect.right() - 8.0, rect.bottom() - 4.0),
    );
    let desc_color = if selected { p.text_secondary } else { p.text_tertiary };
    let clipped = painter.with_clip_rect(desc_rect);
    let g = clipped.layout(
        desc.to_string(),
        FontId::proportional(11.0),
        desc_color,
        w - 18.0,
    );
    clipped.galley(desc_rect.left_top(), g, desc_color);
    resp.clicked()
}

/// 混音器竖向推子（0..1），拖动调节，双击回到 100%
fn mixer_fader(ui: &mut Ui, p: &Palette, value: &mut f32, height: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(20.0, height), Sense::click_and_drag());
    let mut changed = false;
    let top = rect.top() + 6.0;
    let bottom = rect.bottom() - 6.0;
    let cx = rect.center().x;
    if resp.is_pointer_button_down_on() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((bottom - pos.y) / (bottom - top)).clamp(0.0, 1.0);
            if (t - *value).abs() > 1e-4 {
                *value = t;
                changed = true;
            }
        }
    }
    if resp.double_clicked() {
        *value = 1.0;
        changed = true;
    }
    let painter = ui.painter();
    let track = Rect::from_min_max(pos2(cx - 2.0, top), pos2(cx + 2.0, bottom));
    painter.rect_filled(track, CornerRadius::same(2), p.pressed);
    let t = value.clamp(0.0, 1.0);
    let ky = bottom - t * (bottom - top);
    if ky < bottom - 0.5 {
        let fill = Rect::from_min_max(pos2(cx - 2.0, ky), pos2(cx + 2.0, bottom));
        painter.rect_filled(fill, CornerRadius::same(2), p.accent);
    }
    let hovered = resp.hovered() || resp.dragged();
    let r = if hovered { 6.5 } else { 5.5 };
    let kc = pos2(cx, ky);
    painter.circle_filled(kc, r, if hovered { p.text } else { p.text_secondary });
    if hovered {
        painter.circle_stroke(kc, r + 2.0, Stroke::new(1.2_f32, p.accent));
    }
    let _ = resp.on_hover_text(&tr("拖动调节音量，双击回到 100%"));
    changed
}

/// 混音器分段电平条：-48..0 dB 映射为 12 段（绿 → 黄 → 红），可叠加峰值保持线
fn mixer_meter(ui: &mut Ui, p: &Palette, level: f32, peak: f32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, height), Sense::hover());
    let painter = ui.painter();
    let segs = 12usize;
    let gap = 1.5;
    let seg_h = (rect.height() - gap * (segs as f32 - 1.0)) / segs as f32;
    let to_frac = |v: f32| -> f32 {
        if v <= 0.0001 {
            0.0
        } else {
            let db = 20.0 * v.max(0.0001).log10();
            ((db + 48.0) / 48.0).clamp(0.0, 1.0)
        }
    };
    let lit = (to_frac(level) * segs as f32).ceil() as usize;
    for i in 0..segs {
        let y1 = rect.bottom() - i as f32 * (seg_h + gap);
        let y0 = y1 - seg_h;
        let seg = Rect::from_min_max(pos2(rect.left(), y0), pos2(rect.right(), y1));
        let pos = (i as f32 + 0.5) / segs as f32;
        let color = if i >= lit {
            p.tile_bg
        } else if pos > 0.88 {
            p.danger
        } else if pos > 0.68 {
            p.warning
        } else {
            p.success
        };
        painter.rect_filled(seg, CornerRadius::same(1), color);
    }
    let pf = to_frac(peak);
    if pf > 0.01 {
        let py = rect.bottom() - pf * rect.height();
        painter.line_segment(
            [pos2(rect.left(), py), pos2(rect.right(), py)],
            Stroke::new(1.5_f32, p.text),
        );
    }
}

/// 混音器小按钮（静音：喇叭图标 / 独奏：S），激活时按对应颜色高亮
fn mixer_toggle(
    ui: &mut Ui,
    p: &Palette,
    icon: Option<Icon>,
    text: &str,
    active: bool,
    active_color: Color32,
    tip: &str,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(28.0, 18.0), Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let painter = ui.painter();
    let bg = if active {
        active_color.gamma_multiply(0.22)
    } else if pressed {
        p.pressed
    } else if hovered {
        p.tile_hover
    } else {
        p.tile_bg
    };
    painter.rect_filled(rect, CornerRadius::same(4), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, if active { active_color } else { p.border }),
        StrokeKind::Inside,
    );
    let fg = if active { active_color } else { p.text_secondary };
    if let Some(ic) = icon {
        paint_icon(
            painter,
            Rect::from_center_size(rect.center(), egui::vec2(13.0, 13.0)),
            ic,
            fg,
        );
    } else {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(11.0),
            fg,
        );
    }
    resp.on_hover_text(tip).clicked()
}

/// 混音器单列：标签 + 竖推子/电平条 + 静音/独奏 + 百分比输入
fn mixer_strip(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    value: &mut f32,
    meter: f32,
    peak: f32,
    muted: &mut bool,
    solo: Option<&mut bool>,
    clip: Option<bool>,
) -> bool {
    let mut changed = false;
    let col_w = 92.0;
    ui.allocate_ui_with_layout(
        egui::vec2(col_w, 152.0),
        Layout::top_down(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            // 标签（总输出列在标签旁显示削波指示点）
            {
                let (lr, _) = ui.allocate_exact_size(egui::vec2(col_w, 16.0), Sense::hover());
                let painter = ui.painter();
                let text_color = if clip == Some(true) {
                    p.danger
                } else {
                    p.text_secondary
                };
                let galley = painter.layout_no_wrap(
                    label.to_string(),
                    FontId::proportional(11.5),
                    text_color,
                );
                let tw = galley.size().x;
                let extra = if clip.is_some() { 12.0 } else { 0.0 };
                let x0 = lr.center().x - (tw + extra) / 2.0;
                let y0 = lr.center().y - galley.size().y / 2.0;
                painter.galley(pos2(x0, y0), galley, text_color);
                if let Some(c) = clip {
                    painter.circle_filled(
                        pos2(x0 + tw + 8.0, lr.center().y),
                        3.0,
                        if c { p.danger } else { p.border },
                    );
                }
            }
            // 推子 + 电平条
            let mid_h = 80.0;
            ui.allocate_ui_with_layout(
                egui::vec2(col_w, mid_h),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add_space((col_w - 20.0 - 4.0 - 14.0) / 2.0);
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if mixer_fader(ui, p, value, mid_h) {
                        changed = true;
                    }
                    mixer_meter(ui, p, meter, peak, mid_h);
                },
            );
            // 静音 / 独奏
            let btn_total = if solo.is_some() { 28.0 * 2.0 + 4.0 } else { 28.0 };
            ui.allocate_ui_with_layout(
                egui::vec2(col_w, 18.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add_space((col_w - btn_total) / 2.0);
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let mtip = if *muted { "取消静音" } else { "静音该通道" };
                    if mixer_toggle(ui, p, Some(Icon::Speaker), "", *muted, p.danger, mtip) {
                        *muted = !*muted;
                        changed = true;
                    }
                    if let Some(solo) = solo {
                        let stip = if *solo {
                            "取消独奏"
                        } else {
                            "独奏：仅保留该通道（另一通道自动静音）"
                        };
                        if mixer_toggle(ui, p, None, "S", *solo, p.warning, stip) {
                            *solo = !*solo;
                            changed = true;
                        }
                    }
                },
            );
            // 百分比输入框
            let mut pct = (value.clamp(0.0, 1.0) * 100.0).round() as i32;
            let resp = ui.add_sized(
                egui::vec2(64.0, 18.0),
                egui::DragValue::new(&mut pct)
                    .range(0..=100)
                    .speed(1.0)
                    .suffix("%"),
            );
            if resp.changed() {
                *value = pct.clamp(0, 100) as f32 / 100.0;
                changed = true;
            }
        },
    );
    changed
}

fn fmt_meter_db(v: f32) -> String {
    if v <= 0.0001 {
        "-∞ dB".to_string()
    } else {
        format!("{:.1} dB", 20.0 * v.max(0.0001).log10())
    }
}

/// 顶栏命令面板入口（搜索框样式按钮）
fn command_palette_entry(ui: &mut Ui, p: &Palette, width: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 28.0), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter();
    let bg = if hovered { p.tile_hover } else { p.tile_bg };
    painter.rect_filled(rect, CornerRadius::same(7), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(7),
        Stroke::new(1.0_f32, if hovered { p.accent } else { p.border }),
        StrokeKind::Inside,
    );
    paint_icon(
        painter,
        Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), egui::vec2(13.0, 13.0)),
        Icon::Search,
        p.text_secondary,
    );
    painter.text(
        pos2(rect.left() + 28.0, rect.center().y),
        Align2::LEFT_CENTER,
        "搜索命令…",
        FontId::proportional(12.0),
        p.text_tertiary,
    );
    let badge = Rect::from_min_size(
        pos2(rect.right() - 52.0, rect.center().y - 9.0),
        egui::vec2(46.0, 18.0),
    );
    painter.rect_filled(badge, CornerRadius::same(4), p.pressed);
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        "Ctrl+K",
        FontId::proportional(10.0),
        p.text_secondary,
    );
    resp.on_hover_text(&tr("打开命令面板（Ctrl+K）")).clicked()
}

/// 顶栏输出设备切换器：直接显示当前输出设备名
fn device_selector_button(ui: &mut Ui, p: &Palette, name: &str, active: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(176.0, 28.0), Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let painter = ui.painter();
    let bg = if active {
        p.selection
    } else if pressed {
        p.pressed
    } else if hovered {
        p.tile_hover
    } else {
        p.tile_bg
    };
    painter.rect_filled(rect, CornerRadius::same(7), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(7),
        Stroke::new(1.0_f32, if active { p.accent } else { p.border }),
        StrokeKind::Inside,
    );
    paint_icon(
        painter,
        Rect::from_center_size(pos2(rect.left() + 15.0, rect.center().y), egui::vec2(13.0, 13.0)),
        Icon::Speaker,
        if active { p.accent } else { p.text_secondary },
    );
    let text_clip = Rect::from_min_max(
        pos2(rect.left() + 27.0, rect.top()),
        pos2(rect.right() - 20.0, rect.bottom()),
    );
    let clipped = painter.with_clip_rect(text_clip);
    let galley = clipped.layout_no_wrap(name.to_string(), FontId::proportional(12.0), p.text);
    clipped.galley(
        pos2(rect.left() + 27.0, rect.center().y - galley.size().y / 2.0),
        galley,
        p.text,
    );
    paint_icon(
        painter,
        Rect::from_center_size(pos2(rect.right() - 12.0, rect.center().y), egui::vec2(11.0, 11.0)),
        Icon::ChevronDown,
        p.text_secondary,
    );
    resp.on_hover_text(&tr("音频输出设备与诊断：点击切换输出设备"))
}

/// 底栏手动闪避按钮（激活时高亮；按住左/右 Alt 也会同步高亮）
fn duck_button(ui: &mut Ui, p: &Palette, active: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(58.0, 28.0), Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let painter = ui.painter();
    let bg = if active {
        p.selection
    } else if pressed {
        p.pressed
    } else if hovered {
        p.tile_hover
    } else {
        p.tile_bg
    };
    painter.rect_filled(rect, CornerRadius::same(6), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(
            if active { 1.5_f32 } else { 1.0_f32 },
            if active { p.accent } else { p.border },
        ),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        &tr("闪避"),
        FontId::proportional(12.5),
        if active { p.accent } else { p.text },
    );
    resp
}

fn fmt_mem(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.1} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else {
        format!("{} MB", bytes / (1024 * 1024))
    }
}

impl App for MusicListApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 记录窗口位置、大小与最大化状态（最大化时不覆盖普通位置/大小）
        let (minimized, maximized, inner_rect, outer_rect) = ctx.input(|i| {
            let vp = i.viewport();
            (vp.minimized, vp.maximized, vp.inner_rect, vp.outer_rect)
        });
        let is_maximized = maximized.unwrap_or(false);
        self.window_maximized = is_maximized;
        if !minimized.unwrap_or(false) && !is_maximized {
            if let Some(inner) = inner_rect {
                if inner.width() >= 400.0 && inner.height() >= 300.0 {
                    let outer = outer_rect.unwrap_or(inner);
                    self.window_pos = Some([outer.min.x, outer.min.y]);
                    self.window_size = Some([inner.width(), inner.height()]);
                }
            }
        }

        // 手动闪避快捷键（左 / 右 Alt）：短按切换模式下按一次切换开关，长按模式下按住生效
        let alt_now = ctx.input(|i| i.modifiers.alt);
        if self.data.settings.duck_mode == DuckMode::Toggle && alt_now && !self.duck_held_alt {
            self.manual_duck = !self.manual_duck;
        }
        self.duck_held_alt = alt_now;

        // 项目模式下关闭窗口时给出退出确认
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            if self.mode == AppMode::Project {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                if self.confirm.is_none() {
                    self.open_confirm(
                        "退出确认",
                        "当前处于项目模式，确定要退出 MusicList 吗？正在播放的音乐与音效将停止。",
                        "退出",
                        ConfirmAction::ExitApp,
                    );
                }
            } else {
                self.allow_close = true;
            }
        }

        // 主题变化
        if self.applied_theme != self.data.settings.theme {
            self.p = theme::apply(ctx, self.data.settings.theme);
            self.applied_theme = self.data.settings.theme;
        }
        if self.applied_language != self.data.settings.language {
            if let Err(e) = i18n::reload(&self.data.settings.language) {
                self.show_toast(ToastKind::Error, format!("语言加载失败：{e}"));
            }
            self.applied_language = self.data.settings.language.clone();
        }

        // 快捷键录制优先处理
        let recording = self.handle_hotkey_recording(ctx);
        // 歌词编辑器打开时优先消费打点按键（空格/方向/退格等）
        let lyric_active = if recording {
            false
        } else {
            self.handle_lyric_editor_keys(ctx)
        };
        let quick_active = if recording || lyric_active {
            false
        } else {
            self.handle_quick_index(ctx)
        };
        if !recording && !lyric_active && !quick_active {
            self.handle_shortcuts(ctx);
        }
        self.poll_engine();
        self.push_vmix();
        self.handle_remote_commands();
        self.poll_background();
        // 缺失文件检测：每 5 秒节流刷新（文件可能被移动或磁盘重新连接）
        if self.missing_checked.elapsed() > Duration::from_secs(5) {
            self.refresh_missing();
        }
        self.refresh_sysinfo();
        self.handle_dropped_files(ctx);
        self.handle_wave_editor_keys(ctx);

        let p = self.p;

        egui::TopBottomPanel::top("topbar")
            .exact_height(44.0)
            .frame(Frame::new().fill(p.window_bg))
            .show(ctx, |ui| {
                self.ui_topbar(ui);
                let r = ui.max_rect();
                ui.painter()
                    .line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0_f32, p.divider));
            });

        // 歌词条（P3-M9）：仅当前曲目有歌词且开启显示时占位
        let mut lyric_toggle = false;
        let mut lyric_editor_open = false;
        let lyric_view = self.current_lyrics();
        if let Some((lines, state, pos, offset)) = lyric_view {
            let visible = self.data.settings.lyrics_panel_visible;
            let karaoke = self.data.settings.lyrics_karaoke;
            let p = self.p;
            let resp = egui::TopBottomPanel::bottom("lyrics_bar")
                .exact_height(34.0)
                .frame(Frame::new().fill(p.card_bg))
                .show(ctx, |ui| {
                    // 歌词条淡入（P3-M12）
                    let appear = animation::anim_bool(
                        ctx,
                        self.data.settings.animation_enabled,
                        self.data.settings.reduced_motion,
                        "lyrics_bar_show",
                        true,
                        0.2,
                    );
                    ui.set_opacity(animation::alpha_at(appear));
                    lyrics_ui::ui_lyrics_bar(ui, &p, &lines, state, pos, offset, karaoke, visible)
                });
            let (t, e) = resp.inner;
            lyric_toggle = t;
            lyric_editor_open = e;
        }
        if lyric_toggle {
            self.data.settings.lyrics_panel_visible = !self.data.settings.lyrics_panel_visible;
            self.mark_dirty();
        }
        if lyric_editor_open {
            if let Some(id) = self.controller.now.as_ref().map(|n| n.item_id) {
                self.open_lyric_editor(id);
            }
        }

        let bar_h = if self.data.settings.transport_collapsed {
            72.0
        } else {
            176.0
        };
        egui::TopBottomPanel::bottom("bottombar")
            .exact_height(bar_h)
            .frame(Frame::new().fill(p.bar_bg))
            .show(ctx, |ui| {
                self.ui_bottombar(ui);
            });

        // 播放器模式：属性检查器停靠底部（可拖拽高度 / 可折叠）
        if self.mode == AppMode::Player && self.data.settings.props_dock == PropsDock::Bottom {
            if self.data.settings.props_collapsed {
                egui::TopBottomPanel::bottom("props_bottom_player")
                    .exact_height(34.0)
                    .frame(Frame::new().fill(p.content_bg))
                    .show(ctx, |ui| {
                        self.ui_props_collapsed(ui, false);
                        let r = ui.max_rect();
                        ui.painter().line_segment(
                            [r.left_top(), r.right_top()],
                            Stroke::new(1.0_f32, p.divider),
                        );
                    });
            } else {
                let def_h = self.data.settings.props_bottom_height.clamp(160.0, 420.0);
                let resp = egui::TopBottomPanel::bottom("props_bottom_player")
                    .resizable(true)
                    .default_height(def_h)
                    .height_range(160.0..=420.0)
                    .frame(Frame::new().fill(p.content_bg))
                    .show(ctx, |ui| {
                        self.ui_props_panel(ui);
                        let r = ui.max_rect();
                        ui.painter().line_segment(
                            [r.left_top(), r.right_top()],
                            Stroke::new(1.0_f32, p.divider),
                        );
                    });
                let h = resp.response.rect.height();
                if (h - self.data.settings.props_bottom_height).abs() > 0.5 {
                    self.data.settings.props_bottom_height = h.clamp(160.0, 420.0);
                    self.mark_dirty();
                }
            }
        }

        if self.mode != AppMode::Home {
            egui::SidePanel::left("sidebar")
                .exact_width(244.0)
                .resizable(false)
                .show_separator_line(false)
                .frame(Frame::new().fill(p.sidebar_bg))
                .show(ctx, |ui| {
                    self.ui_sidebar(ui);
                    let r = ui.max_rect();
                    ui.painter()
                        .line_segment([r.right_top(), r.right_bottom()], Stroke::new(1.0_f32, p.divider));
                });

            // 右侧面板：项目模式 = 音效板；播放器模式 = 属性检查器（可停靠右侧 / 底部、可拖拽宽度）
            match self.mode {
                AppMode::Project => {
                    egui::SidePanel::right("right_panel")
                        .exact_width(324.0)
                        .resizable(false)
                        .show_separator_line(false)
                        .frame(Frame::new().fill(p.content_bg))
                        .show(ctx, |ui| {
                            self.ui_soundboard_panel(ui);
                            self.ui_project_audio_controls(ui);
                            let r = ui.max_rect();
                            ui.painter().line_segment(
                                [r.left_top(), r.left_bottom()],
                                Stroke::new(1.0_f32, p.divider),
                            );
                        });
                }
                AppMode::Player => {
                    if self.data.settings.props_dock == PropsDock::Right {
                        if self.data.settings.props_collapsed {
                            egui::SidePanel::right("props_right_panel")
                                .exact_width(44.0)
                                .resizable(false)
                                .show_separator_line(false)
                                .frame(Frame::new().fill(p.content_bg))
                                .show(ctx, |ui| {
                                    self.ui_props_collapsed(ui, true);
                                    let r = ui.max_rect();
                                    ui.painter().line_segment(
                                        [r.left_top(), r.left_bottom()],
                                        Stroke::new(1.0_f32, p.divider),
                                    );
                                });
                        } else {
                            let def_w = self.data.settings.props_width.clamp(260.0, 520.0);
                            let resp = egui::SidePanel::right("props_right_panel")
                                .resizable(true)
                                .default_width(def_w)
                                .width_range(260.0..=520.0)
                                .show_separator_line(false)
                                .frame(Frame::new().fill(p.content_bg))
                                .show(ctx, |ui| {
                                    self.ui_props_panel(ui);
                                    let r = ui.max_rect();
                                    ui.painter().line_segment(
                                        [r.left_top(), r.left_bottom()],
                                        Stroke::new(1.0_f32, p.divider),
                                    );
                                });
                            let w = resp.response.rect.width();
                            if (w - self.data.settings.props_width).abs() > 0.5 {
                                self.data.settings.props_width = w.clamp(260.0, 520.0);
                                self.mark_dirty();
                            }
                        }
                    }
                }
                AppMode::Home => {}
            }
        }

        egui::CentralPanel::default()
            .frame(Frame::new().fill(p.content_bg))
            .show(ctx, |ui| match self.mode {
                AppMode::Project => self.ui_project_mode(ui),
                AppMode::Player => self.ui_player_mode(ui),
                AppMode::Home => self.ui_home_mode(ui),
            });

        // 内部拖拽排序 / 跨列表移动
        self.handle_drag_drop(ctx);
        if let Some(e) = &self.engine {
            e.set_manual_duck(self.duck_active());
        }

        if self.show_settings {
            self.ui_settings(ctx);
        }
        if self.show_device_popup {
            self.ui_device_popup(ctx);
        }
        self.ui_dialogs(ctx);
        self.ui_marker_popup(ctx);
        self.ui_group_props(ctx);
        self.ui_recovery(ctx);
        self.ui_missing_dialog(ctx);
        self.ui_lyric_editor_window(ctx);
        if self.show_palette {
            self.ui_command_palette(ctx);
        }
        if self.request_close {
            self.request_close = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.ui_new_project_dialog(ctx);
        self.ui_open_project_dialog(ctx);
        if self.wave_editor.is_some() {
            self.ui_wave_editor(ctx);
        }
        if self.recording.is_some() {
            self.ui_recording_overlay(ctx);
        }
        self.ui_quick_index_overlay(ctx);
        if !self.data.settings.onboarded {
            self.ui_onboarding(ctx);
        }
        self.ui_toast(ctx);

        // 撤销 / 重做：交互结束后结算一次修改
        self.poll_history(ctx);

        // 自动保存（可在设置中关闭）
        if self.data.settings.auto_save
            && self.dirty
            && self.last_dirty.elapsed() > Duration::from_millis(1200)
        {
            self.save_now();
        }

        // 播放中/扫描中/提示显示中持续刷新
        if self.music_status.is_some()
            || self.scan.running
            || !self.sfx_states.is_empty()
            || self.controller.now.is_some()
            || self.quick_index_shift_was_down
            || self.duck_preview_until.is_some()
            || self.wave_editor.is_some()
            || self
                .missing_dialog
                .as_ref()
                .map(|d| d.searching)
                .unwrap_or(false)
        {
            ctx.request_repaint_after(Duration::from_millis(40));
        }

        self.handle_debug_screenshot(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_now();
        // 正常退出：清理会话锁（残留锁表示异常退出，下次启动提示恢复）
        persist::clear_session_lock();
    }
}

/// 在给定根目录中按文件名（不区分大小写）为缺失项查找同名音频文件
fn find_missing_candidates(roots: &[PathBuf], targets: &[(u64, String)]) -> Vec<(u64, PathBuf)> {
    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    for root in roots {
        let mut files = Vec::new();
        scan::collect_audio_files(root, &mut files);
        for f in files {
            if let Some(name) = f.file_name() {
                let lower = name.to_string_lossy().to_lowercase();
                if targets.iter().any(|(_, t)| *t == lower) {
                    candidates.push((lower, f));
                }
            }
        }
    }
    let mut result = Vec::new();
    for (id, target) in targets {
        if target.is_empty() {
            continue;
        }
        if let Some((_, path)) = candidates.iter().find(|(n, _)| n == target) {
            result.push((*id, path.clone()));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_to_digit_maps_all_digits() {
        let pairs = [
            (egui::Key::Num0, '0'), (egui::Key::Num1, '1'), (egui::Key::Num2, '2'),
            (egui::Key::Num3, '3'), (egui::Key::Num4, '4'), (egui::Key::Num5, '5'),
            (egui::Key::Num6, '6'), (egui::Key::Num7, '7'), (egui::Key::Num8, '8'),
            (egui::Key::Num9, '9'),
        ];
        for (k, ch) in pairs {
            assert_eq!(key_to_digit(k), Some(ch));
        }
        // Shift+1 时逻辑键是 '!'，但物理键是 Num1 —— 关键就是不能靠逻辑键
        assert_eq!(key_to_digit(egui::Key::Exclamationmark), None);
        assert_eq!(key_to_digit(egui::Key::A), None);
    }

    #[test]
    fn missing_candidates_match_case_insensitive() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("musiclist-missing-{stamp}"));
        let sub = dir.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let hit = sub.join("Song.WAV");
        std::fs::write(&hit, b"x").unwrap();
        std::fs::write(sub.join("other.mp3"), b"x").unwrap();
        let roots = vec![dir.clone()];
        let targets = vec![
            (7u64, "song.wav".to_string()),
            (8u64, "nope.mp3".to_string()),
        ];
        let res = find_missing_candidates(&roots, &targets);
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].0, 7);
        assert_eq!(res[0].1, hit);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// 生成 ISO 风格当前时间字符串（无需 chrono 依赖）
fn chrono_like_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Howard Hinnant 的 days→civil 算法
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + if m <= 2 { 1 } else { 0 }, m, d)
}
