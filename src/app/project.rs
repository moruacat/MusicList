//! 项目模式主区域：播放列表 + 音效板

use crate::app::table::{inline_empty, track_row, track_table_header, RowAction};
use crate::app::theme::Palette;
use crate::app::widgets::*;
use crate::app::{AddTarget, ConfirmAction, DialogAction, MusicListApp, ToastKind};
use crate::controller::PlaySource;
use crate::model::TrackItem;
use egui::{
    pos2, vec2, Align, Align2, CornerRadius, FontId, Frame, Layout, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, Ui,
};

enum ListHeadAction {
    Clear,
    RemoveSelected,
    MoveSelected(i32),
}

enum SbAction {
    AddFiles,
    AddFolder,
    StopAll,
    Toggle(u64),
    Select(u64),
    Rename(u64),
    Delete(u64),
}

fn soundboard_button(
    ui: &mut Ui,
    p: &Palette,
    item: &TrackItem,
    progress: Option<f32>,
    selected: bool,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(136.0, 58.0), Sense::click());
    let playing = progress.is_some();
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let painter = ui.painter();
    let radius = CornerRadius::same(8);
    let bg = if playing {
        p.selection
    } else if pressed {
        p.pressed
    } else if hovered {
        p.tile_hover
    } else {
        p.tile_bg
    };
    painter.rect_filled(rect, radius, bg);
    let border = if playing || selected {
        p.accent
    } else {
        p.border
    };
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(if playing || selected { 1.5_f32 } else { 1.0_f32 }, border),
        StrokeKind::Inside,
    );
    let icon_color = if playing { p.accent } else { p.text_secondary };
    paint_icon(
        painter,
        Rect::from_min_size(pos2(rect.left() + 10.0, rect.top() + 10.0), vec2(14.0, 14.0)),
        Icon::Sfx,
        icon_color,
    );
    let text_rect = Rect::from_min_max(
        pos2(rect.left() + 29.0, rect.top() + 6.0),
        pos2(rect.right() - 8.0, rect.bottom() - 8.0),
    );
    let title_color = if playing { p.accent } else { p.text };
    let clipped = painter.with_clip_rect(text_rect);
    let g = clipped.layout_no_wrap(item.title.clone(), FontId::proportional(12.5), title_color);
    clipped.galley(pos2(text_rect.left(), rect.top() + 10.0), g, title_color);

    if let Some(pr) = progress {
        let bar = Rect::from_min_max(
            pos2(rect.left() + 10.0, rect.bottom() - 8.0),
            pos2(rect.right() - 10.0, rect.bottom() - 5.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), p.pressed);
        let fill = Rect::from_min_max(
            bar.min,
            pos2(bar.left() + bar.width() * pr.clamp(0.0, 1.0), bar.max.y),
        );
        painter.rect_filled(fill, CornerRadius::same(2), p.accent);
    } else {
        let info = if item.loop_track {
            format!("{} · 循环", fmt_db(item.gain_db))
        } else {
            fmt_db(item.gain_db)
        };
        painter.text(
            pos2(rect.left() + 10.0, rect.bottom() - 16.0),
            Align2::LEFT_CENTER,
            info,
            FontId::proportional(10.5),
            p.text_tertiary,
        );
    }
    resp
}

