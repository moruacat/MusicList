//! 项目模式右侧音效板面板：分页网格（3×3）/ cue 列表视图、触发模式、状态显示与分页命名

use crate::app::i18n::trf;
use crate::app::i18n::tr;
use crate::app::theme::Palette;
use crate::app::widgets::*;
use crate::app::{AddTarget, DialogAction, DragSource, MusicListApp};
use crate::audio::engine::SfxStatus;
use crate::model::{
    CueColor, Program, SfxRoute, SfxTriggerMode, TrackItem, EQ_LABELS, EQ_PRESETS,
};
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Layout, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, Ui,
};

/// 每页音效数量（3×3，对应数字键 1-9）
pub const SB_PER_PAGE: usize = 9;

enum SbPanelAction {
    AddFiles,
    AddFolder,
    StopAll,
    PrevPage,
    NextPage,
    Trigger(u64),
    Stop(u64),
    HoldStart(u64),
    HoldEnd(u64),
    Select(u64),
    Rename(u64),
    Delete(u64),
    DragStart(u64),
    SetGridView,
    SetListView,
    RenamePage(usize),
    EditPageNotes(usize),
    SetPageColor(usize, CueColor),
    ToggleSelect(u64),
    SelectAllVisible(Vec<u64>),
    ClearSelect,
    SetTrigger(u64, SfxTriggerMode),
    SetRoute(u64, SfxRoute),
    BatchSetMode(SfxTriggerMode),
    BatchSetRoute(SfxRoute),
    BatchSetColor(CueColor),
    BatchGain(f32),
}

fn cue_color_egui(c: CueColor) -> Option<Color32> {
    c.rgb().map(|(r, g, b)| Color32::from_rgb(r, g, b))
}

fn fmt_remain(sec: f64) -> String {
    let sec = sec.max(0.0);
    if sec >= 60.0 {
        let m = (sec / 60.0).floor() as u64;
        let s = (sec % 60.0).floor() as u64;
        format!("{m}:{s:02}")
    } else {
        format!("{sec:.1}s")
    }
}

fn cue_dot(ui: &mut Ui, color: CueColor, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
    let painter = ui.painter();
    match cue_color_egui(color) {
        Some(c) => {
            painter.circle_filled(rect.center(), 4.0, c);
        }
        None => {
            painter.circle_stroke(
                rect.center(),
                3.5,
                Stroke::new(1.0_f32, p.text_tertiary),
            );
        }
    }
}

fn color_swatch(ui: &mut Ui, color: CueColor, p: &Palette, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let painter = ui.painter();
    match cue_color_egui(color) {
        Some(c) => {
            painter.circle_filled(rect.center(), size * 0.32, c);
        }
        None => {
            painter.circle_stroke(
                rect.center(),
                size * 0.28,
                Stroke::new(1.0_f32, p.text_tertiary),
            );
        }
    }
    if resp.hovered() {
        painter.circle_stroke(rect.center(), size * 0.44, Stroke::new(1.0_f32, p.accent));
    }
    resp
}

