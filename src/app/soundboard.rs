//! 项目模式右侧音效板面板：分页网格（3×3）、翻页、数字键提示、拖动手柄

use crate::app::theme::Palette;
use crate::app::widgets::*;
use crate::app::{AddTarget, DialogAction, DragSource, MusicListApp};
use crate::model::{DuckMode, TrackItem, EQ_LABELS, EQ_PRESETS};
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
        let panel_rect = ui.max_rect();
        self.soundboard_rect = Rect::NOTHING;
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
        let slot_count = program.soundboard_slot_count();
        // 始终保留一个尾部空白页，便于把音效拖到新的一页
        let pages = slot_count / SB_PER_PAGE + 1;
        if self.sb_page >= pages {
            self.sb_page = pages - 1;
        }
        let page = self.sb_page;
        let start_idx = page * SB_PER_PAGE;
        let mut actions: Vec<SbPanelAction> = Vec::new();

        // 鼠标滚轮翻页（指针位于音效板面板内）
        if ui.rect_contains_pointer(panel_rect) {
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
        // 标题 + 翻页 + 停止全部合并为一行，给下方项目总控留出空间
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.label(RichText::new("音效板").size(15.0).strong().color(p.text));
            ui.label(
                RichText::new(format!("{} 个", total))
                    .size(11.5)
                    .color(p.text_tertiary),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(10.0);
                if btn_small(ui, "停止全部", &p).clicked() {
                    actions.push(SbPanelAction::StopAll);
                }
                let next = icon_button(ui, Icon::ChevronDown, 24.0, &p, false, "下一页（↓ / 滚轮下）");
                ui.label(
                    RichText::new(format!("{}/{}", page + 1, pages))
                        .size(12.0)
                        .color(p.text_secondary)
                        .monospace(),
                );
                let prev = icon_button(ui, Icon::ChevronUp, 24.0, &p, false, "上一页（↑ / 滚轮上）");
                if prev.clicked() {
                    actions.push(SbPanelAction::PrevPage);
                }
                if next.clicked() {
                    actions.push(SbPanelAction::NextPage);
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
        ui.add_space(8.0);

        let mut slot_rects: Vec<(usize, Rect)> = Vec::new();
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for row in 0..3 {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for col in 0..3 {
                            let local = row * 3 + col;
                            let abs_slot = start_idx + local;
                            if let Some(item) = program.sfx_at_slot(abs_slot) {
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
                                    local + 1,
                                    progress,
                                    selected,
                                    &mut actions,
                                );
                                slot_rects.push((abs_slot, rect));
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
                                    format!("{}", local + 1),
                                    FontId::proportional(12.0),
                                    p.text_tertiary,
                                );
                                slot_rects.push((abs_slot, rect));
                            }
                        }
                    });
                }
            });
        });
        self.soundboard_grid_rect = if let Some((_, first)) = slot_rects.first() {
            let mut r = *first;
            for (_, br) in &slot_rects {
                r = r.union(*br);
            }
            r
        } else {
            Rect::NOTHING
        };
        self.soundboard_slot_rects = slot_rects;
        if total == 0 {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.label(
                    RichText::new("音效板是空的：点击「添加音效」，或把音频文件 / 曲目拖到任意格子")
                        .size(11.0)
                        .color(p.text_tertiary),
                );
            });
        }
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
        // 音效板可拖放区域仅包含音效板本身（不含下方的项目总控面板）
        self.soundboard_rect = Rect::from_min_max(
            panel_rect.min,
            egui::pos2(panel_rect.right(), ui.cursor().top().min(panel_rect.bottom())),
        );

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

    /// 项目模式右侧音效板下方：项目属性（总均衡器 / 自动压制限幅 / 音效压低音乐）
    pub fn ui_project_audio_controls(&mut self, ui: &mut Ui) {
        let p = self.p;
        ui.add_space(4.0);
        hline(ui, &p);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.label(RichText::new("项目属性 · 总控").size(13.0).strong().color(p.text));
            ui.label(
                RichText::new("均衡 / 压制 / 闪避")
                    .size(11.0)
                    .color(p.text_tertiary),
            );
        });
        ui.add_space(4.0);

        let mut lim_enabled = self.data.settings.auto_limit;
        let mut lim_db = self.data.settings.limit_threshold_db;
        let mut duck_enabled = self.data.settings.auto_duck;
        let mut duck_amount = self.data.settings.duck_amount;
        let mut duck_mode = self.data.settings.duck_mode;
        let mut eq = self.data.settings.master_eq.clone();
        let mut lim_changed = false;
        let mut duck_changed = false;
        let mut duck_mode_changed = false;
        let mut eq_changed = false;

        let avail_h = ui.available_height().max(80.0);
        egui::ScrollArea::vertical()
            .id_salt("project_audio_controls")
            .max_height(avail_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.set_width((ui.available_width() - 12.0).max(200.0));
                        // 自动压制（限幅）
                        if toggle(ui, &mut lim_enabled, "自动压制（音量过大时限制）", &p)
                            .on_hover_text("输出峰值超过阈值时自动压低，避免爆音与削波")
                            .changed()
                        {
                            lim_changed = true;
                        }
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                vec2(30.0, 18.0),
                                egui::Label::new(RichText::new("阈值").size(11.5).color(p.text_secondary)),
                            );
                            if h_slider(ui, &mut lim_db, -12.0, 0.0, 112.0, &p, p.accent).changed() {
                                lim_db = (lim_db * 2.0).round() / 2.0;
                                lim_changed = true;
                            }
                            if drag_f32(ui, &mut lim_db, -12.0..=0.0, 0.5, " dB", 1, 64.0).changed() {
                                lim_db = (lim_db * 2.0).round() / 2.0;
                                lim_changed = true;
                            }
                        });
                        // 音效压低音乐（闪避） + 手动闪避触发方式
                        ui.horizontal(|ui| {
                            if toggle(ui, &mut duck_enabled, "播放音效时压低音乐", &p)
                                .on_hover_text("音效响起时自动降低音乐通道音量，音效结束后恢复；手动闪避可使用底栏「闪避」按钮或左/右 Alt")
                                .changed()
                            {
                                duck_changed = true;
                            }
                            egui::ComboBox::from_id_salt("duck_mode_select")
                                .selected_text(
                                    RichText::new(match duck_mode {
                                        DuckMode::Hold => "长按生效",
                                        DuckMode::Toggle => "短按切换",
                                    })
                                    .size(11.0),
                                )
                                .width(78.0)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_label(
                                            duck_mode == DuckMode::Hold,
                                            "长按生效（按住时闪避，松开恢复）",
                                        )
                                        .clicked()
                                    {
                                        duck_mode = DuckMode::Hold;
                                        duck_mode_changed = true;
                                        ui.close_menu();
                                    }
                                    if ui
                                        .selectable_label(
                                            duck_mode == DuckMode::Toggle,
                                            "短按切换（点击 / 按 Alt 开关闪避）",
                                        )
                                        .clicked()
                                    {
                                        duck_mode = DuckMode::Toggle;
                                        duck_mode_changed = true;
                                        ui.close_menu();
                                    }
                                })
                                .response
                                .on_hover_text("手动闪避触发方式（作用于底栏「闪避」按钮与左/右 Alt）");
                        });
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                vec2(30.0, 18.0),
                                egui::Label::new(RichText::new("幅度").size(11.5).color(p.text_secondary)),
                            );
                            if h_slider(ui, &mut duck_amount, 0.0, 1.0, 112.0, &p, p.accent).changed() {
                                duck_changed = true;
                            }
                            let mut pct = (duck_amount * 100.0).round() as i32;
                            if ui
                                .add_sized(
                                    vec2(64.0, 18.0),
                                    egui::DragValue::new(&mut pct)
                                        .range(0..=100)
                                        .speed(1.0)
                                        .suffix("%"),
                                )
                                .changed()
                            {
                                duck_amount = pct.clamp(0, 100) as f32 / 100.0;
                                duck_changed = true;
                            }
                        });
                        ui.add_space(2.0);
                        hline(ui, &p);
                        ui.add_space(2.0);
                        // 总均衡器
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("总均衡器")
                                    .size(12.0)
                                    .strong()
                                    .color(p.text_secondary),
                            );
                            if toggle(ui, &mut eq.enabled, "启用", &p).changed() {
                                eq_changed = true;
                            }
                            egui::ComboBox::from_id_salt("project_master_eq_preset")
                                .selected_text(RichText::new("预设").size(11.5))
                                .width(76.0)
                                .show_ui(ui, |ui| {
                                    for preset in EQ_PRESETS {
                                        if ui.selectable_label(false, preset.name).clicked() {
                                            eq.set_preset(preset);
                                            eq.enabled = true;
                                            eq_changed = true;
                                        }
                                    }
                                });
                            if btn_small(ui, "重置", &p).clicked() {
                                eq.reset();
                                eq_changed = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                vec2(30.0, 18.0),
                                egui::Label::new(RichText::new("前级").size(11.5).color(p.text_secondary)),
                            );
                            let mut pre = eq.preamp_db;
                            if h_slider(ui, &mut pre, -12.0, 12.0, 112.0, &p, p.accent).changed() {
                                eq.preamp_db = (pre * 2.0).round() / 2.0;
                                eq_changed = true;
                            }
                            if drag_f32(ui, &mut eq.preamp_db, -12.0..=12.0, 0.5, " dB", 1, 64.0)
                                .changed()
                            {
                                eq.preamp_db = (eq.preamp_db * 2.0).round() / 2.0;
                                eq_changed = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 1.0;
                            for i in 0..10 {
                                ui.allocate_ui_with_layout(
                                    vec2(27.0, 84.0),
                                    egui::Layout::top_down(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.set_width(27.0);
                                        let mut v = eq.bands_db[i];
                                        let dresp = band_drag(ui, &mut v, 26.0);
                                        let fresp = eq_fader(ui, &mut v, &p, 52.0);
                                        if dresp.changed() || fresp.changed() {
                                            eq.bands_db[i] = v;
                                            if !eq.enabled {
                                                eq.enabled = true;
                                            }
                                            eq_changed = true;
                                        }
                                        ui.label(
                                            RichText::new(EQ_LABELS[i])
                                                .size(9.5)
                                                .color(p.text_tertiary),
                                        );
                                    },
                                );
                            }
                        });
                    });
                });
            });

        if lim_changed {
            self.data.settings.auto_limit = lim_enabled;
            self.data.settings.limit_threshold_db = lim_db.clamp(-12.0, 0.0);
            self.sync_limiter();
            self.mark_dirty();
        }
        if duck_changed {
            self.data.settings.auto_duck = duck_enabled;
            self.data.settings.duck_amount = duck_amount.clamp(0.0, 1.0);
            self.sync_duck();
            self.mark_dirty();
        }
        if duck_mode_changed {
            self.data.settings.duck_mode = duck_mode;
            if duck_mode == DuckMode::Hold {
                self.manual_duck = false;
                self.duck_button_held = false;
            }
            self.mark_dirty();
        }
        if eq_changed {
            self.data.settings.master_eq = eq;
            self.sync_master_eq();
            self.mark_dirty();
        }
    }
}
