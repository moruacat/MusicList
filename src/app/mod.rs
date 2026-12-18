pub mod hotkeys;
pub mod player;
pub mod project;
pub mod props;
pub mod scan;
pub mod settings;
pub mod sidebar;
pub mod soundboard;
pub mod table;
pub mod theme;
pub mod waveform_ui;
pub mod widgets;

use crate::audio::decode::is_audio_file;
use crate::audio::engine::{AudioEngine, MusicStatus};
use crate::controller::PlaybackController;
use crate::model::*;
use crate::persist;
use eframe::App;
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, Ui,
};
use scan::{ProbeMsg, ScanMsg, ScanState};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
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

#[derive(Clone, Debug, PartialEq)]
pub enum DropTarget {
    Playlist { project_id: u64, program_id: u64, index: usize },
    Soundboard { project_id: u64, program_id: u64, index: usize },
    Queue { index: usize },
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
    pub show_settings: bool,
    // 项目模式选择
    pub selected_project: Option<u64>,
    pub selected_program: Option<u64>,
    pub selected_item: Option<u64>,
    pub expanded_projects: HashSet<u64>,
    // 播放器模式选择
    pub selected_folder: Option<String>,
    pub search: String,
    pub library_selected: Option<String>,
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
    // 引擎状态缓存
    pub music_status: Option<MusicStatus>,
    pub sfx_playing: Vec<(u64, f32)>,
    /// 起始段编辑中（拖动结束后触发重新播放）
    pub trim_dirty: bool,
    // 音频设备
    pub audio_devices: Vec<String>,
    pub show_device_popup: bool,
    // 音效板分页
    pub sb_page: usize,
    sb_scroll_acc: f32,
    // 快捷键录制
    pub recording: Option<HotkeyTarget>,
    // 精确区段选取器
    pub wave_editor: Option<waveform_ui::WaveEditor>,
    // 拖拽
    pub drag: Option<DragState>,
    pub drag_hover: Option<DropTarget>,
    pub playlist_rect: Rect,
    pub playlist_rows: Vec<(u64, Rect)>,
    pub soundboard_rect: Rect,
    pub soundboard_btns: Vec<(u64, Rect)>,
    pub queue_rect: Rect,
    pub queue_rows: Vec<(u64, Rect)>,
    // 系统占用
    sys: System,
    sys_pid: Pid,
    sys_last: Instant,
    pub cpu_usage: f32,
    pub mem_bytes: u64,
    debug_shot: DebugShot,
}