impl MusicListApp {
    pub fn ui_project_mode(&mut self, ui: &mut Ui) {
        let p = self.p;
        let Some(project) = self.current_project().cloned() else {
            ui.vertical_centered(|ui| {
                empty_state(
                    ui,
                    Icon::Folder,
                    "还没有项目",
                    "在左侧新建项目，然后为每个项目创建节目并编排播放列表",
                    &p,
                );
                if btn_primary(ui, "＋ 新建项目", &p).clicked() {
                    self.open_input_dialog("新建项目", "输入项目名称", "", DialogAction::NewProject);
                }
            });
            return;
        };
        let Some(program) = self.current_program().cloned() else {
            ui.vertical_centered(|ui| {
                empty_state(
                    ui,
                    Icon::Music,
                    &format!("「{}」还没有节目", project.name),
                    "节目用于组织一场演出 / 一期节目的播放列表与音效板",
                    &p,
                );
                if btn_primary(ui, "＋ 新建节目", &p).clicked() {
                    self.open_input_dialog(
                        "新建节目",
                        "为该项目创建一个新节目",
                        "",
                        DialogAction::NewProgram(project.id),
                    );
                }
            });
            return;
        };
        let pid = project.id;
        let gid = program.id;

        // 工具栏
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.label(RichText::new(&project.name).size(14.0).strong().color(p.text));
            ui.label(RichText::new("›").size(14.0).color(p.text_tertiary));
            ui.label(RichText::new(&program.name).size(14.0).color(p.text_secondary));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(14.0);
                if btn_primary(ui, "＋ 添加曲目", &p).clicked() {
                    self.pick_files(AddTarget::Playlist);
                }
                if btn(ui, "添加文件夹", &p).clicked() {
                    self.pick_folder(AddTarget::Playlist);
                }
                if btn(ui, "＋ 新建节目", &p).clicked() {
                    self.open_input_dialog(
                        "新建节目",
                        "为该项目创建一个新节目",
                        "",
                        DialogAction::NewProgram(pid),
                    );
                }
            });
        });
        ui.add_space(8.0);

        let avail_w = (ui.available_width() - 28.0).max(360.0);
        let avail_h = (ui.available_height() - 12.0).max(200.0);
        let sb_h = 182.0f32.min((avail_h - 150.0).max(118.0));
        let list_h = (avail_h - sb_h - 10.0).max(120.0);

        let now = self.controller.now.clone();
        let paused = self.controller.paused;
        let playing_here = matches!(
            now.as_ref().map(|n| &n.source),
            Some(PlaySource::Project { project_id, program_id, .. }) if *project_id == pid && *program_id == gid
        );
        let playing_item = if playing_here {
            now.as_ref().map(|n| n.item_id)
        } else {
            None
        };

        let mut row_actions: Vec<RowAction> = Vec::new();
        let mut head_actions: Vec<ListHeadAction> = Vec::new();
        let mut select_after_click: Option<u64> = None;

        // 播放列表卡片
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            Frame::new()
                .fill(p.card_bg)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(CornerRadius::same(8))
                .show(ui, |ui| {
                    ui.set_min_size(vec2(avail_w, list_h));
                    ui.set_max_size(vec2(avail_w, list_h));
                    ui.vertical(|ui| {
                    ui.set_width(avail_w);
                    let total_dur: f64 = program.playlist.iter().filter_map(|t| t.clip_len()).sum();
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        ui.label(RichText::new("播放列表").size(14.0).strong().color(p.text));
                        ui.label(
                            RichText::new(format!(
                                "{} 首 · {}",
                                program.playlist.len(),
                                fmt_time(total_dur)
                            ))
                            .size(11.5)
                            .color(p.text_tertiary),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(12.0);
                            if btn_small(ui, "清空列表", &p).clicked() {
                                head_actions.push(ListHeadAction::Clear);
                            }
                            if btn_small(ui, "移除选中", &p).clicked() {
                                head_actions.push(ListHeadAction::RemoveSelected);
                            }
                            if btn_small(ui, "下移", &p).clicked() {
                                head_actions.push(ListHeadAction::MoveSelected(1));
                            }
                            if btn_small(ui, "上移", &p).clicked() {
                                head_actions.push(ListHeadAction::MoveSelected(-1));
                            }
                        });
                    });
                    ui.add_space(6.0);
                    hline(ui, &p);
                    let inner_w = (avail_w - 20.0).max(300.0);
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        track_table_header(ui, &p, inner_w);
                    });
                    hline(ui, &p);
                    let scroll_h = (list_h - 108.0).max(50.0);
                    egui::ScrollArea::vertical()
                        .id_salt("playlist_scroll")
                        .max_height(scroll_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if program.playlist.is_empty() {
                                inline_empty(
                                    ui,
                                    Icon::Music,
                                    "播放列表是空的",
                                    "点击右上角「添加曲目」，或把音频文件 / 文件夹拖进窗口",
                                    &p,
                                );
                            } else {
                                for (i, item) in program.playlist.iter().enumerate() {
                                    let is_playing = playing_item == Some(item.id);
                                    let selected = self.selected_item == Some(item.id);
                                    ui.horizontal(|ui| {
                                        ui.add_space(10.0);
                                        let hit = track_row(
                                            ui,
                                            &p,
                                            inner_w,
                                            item,
                                            i,
                                            is_playing,
                                            paused,
                                            selected,
                                            &mut row_actions,
                                        );
                                        if hit.clicked {
                                            select_after_click = Some(item.id);
                                        }
                                        if hit.double_clicked {
                                            row_actions.push(RowAction::Play(i));
                                        }
                                    });
                                }
                            }
                        });
                    ui.add_space(4.0);
                    hline(ui, &p);
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new(format!(
                                "共 {} 首 · 总时长 {}",
                                program.playlist.len(),
                                fmt_time(total_dur)
                            ))
                            .size(11.5)
                            .color(p.text_tertiary),
                        );
                        if playing_here {
                            ui.label(RichText::new("· 正在播放本节目").size(11.5).color(p.accent));
                        }
                    });
                    });
                });
        });

        ui.add_space(10.0);

        // 音效板卡片
        let mut sb_actions: Vec<SbAction> = Vec::new();
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            Frame::new()
                .fill(p.card_bg)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(CornerRadius::same(8))
                .show(ui, |ui| {
                    ui.set_min_size(vec2(avail_w, sb_h));
                    ui.set_max_size(vec2(avail_w, sb_h));
                    ui.vertical(|ui| {
                    ui.set_width(avail_w);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        ui.label(RichText::new("音效板").size(14.0).strong().color(p.text));
                        ui.label(
                            RichText::new(format!(
                                "{} 个音效 · 点击按钮触发 / 停止，右键可重命名或删除",
                                program.soundboard.len()
                            ))
                            .size(11.5)
                            .color(p.text_tertiary),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(12.0);
                            if btn_small(ui, "停止全部", &p).clicked() {
                                sb_actions.push(SbAction::StopAll);
                            }
                            if btn_small(ui, "＋ 添加文件夹", &p).clicked() {
                                sb_actions.push(SbAction::AddFolder);
                            }
                            if btn_small(ui, "＋ 添加音效", &p).clicked() {
                                sb_actions.push(SbAction::AddFiles);
                            }
                        });
                    });
                    ui.add_space(6.0);
                    hline(ui, &p);
                    ui.add_space(8.0);
                    let scroll_h = (sb_h - 90.0).max(36.0);
                    egui::ScrollArea::vertical()
                        .id_salt("soundboard_scroll")
                        .max_height(scroll_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if program.soundboard.is_empty() {
                                inline_empty(
                                    ui,
                                    Icon::Sfx,
                                    "音效板是空的",
                                    "添加音效文件后，可一键触发并在右侧单独设置音量、起始段与均衡器",
                                    &p,
                                );
                            } else {
                                ui.horizontal_wrapped(|ui| {
                                    ui.add_space(10.0);
                                    for item in &program.soundboard {
                                        let progress = self
                                            .sfx_playing
                                            .iter()
                                            .find(|(id, _)| *id == item.id)
                                            .map(|(_, pr)| *pr);
                                        let selected = self.selected_item == Some(item.id);
                                        let resp =
                                            soundboard_button(ui, &p, item, progress, selected);
                                        let clicked = resp.clicked();
                                        if clicked {
                                            sb_actions.push(SbAction::Select(item.id));
                                            sb_actions.push(SbAction::Toggle(item.id));
                                        }
                                        resp.context_menu(|ui| {
                                            if ui.button("编辑属性").clicked() {
                                                sb_actions.push(SbAction::Select(item.id));
                                                ui.close_menu();
                                            }
                                            if ui.button("重命名").clicked() {
                                                sb_actions.push(SbAction::Rename(item.id));
                                                ui.close_menu();
                                            }
                                            if ui.button("试听 / 停止").clicked() {
                                                sb_actions.push(SbAction::Toggle(item.id));
                                                ui.close_menu();
                                            }
                                            ui.separator();
                                            if ui.button("删除").clicked() {
                                                sb_actions.push(SbAction::Delete(item.id));
                                                ui.close_menu();
                                            }
                                        });
                                    }
                                });
                            }
                        });
                    });
                });
        });

        // 应用交互动作
        if let Some(id) = select_after_click {
            self.selected_item = Some(id);
        }
        for a in head_actions {
            self.apply_list_head_action(pid, gid, a);
        }
        self.apply_playlist_row_actions(pid, gid, row_actions);
        self.apply_soundboard_actions(sb_actions);
    }

    fn apply_list_head_action(&mut self, pid: u64, gid: u64, action: ListHeadAction) {
        match action {
            ListHeadAction::Clear => {
                self.open_confirm(
                    "清空播放列表",
                    "确定清空当前节目的播放列表吗？此操作不会删除音效板。",
                    "清空",
                    ConfirmAction::ClearPlaylist {
                        project_id: pid,
                        program_id: gid,
                    },
                );
            }
            ListHeadAction::RemoveSelected => {
                let Some(sel) = self.selected_item else {
                    self.show_toast(ToastKind::Info, "请先在列表中选择一首曲目");
                    return;
                };
                let Some(idx) = self
                    .data
                    .program(pid, gid)
                    .and_then(|g| g.playlist.iter().position(|t| t.id == sel))
                else {
                    return;
                };
                self.delete_playlist_item(pid, gid, idx);
            }
            ListHeadAction::MoveSelected(delta) => {
                let Some(sel) = self.selected_item else {
                    self.show_toast(ToastKind::Info, "请先在列表中选择一首曲目");
                    return;
                };
                let Some(idx) = self
                    .data
                    .program(pid, gid)
                    .and_then(|g| g.playlist.iter().position(|t| t.id == sel))
                else {
                    return;
                };
                self.move_playlist_item(pid, gid, idx, delta);
            }
        }
    }

    fn apply_playlist_row_actions(&mut self, pid: u64, gid: u64, actions: Vec<RowAction>) {
        for action in actions {
            match action {
                RowAction::Play(i) => {
                    if let Some(id) = self
                        .data
                        .program(pid, gid)
                        .and_then(|g| g.playlist.get(i))
                        .map(|t| t.id)
                    {
                        self.selected_item = Some(id);
                    }
                    self.controller
                        .play_project(self.engine.as_ref(), &self.data, pid, gid, i);
                }
                RowAction::MoveUp(i) => self.move_playlist_item(pid, gid, i, -1),
                RowAction::MoveDown(i) => self.move_playlist_item(pid, gid, i, 1),
                RowAction::Duplicate(i) => self.duplicate_playlist_item(pid, gid, i),
                RowAction::Delete(i) => self.delete_playlist_item(pid, gid, i),
            }
        }
    }

    pub fn move_playlist_item(&mut self, pid: u64, gid: u64, index: usize, delta: i32) {
        let Some(prog) = self.data.program_mut(pid, gid) else {
            return;
        };
        let len = prog.playlist.len() as i32;
        let target = index as i32 + delta;
        if target < 0 || target >= len {
            return;
        }
        prog.playlist.swap(index, target as usize);
        self.mark_dirty();
        self.sync_playback_index();
    }

    pub fn duplicate_playlist_item(&mut self, pid: u64, gid: u64, index: usize) {
        let new_id = self.data.new_id();
        let Some(prog) = self.data.program_mut(pid, gid) else {
            return;
        };
        if index >= prog.playlist.len() {
            return;
        }
        let mut copy = prog.playlist[index].clone();
        copy.id = new_id;
        copy.title = format!("{} (副本)", copy.title);
        prog.playlist.insert(index + 1, copy);
        self.mark_dirty();
        self.sync_playback_index();
    }

    pub fn delete_playlist_item(&mut self, pid: u64, gid: u64, index: usize) {
        let Some(prog) = self.data.program_mut(pid, gid) else {
            return;
        };
        if index >= prog.playlist.len() {
            return;
        }
        let removed = prog.playlist.remove(index);
        self.controller
            .on_item_removed(self.engine.as_ref(), removed.id);
        if self.selected_item == Some(removed.id) {
            self.selected_item = None;
        }
        self.mark_dirty();
        self.sync_playback_index();
    }

    fn apply_soundboard_actions(&mut self, actions: Vec<SbAction>) {
        for a in actions {
            match a {
                SbAction::AddFiles => self.pick_files(AddTarget::Soundboard),
                SbAction::AddFolder => self.pick_folder(AddTarget::Soundboard),
                SbAction::StopAll => {
                    if let Some(e) = &self.engine {
                        e.stop_all_sfx();
                    }
                }
                SbAction::Toggle(id) => self.toggle_sfx_item(id),
                SbAction::Select(id) => self.selected_item = Some(id),
                SbAction::Rename(id) => {
                    let name = self
                        .data
                        .find_track(id)
                        .map(|t| t.title.clone())
                        .unwrap_or_default();
                    self.open_input_dialog(
                        "重命名音效",
                        "输入新的音效名称",
                        &name,
                        DialogAction::RenameTrack(id),
                    );
                }
                SbAction::Delete(id) => {
                    if let Some(e) = &self.engine {
                        e.stop_sfx(id);
                    }
                    if self.remove_track_by_id(id) {
                        if self.selected_item == Some(id) {
                            self.selected_item = None;
                        }
                        self.mark_dirty();
                    }
                }
            }
        }
    }
}
