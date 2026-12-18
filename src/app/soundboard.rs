//! 项目模式右侧音效板面板：分页网格（3×3）、翻页、数字键提示、拖动手柄

use crate::app::theme::Palette;
use crate::app::widgets::*;
use crate::app::{AddTarget, DialogAction, DragSource, MusicListApp};
use crate::model::TrackItem;
use egui::{
    pos2, vec2, Align, Align2, CornerRadius, FontId, Layout, Rect, Response, RichText, Sense,
    Stroke, StrokeKind, Ui,
};

/// 每页音效数量（3×3，对应数字键 1-9）
pub const SB_PER_PAGE: usize = 9;

enum SbPanelAction {
    AddFiles,
    AddFolder,
    StopAll,
    PrevPage,
    NextPage,
    Toggle(u64),
    Select(u64),
    Rename(u64),
    Delete(u64),
    DragStart(u64),
}

fn soundboard_button(
    ui: &mut Ui,
    p: &Palette,
    item: &TrackItem,
    slot: usize,
    progress: Option<f32>,
    selected: bool,
    actions: &mut Vec<SbPanelAction>,
) -> (Response, Rect) {
    let (rect, resp) = ui.allocate_exact_size(vec2(94.0, 60.0), Sense::click_and_drag());
    let playing = progress.is_some();
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let dragging = resp.dragged();
    let painter = ui.painter();
    let radius = CornerRadius::same(8);
    let bg = if playing {
        p.selection
    } else if pressed || dragging {
        p.pressed
    } else if hovered {
        p.tile_hover
    } else {
        p.tile_bg
    };
    painter.rect_filled(rect, radius, bg);
    let border = if playing || selected || dragging {
        p.accent
    } else {
        p.border
    };
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(if playing || selected || dragging { 1.5_f32 } else { 1.0_f32 }, border),
        StrokeKind::Inside,
    );

    // 左侧拖动手柄（2×3 圆点，整个按钮均可拖动）
    let handle_color = if hovered || dragging {
        p.accent
    } else {
        p.text_tertiary
    };
    for row in 0..3 {
        for col in 0..2 {
            painter.circle_filled(
                pos2(
                    rect.left() + 4.5 + col as f32 * 4.0,
                    rect.center().y - 6.0 + row as f32 * 6.0,
                ),
                1.2,
                handle_color,
            );
        }
    }
    if resp.drag_started() {
        actions.push(SbPanelAction::DragStart(item.id));
    }

    // 数字键徽章
    let badge = Rect::from_min_size(pos2(rect.left() + 15.0, rect.top() + 6.0), vec2(14.0, 14.0));
    painter.rect_filled(
        badge,
        CornerRadius::same(3),
        if playing { p.accent } else { p.pressed },
    );
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        format!("{slot}"),
        FontId::proportional(9.5),
        if playing { p.accent_text } else { p.text_secondary },
    );

    // 名称（最多两行，超出裁剪）
    let title_color = if playing { p.accent } else { p.text };
    let text_rect = Rect::from_min_max(
        pos2(rect.left() + 31.0, rect.top() + 5.0),
        pos2(rect.right() - 4.0, rect.bottom() - 12.0),
    );
    let clipped = painter.with_clip_rect(text_rect);
    let g = clipped.layout(
        item.title.clone(),
        FontId::proportional(12.0),
        title_color,
        58.0,
    );
    clipped.galley(pos2(text_rect.left(), rect.top() + 8.0), g, title_color);

    // 底部信息 / 播放进度条
    if let Some(pr) = progress {
        let bar = Rect::from_min_max(
            pos2(rect.left() + 15.0, rect.bottom() - 8.0),
            pos2(rect.right() - 8.0, rect.bottom() - 5.0),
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
            pos2(rect.left() + 15.0, rect.bottom() - 15.0),
            Align2::LEFT_CENTER,
            info,
            FontId::proportional(10.0),
            p.text_tertiary,
        );
    }
    (resp, rect)
}

