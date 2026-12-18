pub mod player;
pub mod project;
pub mod props;
pub mod scan;
pub mod settings;
pub mod sidebar;
pub mod table;
pub mod theme;
pub mod widgets;

use crate::audio::decode::is_audio_file;
use crate::audio::engine::{AudioEngine, MusicStatus};
use crate::controller::PlaybackController;
use crate::model::*;
use crate::persist;
use eframe::App;
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Response, RichText, Sense,
    Stroke, StrokeKind, Ui,
};
use scan::{ProbeMsg, ScanMsg, ScanState};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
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
    NewProject,
    RenameProject(u64),
    NewProgram(u64),
    RenameProgram(u64, u64),
    RenameTrack(u64),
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
    // 引擎状态缓存
    pub music_status: Option<MusicStatus>,
    pub sfx_playing: Vec<(u64, f32)>,
    /// 起始段编辑中（拖动结束后触发重新播放）
    pub trim_dirty: bool,
    debug_shot: DebugShot,
}

impl MusicListApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let data = persist::load();
        let p = theme::apply(&cc.egui_ctx, data.settings.theme);
        let mode = data.settings.last_mode;
        let (engine, engine_error) = match AudioEngine::new() {
            Ok(e) => (Some(e), None),
            Err(e) => (None, Some(e)),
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
            music_status: None,
            sfx_playing: Vec::new(),
            trim_dirty: false,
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

    pub fn create_project(&mut self, name: String) {
        let id = self.data.new_id();
        self.data.projects.push(Project::new(id, name));
        self.selected_project = Some(id);
        self.selected_program = None;
        self.selected_item = None;
        self.expanded_projects.insert(id);
        self.mark_dirty();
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

    pub fn add_paths_to_playlist(&mut self, paths: Vec<PathBuf>) -> usize {
        let (Some(pid), Some(gid)) = (self.selected_project, self.selected_program) else {
            return 0;
        };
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
            let id = self.data.new_id();
            let item = TrackItem::new(id, path.clone());
            new_items.push((item, path));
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
            DialogAction::NewProject => self.create_project(value),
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
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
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
                } else {
                    self.add_paths_to_playlist(files);
                }
            }
            AppMode::Player => {
                self.add_paths_to_queue(files);
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() || self.confirm.is_some() {
            return;
        }
        let wants_kb = ctx.wants_keyboard_input();
        let (space, ctrl_o, esc) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Space),
                i.modifiers.ctrl && i.key_pressed(egui::Key::O),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if ctrl_o {
            match self.mode {
                AppMode::Project => self.pick_files(AddTarget::Playlist),
                AppMode::Player => self.pick_files(AddTarget::Queue),
            }
        }
        if space && !wants_kb {
            self.play_or_pause();
        }
        if esc {
            if self.show_settings {
                self.show_settings = false;
            } else {
                self.selected_item = None;
            }
        }
    }

    // ---------- 顶栏 ----------

    fn tab_button(&self, ui: &mut Ui, icon: Icon, label: &str, active: bool) -> Response {
        let p = self.p;
        let font = FontId::proportional(13.0);
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_string(), font.clone(), p.text);
        let w = galley.size().x + 48.0;
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 32.0), Sense::click());
        let painter = ui.painter();
        let bg = if active {
            p.tab_active
        } else if resp.hovered() {
            p.hover
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            painter.rect_filled(rect, CornerRadius::same(8), bg);
        }
        if active {
            painter.rect_stroke(
                rect,
                CornerRadius::same(8),
                Stroke::new(1.0_f32, p.border),
                StrokeKind::Inside,
            );
        }
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 21.0, rect.center().y),
            egui::vec2(16.0, 16.0),
        );
        paint_icon(
            painter,
            icon_rect,
            icon,
            if active { p.accent } else { p.text_secondary },
        );
        painter.text(
            egui::pos2(rect.left() + 35.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            if active { p.text } else { p.text_secondary },
        );
        resp
    }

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
            ui.add_space(16.0);
            for (mode, icon, label) in [
                (AppMode::Project, Icon::Folder, "项目模式"),
                (AppMode::Player, Icon::Music, "播放器模式"),
            ] {
                let active = self.mode == mode;
                let resp = self.tab_button(ui, icon, label, active);
                if resp.clicked() && !active {
                    self.switch_mode(mode);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(8.0);
                if icon_button(ui, Icon::Settings, 30.0, &p, self.show_settings, "设置").clicked() {
                    self.show_settings = !self.show_settings;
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

    fn volume_group(ui: &mut Ui, p: &Palette, icon: Icon, label: &str, value: &mut f32) -> bool {
        // 在 right_to_left 布局中按相反顺序添加，使视觉顺序为：图标 标签 滑块 百分比
        let pct = (value.clamp(0.0, 1.0) * 100.0).round() as i32;
        ui.label(
            RichText::new(format!("{pct:>3}%"))
                .size(12.0)
                .color(p.text_secondary)
                .monospace(),
        );
        let changed = h_slider(ui, value, 0.0, 1.0, 84.0, p, p.accent).changed();
        ui.label(RichText::new(label).size(12.0).color(p.text_secondary));
        let (r, _) = ui.allocate_exact_size(egui::vec2(15.0, 15.0), Sense::hover());
        paint_icon(ui.painter(), r, icon, p.text_secondary);
        ui.add_space(8.0);
        changed
    }

    fn ui_bottombar(&mut self, ui: &mut Ui) {
        let p = self.p;
        let rect = ui.max_rect();
        ui.painter()
            .line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0_f32, p.divider));
        ui.add_space(6.0);

        // 第一行：播放控制 + 当前曲目 + 进度
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            let has_track = self.controller.now.is_some() && self.music_status.is_some();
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
            if play.on_hover_text("播放 / 暂停（空格）").clicked() {
                self.play_or_pause();
            }
            if stop.clicked() {
                self.controller.stop(self.engine.as_ref());
            }
            if next.clicked() {
                self.controller.next(self.engine.as_ref(), &self.data);
            }
            ui.add_space(12.0);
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
                egui::vec2(168.0, 24.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_max_width(168.0);
                    ui.add(
                        egui::Label::new(RichText::new(title).size(13.0).color(title_color))
                            .truncate(),
                    );
                },
            );
            ui.add_space(4.0);
            let (pos, dur) = match &self.music_status {
                Some(s) => (s.pos_sec, s.duration_sec),
                None => (0.0, 0.0),
            };
            let time_w = 104.0;
            let slider_w = (ui.available_width() - time_w - 16.0).max(80.0);
            let mut new_pos = pos;
            let seekable = dur > 0.0 && has_track;
            let resp = ui
                .add_enabled_ui(seekable, |ui| {
                    progress_slider(ui, &mut new_pos, 0.0, dur.max(1.0), slider_w, &p, p.accent)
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

        // 第二行：状态 + 三组音量
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            let has_track = self.controller.now.is_some() && self.music_status.is_some();
            let paused = self.controller.paused;
            let (status, status_color) = if let Some(err) = &self.engine_error {
                (format!("音频引擎不可用：{err}"), p.danger)
            } else if has_track {
                (
                    if paused { "已暂停".to_string() } else { "正在播放".to_string() },
                    p.text_tertiary,
                )
            } else if self.scan.running {
                (format!("正在扫描音乐库… 已发现 {} 首", self.scan.scanned), p.accent)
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
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(12.0);
                let mut sfx = self.data.settings.sfx_volume;
                if Self::volume_group(ui, &p, Icon::Sfx, "音效", &mut sfx) {
                    self.data.settings.sfx_volume = sfx;
                    self.sync_volumes();
                    self.mark_dirty();
                }
                let mut music = self.data.settings.music_volume;
                if Self::volume_group(ui, &p, Icon::Music, "音乐", &mut music) {
                    self.data.settings.music_volume = music;
                    self.sync_volumes();
                    self.mark_dirty();
                }
                let mut master = self.data.settings.master_volume;
                if Self::volume_group(ui, &p, Icon::Speaker, "总音量", &mut master) {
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
}

impl App for MusicListApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 主题变化
        if self.applied_theme != self.data.settings.theme {
            self.p = theme::apply(ctx, self.data.settings.theme);
            self.applied_theme = self.data.settings.theme;
        }

        self.poll_engine();
        self.poll_background();
        self.handle_dropped_files(ctx);
        self.handle_shortcuts(ctx);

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
            .exact_height(88.0)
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

        egui::SidePanel::right("props")
            .exact_width(324.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(p.content_bg))
            .show(ctx, |ui| {
                self.ui_props_panel(ui);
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

        if self.show_settings {
            self.ui_settings(ctx);
        }
        self.ui_dialogs(ctx);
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
        {
            ctx.request_repaint_after(Duration::from_millis(40));
        }

        self.handle_debug_screenshot(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_now();
    }
}
