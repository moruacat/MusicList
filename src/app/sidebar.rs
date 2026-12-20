//! 左侧边栏：项目树（项目 → 节目）/ 播放器音乐库文件夹

use crate::app::i18n::trf;
use crate::app::i18n::tr;
use crate::app::theme::Palette;
use crate::app::widgets::*;
use crate::app::{ConfirmAction, DialogAction, MusicListApp};
use crate::model::{AppMode, SmartList};
use egui::{Align, Color32, CornerRadius, Frame, Layout, RichText, Sense, Stroke, Ui};
use std::path::Path;

enum SideAction {
    SelectProject(u64),
    ToggleProject(u64),
    SelectProgram(u64, u64),
    NewProgram(u64),
    ExportRundown(u64, u64, crate::app::rundown::RundownFormat),
    ImportRundown(u64),
    RenameProject(u64),
    DeleteProject(u64),
    RenameProgram(u64, u64),
    DeleteProgram(u64, u64),
    NewProject,
    OpenProject,
    SelectFolder(Option<String>),
    SelectSmart(SmartList),
    AddFolder,
    Rescan,
    RemoveFolder(String),
}

fn side_wide_button(
    ui: &mut Ui,
    p: &Palette,
    size: egui::Vec2,
    icon: Icon,
    label: &str,
    primary: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let painter = ui.painter();
    let (bg, border, fg) = if primary {
        let bg = if pressed || hovered {
            p.accent_hover
        } else {
            p.accent
        };
        (bg, Stroke::NONE, p.accent_text)
    } else {
        let bg = if pressed {
            p.pressed
        } else if hovered {
            p.tile_hover
        } else {
            p.tile_bg
        };
        (bg, Stroke::new(1.0_f32, p.border), p.text)
    };
    painter.rect_filled(rect, CornerRadius::same(6), bg);
    if border != Stroke::NONE {
        painter.rect_stroke(rect, CornerRadius::same(6), border, egui::StrokeKind::Inside);
    }
    let icon_color = if primary { fg } else { p.accent };
    paint_icon(
        painter,
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + 16.0, rect.center().y),
            egui::vec2(13.0, 13.0),
        ),
        icon,
        icon_color,
    );
    painter.text(
        egui::pos2(rect.left() + 27.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.0),
        fg,
    );
    resp.clicked()
}

pub fn folder_display_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.to_string())
}

/// 自绘背景的行容器
fn row_frame<R>(
    ui: &mut Ui,
    p: &Palette,
    id: egui::Id,
    selected: bool,
    sel_bg: Color32,
    bar_color: Color32,
    height: f32,
    indent: f32,
    add: impl FnOnce(&mut Ui) -> R,
) -> (egui::Response, R) {
    let w = ui.available_width();
    let rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(w, height));
    let resp = ui.interact(rect, id, Sense::click());
    let hovered = resp.hovered() || ui.rect_contains_pointer(rect);
    let bg = if selected {
        sel_bg
    } else if hovered {
        p.hover
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(
            rect.shrink2(egui::vec2(6.0, 1.0)),
            CornerRadius::same(6),
            bg,
        );
    }
    if selected {
        let bar = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 8.0, rect.center().y - (height - 14.0) / 2.0),
            egui::vec2(3.0, height - 14.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), bar_color);
    }
    let inner = ui
        .allocate_ui_with_layout(
            egui::vec2(w, height),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add_space(6.0 + indent);
                add(ui)
            },
        )
        .inner;
    (resp, inner)
}

pub(crate) fn more_menu(ui: &mut Ui, p: &Palette, add: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = egui::vec2(6.0, 2.0);
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.weak_bg_fill = Color32::TRANSPARENT;
        w.inactive.bg_stroke = Stroke::NONE;
        w.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_secondary);
        w.hovered.weak_bg_fill = p.hover;
        w.hovered.bg_stroke = Stroke::NONE;
        w.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
        w.active.weak_bg_fill = p.pressed;
        w.active.bg_stroke = Stroke::NONE;
        w.active.fg_stroke = Stroke::new(1.0_f32, p.text);
        ui.menu_button(RichText::new("…").size(15.0), add);
    });
}

impl MusicListApp {
    pub fn ui_sidebar(&mut self, ui: &mut Ui) {
        match self.mode {
            AppMode::Project => self.sidebar_projects(ui),
            AppMode::Player => self.sidebar_player(ui),
            AppMode::Home => {}
        }
    }