impl MusicListApp {
    pub fn ui_soundboard_panel(&mut self, ui: &mut Ui) {
        let p = self.p;
        self.soundboard_rect = ui.max_rect();
        let Some(program) = self.current_program().cloned() else {
            empty_state(
                ui,
                Icon::Sfx,
                "音效板",
                "选择或创建一个节目后，这里会显示该节目的音效板",
                &p,
            );
            return;
        };
        let pid = self.selected_project.unwrap_or(0);
        let gid = program.id;
        let total = program.soundboard.len();
        let pages = ((total + SB_PER_PAGE - 1) / SB_PER_PAGE).max(1);
        if self.sb_page >= pages {
            self.sb_page = pages - 1;
        }
        let page = self.sb_page;
        let start_idx = page * SB_PER_PAGE;
        let mut actions: Vec<SbPanelAction> = Vec::new();

        // 鼠标滚轮翻页（指针位于音效板面板内）
        if ui.rect_contains_pointer(self.soundboard_rect) {
            let dy = ui.input(|i| i.raw_scroll_delta.y);
            if dy.abs() > 0.1 {
                self.sb_scroll_acc += dy;
                if self.sb_scroll_acc >= 40.0 {
                    self.sb_scroll_acc = 0.0;
                    actions.push(SbPanelAction::PrevPage);
                } else if self.sb_scroll_acc <= -40.0 {
                    self.sb_scroll_acc = 0.0;
                    actions.push(SbPanelAction::NextPage);
                }
            }
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.label(RichText::new("音效板").size(15.0).strong().color(p.text));
            ui.label(
                RichText::new(format!("{} 个", total))
                    .size(11.5)
                    .color(p.text_tertiary),
            );
        });
        ui.add_space(6.0);
        // 翻页控件 + 停止全部
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            let prev = icon_button(ui, Icon::ChevronUp, 24.0, &p, false, "上一页（↑ / 滚轮上）");
            ui.label(
                RichText::new(format!("{}/{}", page + 1, pages))
                    .size(12.0)
                    .color(p.text_secondary)
                    .monospace(),
            );
            let next = icon_button(ui, Icon::ChevronDown, 24.0, &p, false, "下一页（↓ / 滚轮下）");
            if prev.clicked() {
                actions.push(SbPanelAction::PrevPage);
            }
            if next.clicked() {
                actions.push(SbPanelAction::NextPage);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(10.0);
                if btn_small(ui, "停止全部", &p).clicked() {
                    actions.push(SbPanelAction::StopAll);
                }
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            if btn_small(ui, "＋ 添加音效", &p).clicked() {
                actions.push(SbPanelAction::AddFiles);
            }
            if btn_small(ui, "添加文件夹", &p).clicked() {
                actions.push(SbPanelAction::AddFolder);
            }
        });
        ui.add_space(8.0);
        hline(ui, &p);
        ui.add_space(10.0);

        let mut btns: Vec<(u64, Rect)> = Vec::new();
        if total == 0 {
            empty_state(
                ui,
                Icon::Sfx,
                "音效板是空的",
                "点击「添加音效」或把音频文件拖到此处；每个音效可单独设置音量、起始段与均衡器",
                &p,
            );
        } else {
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for row in 0..3 {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for col in 0..3 {
                                let slot = row * 3 + col;
                                let idx = start_idx + slot;
                                if let Some(item) = program.soundboard.get(idx) {
                                    let progress = self
                                        .sfx_playing
                                        .iter()
                                        .find(|(id, _)| *id == item.id)
                                        .map(|(_, pr)| *pr);
                                    let selected = self.selected_item == Some(item.id);
                                    let (resp, rect) = soundboard_button(
                                        ui,
                                        &p,
                                        item,
                                        slot + 1,
                                        progress,
                                        selected,
                                        &mut actions,
                                    );
                                    btns.push((item.id, rect));
                                    if resp.clicked() {
                                        actions.push(SbPanelAction::Select(item.id));
                                        actions.push(SbPanelAction::Toggle(item.id));
                                    }
                                    resp.context_menu(|ui| {
                                        if ui.button("编辑属性").clicked() {
                                            actions.push(SbPanelAction::Select(item.id));
                                            ui.close_menu();
                                        }
                                        if ui.button("重命名").clicked() {
                                            actions.push(SbPanelAction::Rename(item.id));
                                            ui.close_menu();
                                        }
                                        if ui.button("试听 / 停止").clicked() {
                                            actions.push(SbPanelAction::Toggle(item.id));
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        if ui.button("删除").clicked() {
                                            actions.push(SbPanelAction::Delete(item.id));
                                            ui.close_menu();
                                        }
                                    });
                                } else {
                                    let (rect, _) =
                                        ui.allocate_exact_size(vec2(94.0, 60.0), Sense::hover());
                                    let painter = ui.painter();
                                    painter.rect_filled(
                                        rect,
                                        CornerRadius::same(8),
                                        p.tile_bg.gamma_multiply(0.4),
                                    );
                                    painter.rect_stroke(
                                        rect,
                                        CornerRadius::same(8),
                                        Stroke::new(1.0_f32, p.divider),
                                        StrokeKind::Inside,
                                    );
                                    painter.text(
                                        rect.center(),
                                        Align2::CENTER_CENTER,
                                        format!("{}", slot + 1),
                                        FontId::proportional(12.0),
                                        p.text_tertiary,
                                    );
                                }
                            }
                        });
                    }
                });
            });
        }
        self.soundboard_grid_rect = if let Some((_, first)) = btns.first() {
            let mut r = *first;
            for (_, br) in &btns {
                r = r.union(*br);
            }
            r
        } else {
            Rect::NOTHING
        };
        self.soundboard_btns = btns;
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            let hint = if self.data.settings.sfx_keys_enabled {
                "数字键 1-9（含小键盘）触发当前页 · ↑↓ 或滚轮翻页"
            } else {
                "↑↓ 或滚轮翻页 · 数字键触发已在设置中关闭"
            };
            ui.label(RichText::new(hint).size(11.0).color(p.text_tertiary));
        });

        for a in actions {
            match a {
                SbPanelAction::AddFiles => self.pick_files(AddTarget::Soundboard),
                SbPanelAction::AddFolder => self.pick_folder(AddTarget::Soundboard),
                SbPanelAction::StopAll => {
                    if let Some(e) = &self.engine {
                        e.stop_all_sfx();
                    }
                }
                SbPanelAction::PrevPage => self.sfx_page(-1),
                SbPanelAction::NextPage => self.sfx_page(1),
                SbPanelAction::Toggle(id) => self.toggle_sfx_item(id),
                SbPanelAction::Select(id) => self.select_single(id),
                SbPanelAction::Rename(id) => {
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
                SbPanelAction::Delete(id) => {
                    if let Some(e) = &self.engine {
                        e.stop_sfx(id);
                    }
                    if self.remove_track_by_id(id) {
                        self.remove_from_selection(id);
                        self.mark_dirty();
                    }
                }
                SbPanelAction::DragStart(id) => self.start_drag_track(
                    DragSource::Soundboard {
                        project_id: pid,
                        program_id: gid,
                    },
                    id,
                ),
            }
        }
    }
}