fn soundboard_button(
    ui: &mut Ui,
    p: &Palette,
    item: &TrackItem,
    slot_label: usize,
    status: Option<&SfxStatus>,
    selected: bool,
    actions: &mut Vec<SbPanelAction>,
) -> (Response, Rect) {
    let (rect, resp) = ui.allocate_exact_size(vec2(94.0, 60.0), Sense::click_and_drag());
    let playing = status.map(|s| !s.fading).unwrap_or(false);
    let fading = status.map(|s| s.fading).unwrap_or(false);
    let active = playing || fading;
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let dragging = resp.dragged();
    let painter = ui.painter();
    let radius = CornerRadius::same(8);
    let bg = if playing {
        p.selection
    } else if fading || pressed || dragging {
        p.pressed
    } else if hovered {
        p.tile_hover
    } else {
        p.tile_bg
    };
    painter.rect_filled(rect, radius, bg);

    let cue_col = cue_color_egui(item.cue_color);
    if let Some(cc) = cue_col {
        let stripe = Rect::from_min_max(
            pos2(rect.left() + 6.0, rect.top() + 1.0),
            pos2(rect.right() - 6.0, rect.top() + 4.0),
        );
        painter.rect_filled(stripe, CornerRadius::same(2), cc);
    }
    let border = if active || selected || dragging {
        cue_col.unwrap_or(p.accent)
    } else if let Some(cc) = cue_col {
        cc.gamma_multiply(0.55)
    } else {
        p.border
    };
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(
            if active || selected || dragging {
                1.5_f32
            } else {
                1.0_f32
            },
            border,
        ),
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
    let badge = Rect::from_min_size(pos2(rect.left() + 15.0, rect.top() + 7.0), vec2(15.0, 14.0));
    painter.rect_filled(
        badge,
        CornerRadius::same(3),
        if active { p.accent } else { p.pressed },
    );
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        format!("{slot_label}"),
        FontId::proportional(9.5),
        if active { p.accent_text } else { p.text_secondary },
    );

    let mode = item.effective_sfx_trigger();
    painter.text(
        pos2(rect.right() - 5.0, rect.top() + 6.0),
        Align2::RIGHT_TOP,
        mode.short(),
        FontId::proportional(8.5),
        if active { p.accent } else { p.text_tertiary },
    );

    // 名称（最多两行，超出裁剪）
    let title_color = if active { p.accent } else { p.text };
    let text_rect = Rect::from_min_max(
        pos2(rect.left() + 33.0, rect.top() + 6.0),
        pos2(rect.right() - 26.0, rect.bottom() - 15.0),
    );
    let clipped = painter.with_clip_rect(text_rect);
    let g = clipped.layout(
        item.title.clone(),
        FontId::proportional(12.0),
        title_color,
        54.0,
    );
    clipped.galley(pos2(text_rect.left(), rect.top() + 7.0), g, title_color);

    // 底部信息 / 播放状态、进度条与剩余时间
    if let Some(st) = status {
        let bar = Rect::from_min_max(
            pos2(rect.left() + 15.0, rect.bottom() - 8.0),
            pos2(rect.right() - 8.0, rect.bottom() - 5.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), p.pressed);
        let fill = Rect::from_min_max(
            bar.min,
            pos2(
                bar.left() + bar.width() * st.progress.clamp(0.0, 1.0),
                bar.max.y,
            ),
        );
        let bar_col = if st.fading { p.warning } else { p.accent };
        painter.rect_filled(fill, CornerRadius::same(2), bar_col);
        let label = if st.fading {
            trf("淡出 {}", &[&fmt_remain(st.remaining_sec)])
        } else if st.looping {
            trf("循环 {}", &[&fmt_remain(st.remaining_sec)])
        } else {
            trf("剩余 {}", &[&fmt_remain(st.remaining_sec)])
        };
        painter.text(
            pos2(rect.left() + 15.0, rect.bottom() - 14.0),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(9.5),
            bar_col,
        );
        if item.sfx_route != SfxRoute::Sfx {
            painter.text(
                pos2(rect.right() - 5.0, rect.bottom() - 14.0),
                Align2::RIGHT_CENTER,
                format!("→{}", item.sfx_route.short()),
                FontId::proportional(8.5),
                p.accent,
            );
        }
    } else {
        let info = if mode == SfxTriggerMode::FadeStop {
            "停止类 Cue".to_string()
        } else if item.loop_track && mode == SfxTriggerMode::Once {
            trf("循环 · {}", &[&fmt_db(item.gain_db)])
        } else {
            format!("{} · {}", mode.short(), fmt_db(item.gain_db))
        };
        painter.text(
            pos2(rect.left() + 15.0, rect.bottom() - 14.0),
            Align2::LEFT_CENTER,
            info,
            FontId::proportional(9.5),
            p.text_tertiary,
        );
        if item.sfx_route != SfxRoute::Sfx {
            painter.text(
                pos2(rect.right() - 5.0, rect.bottom() - 14.0),
                Align2::RIGHT_CENTER,
                format!("→{}", item.sfx_route.short()),
                FontId::proportional(8.5),
                p.accent,
            );
        }
    }
    if !item.cue_notes.trim().is_empty() {
        painter.circle_filled(pos2(rect.right() - 6.0, rect.bottom() - 14.0), 1.8, p.warning);
    }

    let mut tip = format!(
        "{}\n触发模式：{} — {}\n输出路由：{}{}",
        item.title,
        mode.label(),
        mode.hint(),
        item.sfx_route.label(),
        if item.cue_notes.trim().is_empty() {
            String::new()
        } else {
            trf("\n备注：{}", &[&item.cue_notes.trim()])
        }
    );
    if mode == SfxTriggerMode::Hold {
        tip.push_str("\n（按住鼠标或对应数字键播放，松开停止）");
    }
    let resp = resp.on_hover_text(tip);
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
                &tr("音效板"),
                &tr("选择或创建一个节目后，这里会显示该节目的音效板"),
                &p,
            );
            return;
        };
        let pid = self.selected_project.unwrap_or(0);
        let gid = program.id;
        let total = program.soundboard.len();
        let slot_count = program.soundboard_slot_count();
        // 始终保留一个尾部空白页，便于把音效拖到新的一页
        let _ = slot_count;
        let pages = program.soundboard_page_count();
        if self.sb_page >= pages {
            self.sb_page = pages - 1;
        }
        let page = self.sb_page;
        let start_idx = page * SB_PER_PAGE;
        let mut actions: Vec<SbPanelAction> = Vec::new();

        // 鼠标滚轮翻页（网格视图下指针位于音效板面板内）
        if !self.sb_view_list && ui.rect_contains_pointer(panel_rect) {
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
            ui.label(RichText::new(tr("音效板")).size(15.0).strong().color(p.text));
            ui.label(
                RichText::new(trf("{} 个", &[&total]))
                    .size(11.5)
                    .color(p.text_tertiary),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(10.0);
                if btn_small(ui, &tr("停止全部"), &p).clicked() {
                    actions.push(SbPanelAction::StopAll);
                }
                let next = icon_button(ui, Icon::ChevronDown, 24.0, &p, false, "下一页（PageDown / ↓ / 滚轮下）");
                ui.label(
                    RichText::new(format!("{}/{}", page + 1, pages))
                        .size(12.0)
                        .color(p.text_secondary)
                        .monospace(),
                );
                let prev = icon_button(ui, Icon::ChevronUp, 24.0, &p, false, "上一页（PageUp / ↑ / 滚轮上）");
                if prev.clicked() {
                    actions.push(SbPanelAction::PrevPage);
                }
                if next.clicked() {
                    actions.push(SbPanelAction::NextPage);
                }
            });
        });
        ui.add_space(4.0);
        // 分页名称 / 颜色 + 视图切换
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            let page_color = program.page_color(page);
            let swatch = color_swatch(ui, page_color, &p, 15.0).on_hover_text(&tr("页面颜色（单击循环切换，右键选择）"));
            if swatch.clicked() {
                let all = CueColor::ALL;
                let idx = all.iter().position(|c| *c == page_color).unwrap_or(0);
                actions.push(SbPanelAction::SetPageColor(page, all[(idx + 1) % all.len()]));
            }
            swatch.context_menu(|ui| {
                for c in CueColor::ALL {
                    let label = if c == CueColor::None {
                        "无颜色".to_string()
                    } else {
                        c.label().to_string()
                    };
                    if ui.button(label).clicked() {
                        actions.push(SbPanelAction::SetPageColor(page, c));
                        ui.close_menu();
                    }
                }
            });
            let page_name = program.page_name(page);
            let name_resp = ui
                .add(
                    egui::Label::new(
                        RichText::new(page_name)
                            .size(12.5)
                            .strong()
                            .color(p.text),
                    )
                    .sense(Sense::click()),
                )
                .on_hover_text(&tr("单击重命名本页；右键编辑备注 / 颜色"));
            if name_resp.clicked() {
                actions.push(SbPanelAction::RenamePage(page));
            }
            let notes = program.page_notes(page).to_string();
            name_resp.context_menu(|ui| {
                if ui.button(tr("重命名分页…")).clicked() {
                    actions.push(SbPanelAction::RenamePage(page));
                    ui.close_menu();
                }
                if ui.button(tr("编辑分页备注…")).clicked() {
                    actions.push(SbPanelAction::EditPageNotes(page));
                    ui.close_menu();
                }
                ui.separator();
                for c in CueColor::ALL {
                    let label = if c == CueColor::None {
                        "颜色：无".to_string()
                    } else {
                        trf("颜色：{}", &[&c.label()])
                    };
                    if ui.button(label).clicked() {
                        actions.push(SbPanelAction::SetPageColor(page, c));
                        ui.close_menu();
                    }
                }
            });
            if !notes.trim().is_empty() {
                ui.label(
                    RichText::new(format!("· {}", notes.trim()))
                        .size(10.5)
                        .color(p.text_tertiary),
                )
                .on_hover_text(trf("本页备注：{}", &[&notes.trim()]));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(10.0);
                if ui
                    .selectable_label(self.sb_view_list, RichText::new(tr("列表")).size(11.0))
                    .on_hover_text(&tr("cue 列表视图：搜索、筛选、批量编辑"))
                    .clicked()
                {
                    actions.push(SbPanelAction::SetListView);
                }
                if ui
                    .selectable_label(!self.sb_view_list, RichText::new(tr("网格")).size(11.0))
                    .clicked()
                {
                    actions.push(SbPanelAction::SetGridView);
                }
            });
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            if btn_small(ui, &tr("＋ 添加音效"), &p).clicked() {
                actions.push(SbPanelAction::AddFiles);
            }
            if btn_small(ui, &tr("添加文件夹"), &p).clicked() {
                actions.push(SbPanelAction::AddFolder);
            }
        });
        ui.add_space(6.0);
        hline(ui, &p);
        ui.add_space(6.0);

        if self.sb_view_list {
            self.soundboard_grid_rect = Rect::NOTHING;
            self.soundboard_slot_rects.clear();
            self.ui_soundboard_list(ui, &p, &program, &mut actions);
        } else {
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
                                    let status = self.disp_sfx_status(item.id);
                                    let selected = self.selected_item == Some(item.id);
                                    let mode = item.effective_sfx_trigger();
                                    let held = self.sb_hold_mouse.contains(&item.id);
                                    let (resp, rect) = soundboard_button(
                                        ui,
                                        &p,
                                        item,
                                        local + 1,
                                        status,
                                        selected,
                                        &mut actions,
                                    );
                                    slot_rects.push((abs_slot, rect));
                                    if mode == SfxTriggerMode::Hold {
                                        let down = resp.is_pointer_button_down_on();
                                        if down && !held {
                                            actions.push(SbPanelAction::HoldStart(item.id));
                                        } else if !down && held {
                                            actions.push(SbPanelAction::HoldEnd(item.id));
                                        }
                                    } else if resp.clicked() {
                                        actions.push(SbPanelAction::Select(item.id));
                                        actions.push(SbPanelAction::Trigger(item.id));
                                    }
                                    resp.context_menu(|ui| {
                                        if mode != SfxTriggerMode::Hold {
                                            if ui.button(tr("触发")).clicked() {
                                                actions.push(SbPanelAction::Trigger(item.id));
                                                ui.close_menu();
                                            }
                                        }
                                        if status.is_some() {
                                            if ui.button(tr("停止（淡出）")).clicked() {
                                                actions.push(SbPanelAction::Stop(item.id));
                                                ui.close_menu();
                                            }
                                        }
                                        if ui.button(tr("编辑属性")).clicked() {
                                            actions.push(SbPanelAction::Select(item.id));
                                            ui.close_menu();
                                        }
                                        if ui.button(tr("重命名")).clicked() {
                                            actions.push(SbPanelAction::Rename(item.id));
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        if ui.button(tr("删除")).clicked() {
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
                let full = "音效板是空的：点击「添加音效」，或把音频文件 / 曲目拖到任意格子";
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    ui.add(
                        egui::Label::new(RichText::new(full).size(11.0).color(p.text_tertiary))
                            .truncate()
                            .sense(egui::Sense::hover()),
                    )
                    .on_hover_text(full);
                });
            }
            ui.add_space(8.0);
            let hint = if self.data.settings.sfx_keys_enabled {
                "1-9 触发当前页 · ↑↓/PageUp/PageDown/滚轮翻页 · 点击格子在下方属性中改模式/颜色/备注"
            } else {
                "↑↓/PageUp/PageDown 或滚轮翻页 · 数字键触发已在设置中关闭"
            };
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.add(
                    egui::Label::new(RichText::new(hint).size(10.5).color(p.text_tertiary))
                        .truncate()
                        .sense(egui::Sense::hover()),
                )
                .on_hover_text(hint);
            });
        }

        // 音效板可拖放区域仅包含音效板本身（不含下方的项目总控面板）；列表视图不接受槽位落放
        self.soundboard_rect = if self.sb_view_list {
            Rect::NOTHING
        } else {
            Rect::from_min_max(
                panel_rect.min,
                egui::pos2(panel_rect.right(), ui.cursor().top().min(panel_rect.bottom())),
            )
        };

        for a in actions {
            // 演出锁定：仅允许触发 / 停止 / 翻页 / 选择，其余编辑动作拦截
            if self.is_locked()
                && !matches!(
                    a,
                    SbPanelAction::Trigger(_)
                        | SbPanelAction::Stop(_)
                        | SbPanelAction::HoldStart(_)
                        | SbPanelAction::HoldEnd(_)
                        | SbPanelAction::StopAll
                        | SbPanelAction::Select(_)
                        | SbPanelAction::PrevPage
                        | SbPanelAction::NextPage
                        | SbPanelAction::SetGridView
                        | SbPanelAction::SetListView
                        | SbPanelAction::ToggleSelect(_)
                        | SbPanelAction::ClearSelect
                )
            {
                self.block_edit("音效编辑");
                continue;
            }
            match a {
                SbPanelAction::AddFiles => self.pick_files(AddTarget::Soundboard),
                SbPanelAction::AddFolder => self.pick_folder(AddTarget::Soundboard),
                SbPanelAction::StopAll => self.stop_all_sfx_items(),
                SbPanelAction::PrevPage => self.sfx_page(-1),
                SbPanelAction::NextPage => self.sfx_page(1),
                SbPanelAction::Trigger(id) => self.trigger_sfx_item(id),
                SbPanelAction::Stop(id) => self.stop_sfx_item(id),
                SbPanelAction::HoldStart(id) => {
                    if self.sb_hold_mouse.insert(id) {
                        self.select_single(id);
                        self.trigger_sfx_item(id);
                    }
                }
                SbPanelAction::HoldEnd(id) => {
                    self.sb_hold_mouse.remove(&id);
                    self.release_sfx_item(id);
                }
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
                    self.stop_sfx_item(id);
                    self.sb_hold_mouse.remove(&id);
                    self.sb_hold_keys.remove(&id);
                    self.sb_selected.remove(&id);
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
                SbPanelAction::SetGridView => {
                    self.sb_view_list = false;
                }
                SbPanelAction::SetListView => {
                    self.sb_view_list = true;
                    self.sb_selected.clear();
                }
                SbPanelAction::RenamePage(pg) => {
                    let current = self
                        .current_program()
                        .map(|g| {
                            g.soundboard_pages
                                .get(pg)
                                .map(|x| x.name.clone())
                                .unwrap_or_default()
                        })
                        .unwrap_or_default();
                    if let (Some(sp), Some(sg)) = (self.selected_project, self.selected_program) {
                        self.open_input_dialog(
                            "重命名音效页",
                            "输入分页名称（留空使用默认「第 N 页」）",
                            &current,
                            DialogAction::RenameSfxPage {
                                project_id: sp,
                                program_id: sg,
                                page: pg,
                            },
                        );
                    }
                }
                SbPanelAction::EditPageNotes(pg) => {
                    let current = self
                        .current_program()
                        .map(|g| g.page_notes(pg).to_string())
                        .unwrap_or_default();
                    if let (Some(sp), Some(sg)) = (self.selected_project, self.selected_program) {
                        self.open_input_dialog(
                            "编辑分页备注",
                            "本页备注（主持提示 / 使用说明）",
                            &current,
                            DialogAction::EditSfxPageNotes {
                                project_id: sp,
                                program_id: sg,
                                page: pg,
                            },
                        );
                    }
                }
                SbPanelAction::SetPageColor(pg, c) => {
                    if let (Some(sp), Some(sg)) = (self.selected_project, self.selected_program) {
                        if let Some(prog) = self.data.program_mut(sp, sg) {
                            prog.page_mut(pg).color = c;
                        }
                        self.mark_dirty();
                    }
                }
                SbPanelAction::ToggleSelect(id) => {
                    if !self.sb_selected.remove(&id) {
                        self.sb_selected.insert(id);
                    }
                }
                SbPanelAction::SelectAllVisible(ids) => {
                    self.sb_selected.extend(ids);
                }
                SbPanelAction::ClearSelect => {
                    self.sb_selected.clear();
                }
                SbPanelAction::SetTrigger(id, mode) => {
                    self.update_sfx_item(id, |t| t.set_sfx_trigger(mode));
                }
                SbPanelAction::SetRoute(id, route) => {
                    self.update_sfx_item(id, |t| t.sfx_route = route);
                }
                SbPanelAction::BatchSetMode(mode) => {
                    self.batch_update_sfx(|t| t.set_sfx_trigger(mode));
                }
                SbPanelAction::BatchSetRoute(route) => {
                    self.batch_update_sfx(|t| t.sfx_route = route);
                }
                SbPanelAction::BatchSetColor(c) => {
                    self.batch_update_sfx(|t| t.cue_color = c);
                }
                SbPanelAction::BatchGain(delta) => {
                    self.batch_update_sfx(|t| {
                        if delta.is_nan() {
                            t.gain_db = 0.0;
                        } else {
                            t.gain_db =
                                ((t.gain_db + delta).clamp(-24.0, 12.0) * 10.0).round() / 10.0;
                        }
                    });
                }
            }
        }
    }

    /// 查找正在播放/淡出的音效状态（优先非淡出）
    fn disp_sfx_status(&self, id: u64) -> Option<&SfxStatus> {
        self.sfx_states
            .iter()
            .find(|s| s.id == id && !s.fading)
            .or_else(|| self.sfx_states.iter().find(|s| s.id == id))
    }

    /// cue 列表视图：按页/槽位列出声效，可搜索、筛选、批量编辑与直接改触发模式/路由
    fn ui_soundboard_list(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        program: &Program,
        actions: &mut Vec<SbPanelAction>,
    ) {
        // 搜索 + 模式筛选 + 仅播放
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            let w = (ui.available_width() - 96.0).max(100.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.sb_search)
                    .hint_text(&tr("搜索名称 / 备注 / 模式"))
                    .desired_width(w),
            );
            if ui
                .selectable_label(self.sb_playing_only, RichText::new(tr("仅播放")).size(10.5))
                .on_hover_text(&tr("只显示正在播放或淡出中的 Cue"))
                .clicked()
            {
                self.sb_playing_only = !self.sb_playing_only;
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            let cur_label = self
                .sb_filter_mode
                .map(|m| m.label())
                .unwrap_or("全部模式");
            egui::ComboBox::from_id_salt("sb_filter_mode")
                .selected_text(RichText::new(cur_label).size(11.0))
                .width(104.0)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(self.sb_filter_mode.is_none(), "全部模式").clicked() {
                        self.sb_filter_mode = None;
                    }
                    for m in SfxTriggerMode::ALL {
                        if ui
                            .selectable_label(self.sb_filter_mode == Some(m), m.label())
                            .on_hover_text(m.hint())
                            .clicked()
                        {
                            self.sb_filter_mode = Some(m);
                        }
                    }
                });
            if !self.sb_search.is_empty() || self.sb_filter_mode.is_some() || self.sb_playing_only {
                if btn_small(ui, &tr("清除筛选"), p).clicked() {
                    self.sb_search.clear();
                    self.sb_filter_mode = None;
                    self.sb_playing_only = false;
                }
            }
        });
        ui.add_space(4.0);

        // 全部 cue（按绝对槽位排序），并应用搜索 / 筛选
        let mut cues: Vec<(usize, &TrackItem)> = program
            .soundboard
            .iter()
            .filter_map(|t| t.soundboard_slot.map(|s| (s, t)))
            .collect();
        cues.sort_by_key(|(s, _)| *s);
        let query = self.sb_search.trim().to_lowercase();
        let visible: Vec<(usize, &TrackItem)> = cues
            .into_iter()
            .filter(|(slot, t)| {
                let pg = *slot / SB_PER_PAGE;
                let local = *slot % SB_PER_PAGE + 1;
                let mode = t.effective_sfx_trigger();
                if let Some(f) = self.sb_filter_mode {
                    if mode != f {
                        return false;
                    }
                }
                if self.sb_playing_only && self.disp_sfx_status(t.id).is_none() {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                let haystack = format!(
                    "{} {} {} {} {} {}-{}",
                    t.title,
                    t.cue_notes,
                    mode.label(),
                    mode.short(),
                    program.page_name(pg),
                    pg + 1,
                    local
                )
                .to_lowercase();
                haystack.contains(&query)
            })
            .collect();
        let visible_ids: Vec<u64> = visible.iter().map(|(_, t)| t.id).collect();

        // 批量编辑栏
        if !self.sb_selected.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.label(
                    RichText::new(trf("已选 {} 项", &[&self.sb_selected.len()]))
                        .size(11.0)
                        .color(p.accent),
                );
                egui::ComboBox::from_id_salt("sb_batch_ops")
                    .selected_text(RichText::new(tr("批量操作")).size(11.0))
                    .width(94.0)
                    .show_ui(ui, |ui| {
                        for m in SfxTriggerMode::ALL {
                            if ui
                                .selectable_label(false, trf("触发模式 → {}", &[&m.label()]))
                                .clicked()
                            {
                                actions.push(SbPanelAction::BatchSetMode(m));
                            }
                        }
                        ui.separator();
                        for r in SfxRoute::ALL {
                            if ui
                                .selectable_label(false, trf("路由 → {}", &[&r.label()]))
                                .clicked()
                            {
                                actions.push(SbPanelAction::BatchSetRoute(r));
                            }
                        }
                        ui.separator();
                        for c in CueColor::ALL {
                            if ui
                                .selectable_label(false, trf("颜色 → {}", &[&c.label()]))
                                .clicked()
                            {
                                actions.push(SbPanelAction::BatchSetColor(c));
                            }
                        }
                        ui.separator();
                        if ui.button(tr("增益 +1 dB")).clicked() {
                            actions.push(SbPanelAction::BatchGain(1.0));
                        }
                        if ui.button(tr("增益 -1 dB")).clicked() {
                            actions.push(SbPanelAction::BatchGain(-1.0));
                        }
                        if ui.button(tr("增益归零")).clicked() {
                            actions.push(SbPanelAction::BatchGain(f32::NAN));
                        }
                        ui.separator();
                        if ui.button(tr("全选当前筛选")).clicked() {
                            actions.push(SbPanelAction::SelectAllVisible(visible_ids.clone()));
                        }
                        if ui.button(tr("清除选择")).clicked() {
                            actions.push(SbPanelAction::ClearSelect);
                        }
                    });
                if btn_small(ui, &tr("全选"), p).on_hover_text(&tr("全选当前筛选结果")).clicked() {
                    actions.push(SbPanelAction::SelectAllVisible(visible_ids.clone()));
                }
                if btn_small(ui, &tr("清除"), p).clicked() {
                    actions.push(SbPanelAction::ClearSelect);
                }
            });
            ui.add_space(4.0);
            hline(ui, p);
        }

        let list_h = (ui.available_height() - 40.0).clamp(120.0, 380.0);
        if visible.is_empty() {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.label(
                    RichText::new(if program.soundboard.is_empty() {
                        "音效板暂无 Cue，点击「＋ 添加音效」或切换到网格视图拖入音频"
                    } else {
                        "没有符合当前搜索 / 筛选条件的 Cue"
                    })
                    .size(11.0)
                    .color(p.text_tertiary),
                );
            });
            ui.add_space(8.0);
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("sb_list_scroll")
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                scroll_pad_top(ui);
                for (slot, item) in &visible {
                    let id = item.id;
                    let pg = *slot / SB_PER_PAGE;
                    let local = *slot % SB_PER_PAGE + 1;
                    let mode = item.effective_sfx_trigger();
                    let status = self.disp_sfx_status(id).copied();
                    let playing = status.map(|s| !s.fading).unwrap_or(false);
                    let fading = status.map(|s| s.fading).unwrap_or(false);
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        let mut checked = self.sb_selected.contains(&id);
                        if ui
                            .add(egui::Checkbox::without_text(&mut checked))
                            .changed()
                        {
                            actions.push(SbPanelAction::ToggleSelect(id));
                        }
                        cue_dot(ui, item.cue_color, p);
                        ui.label(
                            RichText::new(format!("{}-{}", pg + 1, local))
                                .size(10.5)
                                .monospace()
                                .color(p.text_tertiary),
                        )
                        .on_hover_text(format!(
                            "{} · 第 {} 页「{}」第 {} 格",
                            program.page_name(pg),
                            pg + 1,
                            program.page_name(pg),
                            local
                        ));
                        let title_color = if playing {
                            p.accent
                        } else if fading {
                            p.warning
                        } else {
                            p.text
                        };
                        let title = ui
                            .selectable_label(
                                self.selected_item == Some(id),
                                RichText::new(&item.title).size(12.0).color(title_color),
                            )
                            .on_hover_text(if item.cue_notes.trim().is_empty() {
                                format!("{} · {}", item.title, mode.label())
                            } else {
                                format!(
                                    "{} · {}\n备注：{}",
                                    item.title,
                                    mode.label(),
                                    item.cue_notes.trim()
                                )
                            });
                        if title.clicked() {
                            actions.push(SbPanelAction::Select(id));
                        }
                        let status_txt = match status {
                            Some(st) if st.fading => trf("淡出 {}", &[&fmt_remain(st.remaining_sec)]),
                            Some(st) if st.looping => trf("循环 {}", &[&fmt_remain(st.remaining_sec)]),
                            Some(st) => trf("剩余 {}", &[&fmt_remain(st.remaining_sec)]),
                            None => String::new(),
                        };
                        if !status_txt.is_empty() {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new(status_txt)
                                        .size(10.0)
                                        .color(if fading { p.warning } else { p.accent }),
                                );
                            });
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(30.0);
                        egui::ComboBox::from_id_salt(("sb_row_mode", id))
                            .selected_text(RichText::new(mode.short()).size(10.5))
                            .width(58.0)
                            .show_ui(ui, |ui| {
                                for m in SfxTriggerMode::ALL {
                                    if ui
                                        .selectable_label(mode == m, m.label())
                                        .on_hover_text(m.hint())
                                        .clicked()
                                    {
                                        actions.push(SbPanelAction::SetTrigger(id, m));
                                    }
                                }
                            })
                            .response
                            .on_hover_text(mode.hint());
                        egui::ComboBox::from_id_salt(("sb_row_route", id))
                            .selected_text(RichText::new(item.sfx_route.short()).size(10.5))
                            .width(52.0)
                            .show_ui(ui, |ui| {
                                for r in SfxRoute::ALL {
                                    if ui
                                        .selectable_label(item.sfx_route == r, r.label())
                                        .clicked()
                                    {
                                        actions.push(SbPanelAction::SetRoute(id, r));
                                    }
                                }
                            });
                        ui.label(
                            RichText::new(fmt_db(item.gain_db))
                                .size(10.0)
                                .color(p.text_tertiary),
                        );
                        if playing || fading {
                            if btn_small(ui, &tr("■ 停止"), p).clicked() {
                                actions.push(SbPanelAction::Stop(id));
                            }
                        } else if btn_small(ui, &tr("▶ 触发"), p).clicked() {
                            actions.push(SbPanelAction::Trigger(id));
                        }
                    });
                    ui.add_space(4.0);
                    let w = ui.available_width();
                    let (sep_rect, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
                    ui.painter().rect_filled(
                        Rect::from_min_max(
                            pos2(sep_rect.left() + 12.0, sep_rect.top()),
                            pos2(sep_rect.right() - 10.0, sep_rect.top() + 1.0),
                        ),
                        0,
                        p.divider,
                    );
                }
                scroll_bottom_pad(ui);
            });
    }

    /// 修改单个音效条目（属性、触发模式、颜色、路由）并同步正在播放的引擎参数
    fn update_sfx_item(&mut self, id: u64, f: impl FnOnce(&mut TrackItem)) {
        let Some(item) = self.data.find_track_mut(id) else {
            return;
        };
        f(item);
        let item = item.clone();
        self.mark_dirty();
        self.controller
            .on_item_edited(self.engine.as_ref(), &self.data, &item, false);
    }

    /// 批量修改已勾选的音效条目
    fn batch_update_sfx(&mut self, f: impl Fn(&mut TrackItem)) {
        let mut ids: Vec<u64> = self.sb_selected.iter().copied().collect();
        ids.retain(|id| self.data.is_sfx(*id));
        if ids.is_empty() {
            return;
        }
        let mut updated: Vec<TrackItem> = Vec::new();
        for id in ids {
            if let Some(t) = self.data.find_track_mut(id) {
                f(t);
                updated.push(t.clone());
            }
        }
        self.mark_dirty();
        for item in updated {
            self.controller
                .on_item_edited(self.engine.as_ref(), &self.data, &item, false);
        }
    }

    /// 音效 Cue 属性编辑区（属性面板「属性」选项卡内、音效被选中时显示）
    pub fn ui_cue_controls(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        item: &mut TrackItem,
        dirty: &mut bool,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                RichText::new(tr("音效 Cue"))
                    .size(11.5)
                    .strong()
                    .color(p.accent),
            );
            // 触发模式
            let mode = item.effective_sfx_trigger();
            let mut new_mode = mode;
            egui::ComboBox::from_id_salt(("cue_trigger_mode", item.id))
                .selected_text(RichText::new(mode.label()).size(11.5))
                .width(108.0)
                .show_ui(ui, |ui| {
                    for m in SfxTriggerMode::ALL {
                        if ui
                            .selectable_label(mode == m, m.label())
                            .on_hover_text(m.hint())
                            .clicked()
                        {
                            new_mode = m;
                        }
                    }
                })
                .response
                .on_hover_text(trf("触发模式：{}", &[&mode.hint()]));
            if new_mode != mode {
                item.set_sfx_trigger(new_mode);
                *dirty = true;
            }
            // 输出路由
            let mut route = item.sfx_route;
            let old_route = route;
            egui::ComboBox::from_id_salt(("cue_route", item.id))
                .selected_text(RichText::new(route.label()).size(11.5))
                .width(86.0)
                .show_ui(ui, |ui| {
                    for r in SfxRoute::ALL {
                        if ui.selectable_label(route == r, r.label()).clicked() {
                            route = r;
                        }
                    }
                })
                .response
                .on_hover_text(&tr("输出路由：混入音效通道，或跟随音乐通道的音量与闪避"));
            if route != old_route {
                item.sfx_route = route;
                *dirty = true;
            }
            // 颜色
            ui.label(RichText::new(tr("颜色")).size(11.0).color(p.text_secondary));
            for c in CueColor::ALL {
                let resp = ui
                    .allocate_exact_size(vec2(16.0, 16.0), Sense::click())
                    .1
                    .on_hover_text(c.label());
                let r = resp.rect;
                let painter = ui.painter();
                match cue_color_egui(c) {
                    Some(col) => {
                        painter.circle_filled(r.center(), if item.cue_color == c { 6.5 } else { 5.0 }, col);
                    }
                    None => {
                        painter.circle_stroke(
                            r.center(),
                            5.0,
                            Stroke::new(1.0_f32, p.text_tertiary),
                        );
                    }
                }
                if item.cue_color == c {
                    painter.circle_stroke(
                        r.center(),
                        7.5,
                        Stroke::new(1.5_f32, p.accent),
                    );
                }
                if resp.clicked() && item.cue_color != c {
                    item.cue_color = c;
                    *dirty = true;
                }
            }
            // 备注
            ui.label(RichText::new(tr("备注")).size(11.0).color(p.text_secondary));
            let notes_resp = ui.add(
                egui::TextEdit::singleline(&mut item.cue_notes)
                    .hint_text(&tr("主持提示 / 使用说明"))
                    .desired_width(170.0),
            );
            if notes_resp.changed() {
                *dirty = true;
            }
            notes_resp.on_hover_text(&tr("Cue 备注会显示在列表视图与悬停提示中"));
        });
    }

    /// 项目模式右侧音效板下方：项目属性（总均衡器 / 自动压制限幅 / 音效压低音乐）
    pub fn ui_project_audio_controls(&mut self, ui: &mut Ui) {
        let p = self.p;
        ui.add_space(4.0);
        hline(ui, &p);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.label(RichText::new(tr("项目属性 · 总控")).size(13.0).strong().color(p.text));
            ui.label(
                RichText::new(tr("均衡 / 压制 / 闪避"))
                    .size(11.0)
                    .color(p.text_tertiary),
            );
        });
        ui.add_space(4.0);

        let mut lim_enabled = self.data.settings.auto_limit;
        let mut lim_db = self.data.settings.limit_threshold_db;
        let mut duck_enabled = self.data.settings.auto_duck;
        let mut duck_amount = self.data.settings.duck_amount;
        let mut eq = self.data.settings.master_eq.clone();
        let mut lim_changed = false;
        let mut duck_changed = false;
        let mut eq_changed = false;

        let avail_h = ui.available_height().max(80.0);
        egui::ScrollArea::vertical()
            .id_salt("project_audio_controls")
            .max_height(avail_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                scroll_pad_top(ui);
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.set_width((ui.available_width() - 12.0).max(200.0));
                        // 自动压制（限幅）
                        if toggle(ui, &mut lim_enabled, &tr("自动压制（音量过大时限制）"), &p)
                            .on_hover_text(&tr("输出峰值超过阈值时自动压低，避免爆音与削波"))
                            .changed()
                        {
                            lim_changed = true;
                        }
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                vec2(30.0, 18.0),
                                egui::Label::new(RichText::new(tr("阈值")).size(11.5).color(p.text_secondary)),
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
                        // 音效压低音乐（闪避）
                        if toggle(ui, &mut duck_enabled, &tr("播放音效时压低音乐"), &p)
                            .on_hover_text(&tr("音效响起时自动降低音乐通道音量，音效结束后恢复；手动闪避按钮与左右 Alt 的触发方式可在设置中调整"))
                            .changed()
                        {
                            duck_changed = true;
                        }
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                vec2(30.0, 18.0),
                                egui::Label::new(RichText::new(tr("幅度")).size(11.5).color(p.text_secondary)),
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
                                RichText::new(tr("总均衡器"))
                                    .size(12.0)
                                    .strong()
                                    .color(p.text_secondary),
                            );
                            if toggle(ui, &mut eq.enabled, &tr("启用"), &p).changed() {
                                eq_changed = true;
                            }
                            egui::ComboBox::from_id_salt("project_master_eq_preset")
                                .selected_text(RichText::new(tr("预设")).size(11.5))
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
                            if btn_small(ui, &tr("重置"), &p).clicked() {
                                eq.reset();
                                eq_changed = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                vec2(30.0, 18.0),
                                egui::Label::new(RichText::new(tr("前级")).size(11.5).color(p.text_secondary)),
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
                                    vec2(27.0, 122.0),
                                    egui::Layout::top_down(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.set_width(27.0);
                                        let mut v = eq.bands_db[i];
                                        let dresp = band_drag(ui, &mut v, 26.0);
                                        let fresp = eq_fader(ui, &mut v, &p, 86.0);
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
                scroll_bottom_pad(ui);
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
        if eq_changed {
            self.data.settings.master_eq = eq;
            self.sync_master_eq();
            self.mark_dirty();
        }
    }
}