    fn apply_side_action(&mut self, a: SideAction) {
        match a {
            SideAction::SelectProject(pid) => self.select_project(pid),
            SideAction::ToggleProject(pid) => {
                if !self.expanded_projects.remove(&pid) {
                    self.expanded_projects.insert(pid);
                }
            }
            SideAction::SelectProgram(pid, gid) => self.select_program(pid, gid),
            SideAction::NewProgram(pid) => self.open_input_dialog(
                "新建节目",
                "为该项目创建一个新节目",
                "",
                DialogAction::NewProgram(pid),
            ),
            SideAction::RenameProject(pid) => {
                let name = self
                    .data
                    .project(pid)
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
                self.open_input_dialog(
                    "重命名项目",
                    "输入新的项目名称",
                    &name,
                    DialogAction::RenameProject(pid),
                );
            }
            SideAction::DeleteProject(pid) => {
                let name = self
                    .data
                    .project(pid)
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
                self.open_confirm(
                    "删除项目",
                    &format!("确定删除项目「{name}」吗？其中的所有节目、播放列表和音效板都会一并删除，且无法恢复。"),
                    "删除",
                    ConfirmAction::DeleteProject(pid),
                );
            }
            SideAction::RenameProgram(pid, gid) => {
                let name = self
                    .data
                    .program(pid, gid)
                    .map(|g| g.name.clone())
                    .unwrap_or_default();
                self.open_input_dialog(
                    "重命名节目",
                    "输入新的节目名称",
                    &name,
                    DialogAction::RenameProgram(pid, gid),
                );
            }
            SideAction::ExportRundown(pid, gid, kind) => {
                self.selected_project = Some(pid);
                self.selected_program = Some(gid);
                self.export_rundown(kind);
            }
            SideAction::ImportRundown(pid) => {
                self.selected_project = Some(pid);
                self.import_rundown();
            }
            SideAction::DeleteProgram(pid, gid) => {
                let name = self
                    .data
                    .program(pid, gid)
                    .map(|g| g.name.clone())
                    .unwrap_or_default();
                self.open_confirm(
                    "删除节目",
                    &format!("确定删除节目「{name}」吗？该节目的播放列表和音效板会一并删除，且无法恢复。"),
                    "删除",
                    ConfirmAction::DeleteProgram {
                        project_id: pid,
                        program_id: gid,
                    },
                );
            }
            SideAction::NewProject => {
                self.new_project = Some(crate::app::NewProjectDialog {
                    name: String::new(),
                    mode: crate::app::NewProjectMode::File,
                    path: String::new(),
                    error: None,
                });
            }
            SideAction::OpenProject => {
                self.open_project = Some(crate::app::OpenProjectDialog { error: None });
            }
            SideAction::SelectFolder(f) => {
                self.selected_folder = f;
                self.selected_smart = None;
                self.library_selected = None;
            }
            SideAction::SelectSmart(smart) => {
                self.selected_smart = Some(smart);
                self.selected_folder = None;
                self.library_selected = None;
            }
            SideAction::AddFolder => self.add_library_folder(),
            SideAction::Rescan => self.rescan_all(),
            SideAction::RemoveFolder(f) => {
                self.open_confirm(
                    "移除音乐库文件夹",
                    &format!(
                        "确定从音乐库移除文件夹「{}」吗？不会删除磁盘上的文件。",
                        folder_display_name(&f)
                    ),
                    "移除",
                    ConfirmAction::RemoveFolder(f),
                );
            }
        }
    }