impl MusicListApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut data = persist::load();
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
        let audio_devices = AudioEngine::list_devices();
        let mut sys = System::new();
        let sys_pid = Pid::from_u32(std::process::id());
        sys.refresh_process(sys_pid);
        let mem_bytes = sys.process(sys_pid).map(|p| p.memory()).unwrap_or(0);
        let mut app = Self {
            data,
            mode,
            engine,
            engine_error,
            controller: PlaybackController::new(),
            p,
            applied_theme,
            show_settings: false,
            selected_project,
            selected_program,
            selected_item: None,
            expanded_projects,
            selected_folder: None,
            search: String::new(),
            library_selected: None,
            scan: ScanState::new(),
            probe_tx,
            probe_rx,
            dirty: false,
            last_dirty: Instant::now(),
            toast: None,
            dialog: None,
            confirm: None,
            new_project: None,
            music_status: None,
            sfx_playing: Vec::new(),
            trim_dirty: false,
            audio_devices,
            show_device_popup: false,
            sb_page: 0,
            sb_scroll_acc: 0.0,
            recording: None,
            wave_editor: None,
            drag: None,
            drag_hover: None,
            playlist_rect: Rect::NOTHING,
            playlist_rows: Vec::new(),
            soundboard_rect: Rect::NOTHING,
            soundboard_btns: Vec::new(),
            queue_rect: Rect::NOTHING,
            queue_rows: Vec::new(),
            sys,
            sys_pid,
            sys_last: Instant::now(),
            cpu_usage: 0.0,
            mem_bytes,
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
        app
    }

    /// 自动化测试/截图辅助：通过环境变量指定启动状态（普通使用不会触发）
    fn apply_debug_env(&mut self) {
        if let Ok(m) = std::env::var("MUSICLIST_START_MODE") {
            if m.eq_ignore_ascii_case("player") {
                self.mode = AppMode::Player;
            } else if m.eq_ignore_ascii_case("project") {
                self.mode = AppMode::Project;
            }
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
                    self.selected_item = Some(id);
                }
            }
        }
        if let Ok(id) = std::env::var("MUSICLIST_SELECT_LIBRARY") {
            if !id.is_empty() {
                self.library_selected = Some(id);
                self.selected_item = None;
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
        if let Ok(v) = std::env::var("MUSICLIST_SB_PAGE") {
            if let Ok(page) = v.parse::<usize>() {
                self.sb_page = page;
            }
        }
        if let Ok(id) = std::env::var("MUSICLIST_OPEN_WAVE") {
            if let Ok(id) = id.parse::<u64>() {
                self.open_wave_editor(id);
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
    }

    pub fn show_toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        self.toast = Some(Toast {
            kind,
            text: text.into(),
            until: Instant::now() + Duration::from_secs(3),
        });
    }

    pub fn save_now(&mut self) {
        self.data.settings.last_mode = self.mode;
        self.data.settings.last_project_id = self.selected_project;
        self.data.settings.last_program_id = self.selected_program;
        if let Err(e) = persist::save(&self.data) {
            self.show_toast(ToastKind::Error, format!("保存失败：{e}"));
        }
        self.dirty = false;
    }

    pub fn sync_volumes(&self) {
        if let Some(e) = &self.engine {
            e.set_master_volume(self.data.settings.master_volume);
            e.set_music_volume(self.data.settings.music_volume);
            e.set_sfx_volume(self.data.settings.sfx_volume);
        }
    }

    pub fn switch_mode(&mut self, mode: AppMode) {
        if self.mode == mode {
            return;
        }
        self.controller.stop(self.engine.as_ref());
        if let Some(e) = &self.engine {
            e.stop_all_sfx();
        }
        self.mode = mode;
        self.data.settings.last_mode = mode;
        self.selected_item = None;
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
        self.selected_item = None;
        self.sb_page = 0;
        self.expanded_projects.insert(id);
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
        self.selected_item = None;
        self.sb_page = 0;
        self.expanded_projects.insert(project_id);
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
        if self.selected_project == Some(pid) {
            return;
        }
        self.selected_project = Some(pid);
        self.expanded_projects.insert(pid);
        self.selected_program = self
            .data
            .project(pid)
            .and_then(|p| p.programs.first().map(|g| g.id));
        self.selected_item = None;
        self.sb_page = 0;
        self.stop_if_not_in_program();
        self.mark_dirty();
    }

    pub fn select_program(&mut self, pid: u64, gid: u64) {
        if self.selected_project == Some(pid) && self.selected_program == Some(gid) {
            return;
        }
        self.selected_project = Some(pid);
        self.selected_program = Some(gid);
        self.selected_item = None;
        self.sb_page = 0;
        self.expanded_projects.insert(pid);
        self.stop_if_not_in_program();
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
            self.selected_item = None;
            if let Some(pid) = self.selected_project {
                self.expanded_projects.insert(pid);
            }
        }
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
            self.selected_item = None;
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
            for (item, path) in new_items {
                scan::spawn_probe(item.id, path, self.probe_tx.clone());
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
                        self.show_toast(ToastKind::Info, "请先创建项目和节目");
                        return;
                    }
                    self.add_paths_to_playlist(files);
                }
                AddTarget::Soundboard => {
                    if self.current_program().is_none() {
                        self.show_toast(ToastKind::Info, "请先创建项目和节目");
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
                self.show_toast(ToastKind::Info, "该文件夹中没有找到支持的音频文件");
                return;
            }
            match target {
                AddTarget::Playlist => {
                    if self.current_program().is_none() {
                        self.show_toast(ToastKind::Info, "请先创建项目和节目");
                        return;
                    }
                    self.add_paths_to_playlist(files);
                }
                AddTarget::Soundboard => {
                    if self.current_program().is_none() {
                        self.show_toast(ToastKind::Info, "请先创建项目和节目");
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
            self.show_toast(ToastKind::Info, "正在扫描中，请稍候…");
            return;
        }
        let Some(dir) = rfd::FileDialog::new().pick_folder() else { return };
        let folder = dir.to_string_lossy().to_string();
        if self.data.player.folders.iter().any(|f| f == &folder) {
            self.show_toast(ToastKind::Info, "该文件夹已在音乐库中");
            return;
        }
        self.data.player.folders.push(folder.clone());
        self.mark_dirty();
        self.start_scan(vec![folder], false);
    }

    pub fn start_scan(&mut self, folders: Vec<String>, clear_existing: bool) {
        if self.scan.running {
            self.show_toast(ToastKind::Info, "正在扫描中，请稍候…");
            return;
        }
        if folders.is_empty() {
            self.show_toast(ToastKind::Info, "音乐库还没有文件夹");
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
        scan::spawn_scan(folders, tx);
    }

    pub fn rescan_all(&mut self) {
        let folders = self.data.player.folders.clone();
        self.start_scan(folders, true);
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
        }
    }

    pub fn toggle_sfx_item(&mut self, id: u64) {
        let Some(engine) = &self.engine else {
            self.show_toast(ToastKind::Error, "音频引擎不可用");
            return;
        };
        let Some(item) = self.data.find_track(id).cloned() else { return };
        if let Err(e) = engine.toggle_sfx(&item) {
            self.show_toast(ToastKind::Error, e);
        }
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
                    self.toggle_sfx_item(id);
                    return;
                }
            }
        }
        if let Some(idx) = self.data.player.queue.iter().position(|t| t.id == id) {
            self.controller
                .play_player(self.engine.as_ref(), &self.data, idx);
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
                    prog.groups.push(MusicGroup {
                        id: new_gid,
                        name: value,
                        auto_next: true,
                    });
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
                if self
                    .selected_item
                    .map(|id| self.data.find_track(id).is_none())
                    .unwrap_or(false)
                {
                    self.selected_item = None;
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
                self.selected_item = None;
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
        }
    }

    // ---------- 每帧轮询 ----------

    fn poll_engine(&mut self) {
        if let Some(engine) = &self.engine {
            self.controller.poll(Some(engine), &self.data);
            self.music_status = engine.music_status();
            self.sfx_playing = engine.sfx_playing();
        } else {
            self.music_status = None;
            self.sfx_playing.clear();
        }
        if let Some(err) = self.controller.last_error.take() {
            self.show_toast(ToastKind::Error, err);
        }
    }

    fn poll_background(&mut self) {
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
                    if !self.data.player.library.iter().any(|e| e.path == entry.path) {
                        self.data.player.library.push(entry);
                        self.scan.scanned += 1;
                    }
                }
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
                }
            }
            self.mark_dirty();
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let (dropped, pointer) = ctx.input(|i| {
            (
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect::<Vec<_>>(),
                i.pointer.latest_pos(),
            )
        });
        if dropped.is_empty() {
            return;
        }
        let mut files = Vec::new();
        for path in dropped {
            if path.is_dir() {
                scan::collect_audio_files(&path, &mut files);
            } else if is_audio_file(&path) {
                files.push(path);
            }
        }
        if files.is_empty() {
            self.show_toast(ToastKind::Info, "未发现支持的音频文件");
            return;
        }
        match self.mode {
            AppMode::Project => {
                if self.current_program().is_none() {
                    self.show_toast(ToastKind::Info, "请先创建项目和节目，再拖入音频文件");
                    return;
                }
                // 根据释放位置判断：落在音效板区域 → 音效；落在播放列表区域 → 音乐
                let pos = pointer.unwrap_or(egui::Pos2::ZERO);
                let into_soundboard = self.soundboard_rect.contains(pos);
                let into_playlist = self.playlist_rect.contains(pos);
                if into_soundboard && !into_playlist {
                    self.add_paths_to_soundboard(files);
                } else if into_playlist && !into_soundboard {
                    self.add_paths_to_playlist(files);
                } else {
                    self.add_paths_to_playlist(files);
                }
            }
            AppMode::Player => {
                self.add_paths_to_queue(files);
            }
        }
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
        }
        self.mark_dirty();
    }

    /// 音效板翻页（delta = -1 上一页 / +1 下一页）
    pub fn sfx_page(&mut self, delta: i32) {
        let Some(program) = self.current_program() else {
            return;
        };
        let pages = ((program.soundboard.len() + soundboard::SB_PER_PAGE - 1)
            / soundboard::SB_PER_PAGE)
            .max(1);
        let cur = self.sb_page as i32;
        let next = (cur + delta).clamp(0, pages as i32 - 1);
        self.sb_page = next as usize;
    }

    /// 数字键 1-9（含小键盘）触发当前页对应音效
    fn handle_sfx_number_keys(&mut self, ctx: &egui::Context) {
        let Some(program) = self.current_program() else {
            return;
        };
        let start = self.sb_page * soundboard::SB_PER_PAGE;
        let ids: Vec<u64> = program
            .soundboard
            .iter()
            .skip(start)
            .take(soundboard::SB_PER_PAGE)
            .map(|t| t.id)
            .collect();
        if ids.is_empty() {
            return;
        }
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
        let pressed: Option<usize> = ctx.input(|i| {
            if i.modifiers.ctrl || i.modifiers.alt {
                return None;
            }
            keys.iter().position(|k| i.key_pressed(*k))
        });
        if let Some(slot) = pressed {
            if let Some(&id) = ids.get(slot) {
                self.selected_item = Some(id);
                self.toggle_sfx_item(id);
            }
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

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.recording.is_some()
            || self.dialog.is_some()
            || self.confirm.is_some()
            || self.new_project.is_some()
            || self.wave_editor.is_some()
        {
            return;
        }
        let wants_kb = ctx.wants_keyboard_input();
        let hk = self.data.settings.hotkeys.clone();
        if hotkeys::is_pressed(ctx, &hk.add_files) {
            match self.mode {
                AppMode::Project => self.pick_files(AddTarget::Playlist),
                AppMode::Player => self.pick_files(AddTarget::Queue),
            }
        }
        if !wants_kb {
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
            // 节目快捷键优先
            let mut program_matched = false;
            if let Some((pid, gid)) = self.match_program_hotkey(ctx) {
                self.select_program(pid, gid);
                program_matched = true;
            }
            if !program_matched && self.mode == AppMode::Project {
                if hotkeys::is_pressed(ctx, &hk.sfx_page_prev) {
                    self.sfx_page(-1);
                }
                if hotkeys::is_pressed(ctx, &hk.sfx_page_next) {
                    self.sfx_page(1);
                }
                if self.data.settings.sfx_keys_enabled {
                    self.handle_sfx_number_keys(ctx);
                }
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.show_settings {
                self.show_settings = false;
            } else if self.show_device_popup {
                self.show_device_popup = false;
            } else {
                self.selected_item = None;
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
            // 模式切换：下拉式
            let mut new_mode: Option<AppMode> = None;
            egui::ComboBox::from_id_salt("mode_select")
                .width(126.0)
                .selected_text(
                    RichText::new(match self.mode {
                        AppMode::Project => "项目模式",
                        AppMode::Player => "播放器模式",
                    })
                    .size(13.5)
                    .color(p.text),
                )
                .show_ui(ui, |ui| {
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
                });
            if let Some(m) = new_mode {
                self.switch_mode(m);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(8.0);
                if icon_button(ui, Icon::Settings, 30.0, &p, self.show_settings, "设置").clicked() {
                    self.show_settings = !self.show_settings;
                }
                if icon_button(
                    ui,
                    Icon::Speaker,
                    30.0,
                    &p,
                    self.show_device_popup,
                    "音频输出设备",
                )
                .clicked()
                {
                    self.show_device_popup = !self.show_device_popup;
                    if self.show_device_popup {
                        self.audio_devices = AudioEngine::list_devices();
                    }
                }
                let dark = self.data.settings.theme == ThemeMode::Dark;
                let theme_label = if dark { "深色" } else { "浅色" };
                if btn_small(ui, theme_label, &p)
                    .on_hover_text("切换浅色 / 深色主题")
                    .clicked()
                {
                    self.data.settings.theme = if dark {
                        ThemeMode::Light
                    } else {
                        ThemeMode::Dark
                    };
                    self.mark_dirty();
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

    /// 一组音量：图标 + 标签 + 固定宽度滑块 + 可直接输入数字的固定宽度百分比
    fn volume_group_vertical(
        ui: &mut Ui,
        p: &Palette,
        icon: Icon,
        label: &str,
        value: &mut f32,
    ) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.spacing_mut().interact_size.y = 18.0;
            let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), Sense::hover());
            paint_icon(ui.painter(), r, icon, p.text_secondary);
            ui.add_sized(
                egui::vec2(34.0, 18.0),
                egui::Label::new(RichText::new(label).size(11.5).color(p.text_secondary)),
            );
            if h_slider(ui, value, 0.0, 1.0, 92.0, p, p.accent).changed() {
                changed = true;
            }
            let mut pct = (value.clamp(0.0, 1.0) * 100.0).round() as i32;
            let resp = ui.add_sized(
                egui::vec2(48.0, 18.0),
                egui::DragValue::new(&mut pct)
                    .range(0..=100)
                    .speed(1.0)
                    .suffix("%"),
            );
            if resp.changed() {
                *value = pct.clamp(0, 100) as f32 / 100.0;
                changed = true;
            }
        });
        changed
    }

    fn ui_bottombar(&mut self, ui: &mut Ui) {
        let p = self.p;
        let rect = ui.max_rect();
        ui.painter()
            .line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0_f32, p.divider));
        ui.add_space(6.0);
        let avail_w = ui.available_width();
        let vol_w = 214.0;
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            // 左侧：播放控制行 + 状态行
            ui.allocate_ui_with_layout(
                egui::vec2((avail_w - vol_w - 26.0).max(320.0), 70.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.horizontal(|ui| {
                        let has_track =
                            self.controller.now.is_some() && self.music_status.is_some();
                        let paused = self.controller.paused;
                        let prev = icon_button(ui, Icon::Prev, 32.0, &p, false, "上一首");
                        let play = self.primary_play_button(
                            ui,
                            if has_track && !paused { Icon::Pause } else { Icon::Play },
                        );
                        let stop = icon_button(ui, Icon::Stop, 32.0, &p, false, "停止");
                        let next = icon_button(ui, Icon::Next, 32.0, &p, false, "下一首");
                        if prev.clicked() {
                            self.controller.prev(self.engine.as_ref(), &self.data);
                        }
                        if play.on_hover_text("播放 / 暂停").clicked() {
                            self.play_or_pause();
                        }
                        if stop.clicked() {
                            self.controller.stop(self.engine.as_ref());
                        }
                        if next.clicked() {
                            self.controller.next(self.engine.as_ref(), &self.data);
                        }
                        ui.add_space(8.0);
                        let title = self
                            .controller
                            .now
                            .as_ref()
                            .map(|n| n.title.clone())
                            .unwrap_or_else(|| "未在播放".to_string());
                        let title_color = if self.controller.now.is_some() {
                            p.text
                        } else {
                            p.text_tertiary
                        };
                        ui.allocate_ui_with_layout(
                            egui::vec2(150.0, 24.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.set_max_width(150.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(title).size(13.0).color(title_color),
                                    )
                                    .truncate(),
                                );
                            },
                        );
                        ui.add_space(2.0);
                        let (pos, dur) = match &self.music_status {
                            Some(s) => (s.pos_sec, s.duration_sec),
                            None => (0.0, 0.0),
                        };
                        let time_w = 102.0;
                        let slider_w = (ui.available_width() - time_w - 10.0).max(80.0);
                        let mut new_pos = pos;
                        let seekable = dur > 0.0 && has_track;
                        let resp = ui
                            .add_enabled_ui(seekable, |ui| {
                                progress_slider(
                                    ui,
                                    &mut new_pos,
                                    0.0,
                                    dur.max(1.0),
                                    slider_w,
                                    &p,
                                    p.accent,
                                )
                            })
                            .inner;
                        if resp.changed() && seekable {
                            self.controller.seek(self.engine.as_ref(), new_pos);
                        }
                        let time_text = if has_track && dur > 0.0 {
                            format!("{} / {}", fmt_time(pos), fmt_time(dur))
                        } else if has_track {
                            format!("{} / --:--", fmt_time(pos))
                        } else {
                            "0:00 / 0:00".to_string()
                        };
                        ui.label(
                            RichText::new(time_text)
                                .size(12.0)
                                .color(p.text_secondary)
                                .monospace(),
                        );
                    });
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        let has_track =
                            self.controller.now.is_some() && self.music_status.is_some();
                        let paused = self.controller.paused;
                        let (status, status_color) = if let Some(err) = &self.engine_error {
                            (format!("音频引擎不可用：{err}"), p.danger)
                        } else if has_track {
                            (
                                if paused {
                                    "已暂停".to_string()
                                } else {
                                    "正在播放".to_string()
                                },
                                p.text_tertiary,
                            )
                        } else if self.scan.running {
                            (
                                format!("正在扫描音乐库… 已发现 {} 首", self.scan.scanned),
                                p.accent,
                            )
                        } else {
                            ("就绪".to_string(), p.text_tertiary)
                        };
                        ui.label(RichText::new(status).size(11.5).color(status_color));
                        if let Some(e) = &self.engine {
                            ui.label(
                                RichText::new(format!("· {} · {} Hz", e.device_name, e.sample_rate))
                                    .size(11.5)
                                    .color(p.text_tertiary),
                            );
                        }
                        ui.label(
                            RichText::new(format!(
                                "· CPU {:.1}% · 内存 {}",
                                self.cpu_usage,
                                fmt_mem(self.mem_bytes)
                            ))
                            .size(11.5)
                            .color(p.text_tertiary),
                        );
                    });
                },
            );
            // 右侧：三组音量竖向排列
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                let mut sfx = self.data.settings.sfx_volume;
                if Self::volume_group_vertical(ui, &p, Icon::Sfx, "音效", &mut sfx) {
                    self.data.settings.sfx_volume = sfx;
                    self.sync_volumes();
                    self.mark_dirty();
                }
                let mut music = self.data.settings.music_volume;
                if Self::volume_group_vertical(ui, &p, Icon::Music, "音乐", &mut music) {
                    self.data.settings.music_volume = music;
                    self.sync_volumes();
                    self.mark_dirty();
                }
                let mut master = self.data.settings.master_volume;
                if Self::volume_group_vertical(ui, &p, Icon::Speaker, "总音量", &mut master) {
                    self.data.settings.master_volume = master;
                    self.sync_volumes();
                    self.mark_dirty();
                }
            });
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
                            .hint_text("输入名称"),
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
                        if btn_primary(ui, "确定", &p).clicked() {
                            submit = true;
                        }
                        if btn(ui, "取消", &p).clicked() {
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
                        if btn(ui, "取消", &p).clicked() {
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
        egui::Area::new(egui::Id::new("musiclist-toast"))
            .anchor(Align2::RIGHT_TOP, [-16.0, 56.0])
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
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
        self.controller.stop(self.engine.as_ref());
        if let Some(e) = &self.engine {
            e.stop_all_sfx();
        }
        match AudioEngine::new(device.as_deref()) {
            Ok(engine) => {
                engine.set_master_volume(self.data.settings.master_volume);
                engine.set_music_volume(self.data.settings.music_volume);
                engine.set_sfx_volume(self.data.settings.sfx_volume);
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
        let current = self.data.settings.audio_device.clone();
        let active_name = self.engine.as_ref().map(|e| e.device_name.clone());
        egui::Window::new("音频输出设备")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(330.0)
            .anchor(Align2::RIGHT_TOP, [-16.0, 52.0])
            .show(ctx, |ui| {
                ui.set_width(300.0);
                ui.label(
                    RichText::new("选择音频输出设备（切换后当前播放会停止）")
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
                        RichText::new("未枚举到输出设备").size(12.0).color(p.text_tertiary),
                    );
                }
                ui.add_space(6.0);
                hline(ui, &p);
                ui.add_space(4.0);
                if let Some(e) = &self.engine {
                    ui.label(
                        RichText::new(format!("当前输出：{} · {} Hz", e.device_name, e.sample_rate))
                            .size(11.5)
                            .color(p.text_secondary),
                    );
                }
                if btn_small(ui, "刷新设备列表", &p).clicked() {
                    self.audio_devices = AudioEngine::list_devices();
                }
            });
        self.show_device_popup = open;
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
        egui::Window::new("新建项目")
            .collapsible(false)
            .resizable(false)
            .default_width(470.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(450.0);
                ui.label(RichText::new("项目名称").size(12.0).color(p.text_secondary));
                ui.add_space(3.0);
                ui.add(
                    egui::TextEdit::singleline(&mut dlg.name)
                        .desired_width(f32::INFINITY)
                        .hint_text("例如：元旦晚会"),
                );
                ui.add_space(10.0);
                ui.label(RichText::new("存储位置（必选）").size(12.0).color(p.text_secondary));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let file_sel = dlg.mode == NewProjectMode::File;
                    if mode_card(
                        ui,
                        &p,
                        "引用模式 · 项目文件",
                        "项目保存为一个文件，音频保持原位置引用",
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
                        "复制模式 · 项目文件夹",
                        "项目保存到文件夹，添加的音频会复制到该文件夹内",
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
                    if !dlg.path.is_empty() && btn_small(ui, "清除", &p).clicked() {
                        dlg.path.clear();
                    }
                });
                ui.add_space(4.0);
                if dlg.path.is_empty() {
                    ui.label(
                        RichText::new("尚未选择存储位置").size(11.5).color(p.warning),
                    );
                } else {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("位置：{}", dlg.path))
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
                    if btn_primary(ui, "创建项目", &p).clicked() {
                        submit = true;
                    }
                    if btn(ui, "取消", &p).clicked() {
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
                        ui.label(
                            RichText::new("请按下要绑定的快捷键…（Esc 取消，Backspace 清除绑定）")
                                .size(13.0)
                                .color(p.accent),
                        );
                    });
            });
    }

    // ---------- 拖拽排序 / 跨列表移动 ----------

    pub fn start_drag_track(&mut self, source: DragSource, item_id: u64) {
        let Some(item) = self.data.find_track(item_id) else {
            return;
        };
        let label = item.title.clone();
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
            if self.soundboard_rect.contains(pos) {
                let local = grid_insert_index(&self.soundboard_btns, pos);
                let total = self
                    .data
                    .program(pid, gid)
                    .map(|g| g.soundboard.len())
                    .unwrap_or(0);
                let index = (self.sb_page * soundboard::SB_PER_PAGE + local).min(total);
                return Some(DropTarget::Soundboard {
                    project_id: pid,
                    program_id: gid,
                    index,
                });
            }
            if self.playlist_rect.contains(pos) {
                let index = list_insert_index(&self.playlist_rows, pos);
                return Some(DropTarget::Playlist {
                    project_id: pid,
                    program_id: gid,
                    index,
                });
            }
            None
        } else if self.queue_rect.contains(pos) {
            let index = list_insert_index(&self.queue_rows, pos);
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
                let mut idx = index.min(prog.playlist.len());
                if let Some(old) = old_idx {
                    if old < idx {
                        idx -= 1;
                    }
                }
                // 根据插入位置的相邻曲目判断组归属：拖入组内 → 加入该组；拖到组外 → 移出组
                let prev_group = if idx > 0 {
                    prog.playlist.get(idx - 1).and_then(|t| t.group_id)
                } else {
                    None
                };
                let next_group = prog.playlist.get(idx).and_then(|t| t.group_id);
                let new_group = match (prev_group, next_group) {
                    (Some(a), Some(b)) if a == b => Some(a),
                    (Some(_), None) => None,
                    (None, Some(b)) => Some(b),
                    (Some(_), Some(b)) => Some(b),
                    (None, None) => None,
                };
                item.group_id = new_group;
                prog.playlist.insert(idx, item);
                self.selected_item = Some(id);
                self.mark_dirty();
                self.sync_playback_index();
            }
            DropTarget::Soundboard {
                project_id,
                program_id,
                index,
            } => {
                let same = matches!(
                    &drag.source,
                    DragSource::Soundboard { project_id: p, program_id: g }
                        if *p == project_id && *g == program_id
                );
                let old_idx = if same {
                    let Some(prog) = self.data.program_mut(project_id, program_id) else {
                        return;
                    };
                    let Some(pos) = prog.soundboard.iter().position(|t| t.id == id) else {
                        return;
                    };
                    prog.soundboard.remove(pos);
                    Some(pos)
                } else {
                    self.remove_track_by_id(id);
                    self.stop_if_moved_playing(id);
                    None
                };
                let Some(prog) = self.data.program_mut(project_id, program_id) else {
                    return;
                };
                let mut idx = index.min(prog.soundboard.len());
                if let Some(old) = old_idx {
                    if old < idx {
                        idx -= 1;
                    }
                }
                prog.soundboard.insert(idx, item);
                self.selected_item = Some(id);
                self.mark_dirty();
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
                let mut idx = index.min(self.data.player.queue.len());
                if let Some(old) = old_idx {
                    if old < idx {
                        idx -= 1;
                    }
                }
                self.data.player.queue.insert(idx, item);
                self.selected_item = Some(id);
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
            DropTarget::Playlist { index, .. } => {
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
            DropTarget::Soundboard { index, .. } => {
                let rows = &self.soundboard_btns;
                if rows.is_empty() {
                    return;
                }
                let local = index.saturating_sub(self.sb_page * soundboard::SB_PER_PAGE);
                if local < rows.len() {
                    let r = rows[local].1;
                    painter.rect_filled(
                        Rect::from_min_max(
                            egui::pos2(r.left() - 3.0, r.top()),
                            egui::pos2(r.left() - 1.0, r.bottom()),
                        ),
                        CornerRadius::same(1),
                        p.accent,
                    );
                } else {
                    let r = rows.last().unwrap().1;
                    painter.rect_filled(
                        Rect::from_min_max(
                            egui::pos2(r.right() + 1.0, r.top()),
                            egui::pos2(r.right() + 3.0, r.bottom()),
                        ),
                        CornerRadius::same(1),
                        p.accent,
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

    fn handle_drag_drop(&mut self, ctx: &egui::Context) {
        let Some(drag) = self.drag.clone() else {
            self.drag_hover = None;
            return;
        };
        let (pointer, released, down) = ctx.input(|i| {
            (
                i.pointer
                    .interact_pos()
                    .or(i.pointer.latest_pos()),
                i.pointer.any_released(),
                i.pointer.primary_down(),
            )
        });
        if let Some(pos) = pointer {
            self.drag_hover = self.resolve_drop_target(pos);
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
            let g = painter.layout_no_wrap(
                drag.label.clone(),
                FontId::proportional(12.5),
                p.text,
            );
            let rect = Rect::from_min_size(
                egui::pos2(pos.x + 14.0, pos.y + 10.0),
                g.size() + egui::vec2(16.0, 8.0),
            );
            painter.rect_filled(rect, CornerRadius::same(6), p.card_bg);
            painter.rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(1.0_f32, p.accent),
                StrokeKind::Inside,
            );
            painter.galley(rect.min + egui::vec2(8.0, 4.0), g, p.text);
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

fn list_insert_index(rows: &[(u64, Rect)], pos: egui::Pos2) -> usize {
    for (i, (_id, rect)) in rows.iter().enumerate() {
        if pos.y < rect.center().y {
            return i;
        }
    }
    rows.len()
}

fn grid_insert_index(btns: &[(u64, Rect)], pos: egui::Pos2) -> usize {
    if btns.is_empty() {
        return 0;
    }
    let mut best: Option<(usize, f32)> = None;
    for (i, (_id, rect)) in btns.iter().enumerate() {
        let cy_dist = (pos.y - rect.center().y).abs();
        let x_edge = if pos.x < rect.center().x {
            rect.left()
        } else {
            rect.right()
        };
        let dist = cy_dist + (pos.x - x_edge).abs() * 0.2;
        if best.map(|(_, d)| dist < d).unwrap_or(true) {
            best = Some((i, dist));
        }
    }
    let (i, _) = best.unwrap();
    let rect = btns[i].1;
    if pos.x > rect.center().x || pos.y > rect.center().y {
        (i + 1).min(btns.len())
    } else {
        i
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

fn mode_card(ui: &mut Ui, p: &Palette, title: &str, desc: &str, selected: bool) -> bool {
    let w = ((ui.available_width() - 8.0) / 2.0).max(120.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 64.0), Sense::click());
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
    let cy = rect.top() + 16.0;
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
    painter.text(
        egui::pos2(rect.left() + 28.0, cy),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(12.5),
        if selected { p.text } else { p.text_secondary },
    );
    let desc_rect = Rect::from_min_max(
        egui::pos2(rect.left() + 10.0, rect.top() + 29.0),
        egui::pos2(rect.right() - 8.0, rect.bottom() - 3.0),
    );
    let clipped = painter.with_clip_rect(desc_rect);
    let g = clipped.layout(
        desc.to_string(),
        FontId::proportional(11.0),
        p.text_tertiary,
        w - 18.0,
    );
    clipped.galley(desc_rect.left_top(), g, p.text_tertiary);
    resp.clicked()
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
        // 主题变化
        if self.applied_theme != self.data.settings.theme {
            self.p = theme::apply(ctx, self.data.settings.theme);
            self.applied_theme = self.data.settings.theme;
        }

        // 快捷键录制优先处理
        let recording = self.handle_hotkey_recording(ctx);
        if !recording {
            self.handle_shortcuts(ctx);
        }
        self.poll_engine();
        self.poll_background();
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

        egui::TopBottomPanel::bottom("bottombar")
            .exact_height(112.0)
            .frame(Frame::new().fill(p.bar_bg))
            .show(ctx, |ui| {
                self.ui_bottombar(ui);
            });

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

        // 右侧面板：项目模式 = 音效板，播放器模式 = 属性
        egui::SidePanel::right("right_panel")
            .exact_width(324.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(p.content_bg))
            .show(ctx, |ui| {
                match self.mode {
                    AppMode::Project => self.ui_soundboard_panel(ui),
                    AppMode::Player => self.ui_props_panel(ui),
                }
                let r = ui.max_rect();
                ui.painter()
                    .line_segment([r.left_top(), r.left_bottom()], Stroke::new(1.0_f32, p.divider));
            });

        egui::CentralPanel::default()
            .frame(Frame::new().fill(p.content_bg))
            .show(ctx, |ui| match self.mode {
                AppMode::Project => self.ui_project_mode(ui),
                AppMode::Player => self.ui_player_mode(ui),
            });

        // 内部拖拽排序 / 跨列表移动
        self.handle_drag_drop(ctx);

        if self.show_settings {
            self.ui_settings(ctx);
        }
        if self.show_device_popup {
            self.ui_device_popup(ctx);
        }
        self.ui_dialogs(ctx);
        self.ui_new_project_dialog(ctx);
        if self.wave_editor.is_some() {
            self.ui_wave_editor(ctx);
        }
        if self.recording.is_some() {
            self.ui_recording_overlay(ctx);
        }
        self.ui_toast(ctx);

        // 自动保存
        if self.dirty && self.last_dirty.elapsed() > Duration::from_millis(1200) {
            self.save_now();
        }

        // 播放中/扫描中/提示显示中持续刷新
        if self.music_status.is_some()
            || self.scan.running
            || !self.sfx_playing.is_empty()
            || self.controller.now.is_some()
            || self.wave_editor.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(40));
        }

        self.handle_debug_screenshot(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_now();
    }
}