    fn sidebar_projects(&mut self, ui: &mut Ui) {
        let p = self.p;
        let mut actions: Vec<SideAction> = Vec::new();

        // 底部新建 / 打开按钮
        egui::TopBottomPanel::bottom("sidebar_projects_bottom")
            .exact_height(50.0)
            .frame(Frame::new().fill(p.sidebar_bg))
            .show_inside(ui, |ui| {
                ui.add_space(2.0);
                hline(ui, &p);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let w = ui.available_width() - 8.0;
                    let bw = ((w - 6.0) / 2.0).max(60.0);
                    if side_wide_button(ui, &p, egui::vec2(bw, 28.0), Icon::Plus, &tr("新建项目"), true) {
                        actions.push(SideAction::NewProject);
                    }
                    if side_wide_button(ui, &p, egui::vec2(bw, 28.0), Icon::Folder, &tr("打开项目"), false) {
                        actions.push(SideAction::OpenProject);
                    }
                });
            });

        // 标题
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.label(RichText::new(tr("项目")).size(12.0).color(p.text_secondary));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(8.0);
                if icon_button(ui, Icon::Plus, 24.0, &p, false, "新建项目").clicked() {
                    actions.push(SideAction::NewProject);
                }
            });
        });
        ui.add_space(4.0);

        let projects: Vec<(u64, String, bool, Vec<(u64, String, Option<String>)>)> = self
            .data
            .projects
            .iter()
            .map(|pr| {
                (
                    pr.id,
                    pr.name.clone(),
                    self.expanded_projects.contains(&pr.id),
                    pr.programs
                        .iter()
                        .map(|g| (g.id, g.name.clone(), g.hotkey.clone()))
                        .collect(),
                )
            })
            .collect();
        let selected_project = self.selected_project;
        let selected_program = self.selected_program;

        egui::ScrollArea::vertical()
            .id_salt("sidebar_projects_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                scroll_pad_top(ui);
                if projects.is_empty() {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(tr("还没有项目")).size(12.5).color(p.text_tertiary));
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(tr("点击下方「新建项目」开始"))
                                .size(11.5)
                                .color(p.text_tertiary),
                        );
                    });
                }
                for (pid, pname, expanded, programs) in &projects {
                    let selected = selected_project == Some(*pid);
                    // 选中的项目使用较暗的高亮，突出当前选中的节目
                    let (resp, _) = row_frame(
                        ui,
                        &p,
                        egui::Id::new(("proj", *pid)),
                        selected,
                        p.selection.gamma_multiply(0.55),
                        p.accent.gamma_multiply(0.55),
                        34.0,
                        0.0,
                        |ui| {
                            let arrow = icon_button(
                                ui,
                                if *expanded {
                                    Icon::ChevronDown
                                } else {
                                    Icon::ChevronRight
                                },
                                20.0,
                                &p,
                                false,
                                "",
                            );
                            if arrow.clicked() {
                                actions.push(SideAction::ToggleProject(*pid));
                            }
                            let (ir, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), Sense::hover());
                            paint_icon(
                                ui.painter(),
                                ir,
                                Icon::Folder,
                                if selected {
                                    p.accent.gamma_multiply(0.65)
                                } else {
                                    p.text_secondary
                                },
                            );
                            ui.add_space(1.0);
                            let name_w = (ui.available_width() - 30.0).max(30.0);
                            ui.allocate_ui_with_layout(
                                egui::vec2(name_w, 24.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.set_max_width(name_w);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(pname)
                                                .size(13.0)
                                                .color(p.text_secondary),
                                        )
                                        .truncate(),
                                    );
                                },
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add_space(4.0);
                                more_menu(ui, &p, |ui| {
                                    if ui.button(tr("重命名项目")).clicked() {
                                        actions.push(SideAction::RenameProject(*pid));
                                        ui.close_menu();
                                    }
                                    if ui.button(tr("导入节目单…")).clicked() {
                                        actions.push(SideAction::ImportRundown(*pid));
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                    if ui.button(tr("删除项目")).clicked() {
                                        actions.push(SideAction::DeleteProject(*pid));
                                        ui.close_menu();
                                    }
                                });
                            });
                        },
                    );
                    if resp.clicked() {
                        actions.push(SideAction::SelectProject(*pid));
                    }
                    if *expanded {
                        if programs.is_empty() {
                            ui.horizontal(|ui| {
                                ui.add_space(44.0);
                                ui.label(
                                    RichText::new(tr("暂无节目")).size(11.5).color(p.text_tertiary),
                                );
                            });
                            ui.add_space(2.0);
                        }
                        for (gid, gname, hotkey) in programs {
                            let gselected = selected_program == Some(*gid) && selected;
                            let (resp, _) = row_frame(
                                ui,
                                &p,
                                egui::Id::new(("prog", *gid)),
                                gselected,
                                p.selection,
                                p.accent,
                                30.0,
                                26.0,
                                |ui| {
                                    let (ir, _) =
                                        ui.allocate_exact_size(egui::vec2(15.0, 15.0), Sense::hover());
                                    paint_icon(
                                        ui.painter(),
                                        ir,
                                        Icon::Music,
                                        if gselected { p.accent } else { p.text_tertiary },
                                    );
                                    ui.add_space(1.0);
                                    let hk_w = hotkey
                                        .as_ref()
                                        .map(|h| h.chars().count() as f32 * 6.5 + 16.0)
                                        .unwrap_or(0.0);
                                    let name_w =
                                        (ui.available_width() - 30.0 - hk_w - 6.0).max(30.0);
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(name_w, 22.0),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            ui.set_max_width(name_w);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(gname).size(12.5).color(
                                                        if gselected {
                                                            p.text
                                                        } else {
                                                            p.text_secondary
                                                        },
                                                    ),
                                                )
                                                .truncate(),
                                            );
                                        },
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.add_space(4.0);
                                        more_menu(ui, &p, |ui| {
                                            if ui.button(tr("重命名节目")).clicked() {
                                                actions.push(SideAction::RenameProgram(*pid, *gid));
                                                ui.close_menu();
                                            }
                                            if ui.button(tr("导出节目单 (JSON)…")).clicked() {
                                                actions.push(SideAction::ExportRundown(*pid, *gid, crate::app::rundown::RundownFormat::Json));
                                                ui.close_menu();
                                            }
                                            if ui.button(tr("导出节目单 (CSV)…")).clicked() {
                                                actions.push(SideAction::ExportRundown(*pid, *gid, crate::app::rundown::RundownFormat::Csv));
                                                ui.close_menu();
                                            }
                                            if ui.button(tr("导出可打印 cue 表…")).clicked() {
                                                actions.push(SideAction::ExportRundown(*pid, *gid, crate::app::rundown::RundownFormat::CueHtml));
                                                ui.close_menu();
                                            }
                                            ui.separator();
                                            if ui.button(tr("删除节目")).clicked() {
                                                actions.push(SideAction::DeleteProgram(*pid, *gid));
                                                ui.close_menu();
                                            }
                                        });
                                        if let Some(hk) = hotkey {
                                            let galley = ui.painter().layout_no_wrap(
                                                hk.clone(),
                                                egui::FontId::proportional(10.5),
                                                p.text_secondary,
                                            );
                                            let (r, _) = ui.allocate_exact_size(
                                                egui::vec2(galley.size().x + 10.0, 16.0),
                                                Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                r,
                                                egui::CornerRadius::same(3),
                                                p.pressed,
                                            );
                                            ui.painter().text(
                                                r.center(),
                                                egui::Align2::CENTER_CENTER,
                                                hk,
                                                egui::FontId::proportional(10.5),
                                                p.text_secondary,
                                            );
                                        }
                                    });
                                },
                            );
                            if resp.clicked() {
                                actions.push(SideAction::SelectProgram(*pid, *gid));
                            }
                        }
                        // 节目列表末尾的「新建节目」
                        let (resp, _) = row_frame(
                            ui,
                            &p,
                            egui::Id::new(("new_prog", *pid)),
                            false,
                            p.selection,
                            p.accent,
                            28.0,
                            26.0,
                            |ui| {
                                let (ir, _) =
                                    ui.allocate_exact_size(egui::vec2(14.0, 14.0), Sense::hover());
                                paint_icon(ui.painter(), ir, Icon::Plus, p.accent);
                                ui.label(
                                    RichText::new(tr("新建节目")).size(12.0).color(p.accent),
                                );
                            },
                        );
                        if resp.clicked() {
                            actions.push(SideAction::NewProgram(*pid));
                        }
                    }
                    ui.add_space(2.0);
                }
                scroll_bottom_pad(ui);
            });

        for a in actions {
            self.apply_side_action(a);
        }
    }

    fn sidebar_player(&mut self, ui: &mut Ui) {
        let p = self.p;
        let mut actions: Vec<SideAction> = Vec::new();

        // 底部扫描按钮
        egui::TopBottomPanel::bottom("sidebar_player_bottom")
            .exact_height(52.0)
            .frame(Frame::new().fill(p.sidebar_bg))
            .show_inside(ui, |ui| {
                ui.add_space(2.0);
                hline(ui, &p);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    if self.scan.running {
                        ui.label(
                            RichText::new(trf("正在扫描… 已发现 {} 首", &[&self.scan.scanned]))
                                .size(12.0)
                                .color(p.accent),
                        );
                    } else if btn(ui, &tr("重新扫描全部"), &p).clicked() {
                        actions.push(SideAction::Rescan);
                    }
                });
            });

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.label(RichText::new(tr("音乐库")).size(12.0).color(p.text_secondary));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(8.0);
                if icon_button(ui, Icon::Plus, 24.0, &p, false, "添加音乐文件夹").clicked() {
                    actions.push(SideAction::AddFolder);
                }
            });
        });
        ui.add_space(4.0);

        let total = self.data.player.library.len();
        let folders = self.data.player.folders.clone();
        let selected_folder = self.selected_folder.clone();

        egui::ScrollArea::vertical()
            .id_salt("sidebar_player_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                scroll_pad_top(ui);
                let sel_all = selected_folder.is_none();
                let (resp, _) = row_frame(ui, &p, egui::Id::new("lib-all"), sel_all, p.selection, p.accent, 32.0, 0.0, |ui| {
                    let (ir, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), Sense::hover());
                    paint_icon(
                        ui.painter(),
                        ir,
                        Icon::Music,
                        if sel_all { p.accent } else { p.text_secondary },
                    );
                    ui.label(
                        RichText::new(tr("全部音乐"))
                            .size(13.0)
                            .color(if sel_all { p.text } else { p.text_secondary }),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(12.0);
                        ui.label(RichText::new(total.to_string()).size(11.5).color(p.text_tertiary));
                    });
                });
                if resp.clicked() {
                    actions.push(SideAction::SelectFolder(None));
                }
                // 智能列表（预置视图）
                ui.add_space(6.0);
                ui.label(RichText::new(tr("智能列表")).size(11.0).color(p.text_tertiary));
                ui.add_space(2.0);
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let smart_items: Vec<(SmartList, String, usize)> = vec![
                    (SmartList::RecentlyAdded { days: 7 }, tr("最近添加（7天）").into(),
                     self.data.player.library.iter().filter(|e| now.saturating_sub(e.mtime) <= 7 * 86400).count()),
                    (SmartList::MostPlayed, tr("最常播放").into(),
                     self.data.player.library.iter().filter(|e| e.play_count > 0).count()),
                    (SmartList::HighlyRated { min: 4 }, tr("高评分（4★+）").into(),
                     self.data.player.library.iter().filter(|e| e.rating >= 4).count()),
                    (SmartList::Unrated, tr("未评分").into(),
                     self.data.player.library.iter().filter(|e| e.rating == 0).count()),
                ];
                for (smart, label, count) in smart_items {
                    let selected = self.selected_smart.as_ref() == Some(&smart);
                    let (sresp, _) = row_frame(
                        ui, &p, egui::Id::new(("smart", label.clone())), selected,
                        p.selection, p.accent, 30.0, 0.0, |ui| {
                            ui.add_space(20.0);
                            ui.add(egui::Label::new(
                                RichText::new(&label).size(12.0).color(if selected { p.text } else { p.text_secondary })
                            ).truncate());
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add_space(10.0);
                                ui.label(RichText::new(count.to_string()).size(11.0).color(p.text_tertiary));
                            });
                        },
                    );
                    if sresp.clicked() {
                        actions.push(SideAction::SelectSmart(smart));
                    }
                }
                ui.add_space(6.0);
                for folder in &folders {
                    let name = folder_display_name(folder);
                    let count = self
                        .data
                        .player
                        .library
                        .iter()
                        .filter(|e| &e.folder == folder)
                        .count();
                    let selected = selected_folder.as_deref() == Some(folder.as_str());
                    let (resp, _) = row_frame(
                        ui,
                        &p,
                        egui::Id::new(("lib-folder", folder)),
                        selected,
                        p.selection,
                        p.accent,
                        32.0,
                        0.0,
                        |ui| {
                            let (ir, _) =
                                ui.allocate_exact_size(egui::vec2(16.0, 16.0), Sense::hover());
                            paint_icon(
                                ui.painter(),
                                ir,
                                Icon::Folder,
                                if selected { p.accent } else { p.text_secondary },
                            );
                            ui.add_space(1.0);
                            let name_w = (ui.available_width() - 68.0).max(30.0);
                            ui.allocate_ui_with_layout(
                                egui::vec2(name_w, 24.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.set_max_width(name_w);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&name).size(13.0).color(if selected {
                                                p.text
                                            } else {
                                                p.text_secondary
                                            }),
                                        )
                                        .truncate(),
                                    );
                                },
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add_space(6.0);
                                if icon_button(ui, Icon::Close, 20.0, &p, false, "移除文件夹")
                                    .clicked()
                                {
                                    actions.push(SideAction::RemoveFolder(folder.clone()));
                                }
                                ui.label(
                                    RichText::new(count.to_string())
                                        .size(11.5)
                                        .color(p.text_tertiary),
                                );
                            });
                        },
                    );
                    if resp.clicked() {
                        actions.push(SideAction::SelectFolder(Some(folder.clone())));
                    }
                }
                if folders.is_empty() {
                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(tr("还没有音乐文件夹")).size(12.0).color(p.text_tertiary));
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(tr("点击右上角 + 添加文件夹"))
                                .size(11.5)
                                .color(p.text_tertiary),
                        );
                    });
                }
                scroll_bottom_pad(ui);
            });

        for a in actions {
            self.apply_side_action(a);
        }
    }
}
