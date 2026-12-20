//! 项目模式主区域：播放列表（支持音乐组）+ 下方属性面板（音效板在右侧面板）

use crate::app::i18n::trf;
use crate::app::i18n::tr;
use crate::app::sidebar::more_menu;
use crate::app::table::{inline_empty, track_matches_search, track_row, track_table_header, RowAction};
use crate::app::theme::Palette;
use crate::app::widgets::*;
use crate::app::{
    AddTarget, ConfirmAction, DialogAction, DragSource, MusicListApp, NewProjectDialog,
    NewProjectMode,
};
use crate::controller::PlaySource;
use crate::model::MusicGroup;
use egui::Color32;

/// 解析 #RRGGBB 颜色，失败时回退
fn hex_color(hex: &str, fallback: Color32) -> Color32 {
    let h = hex.trim_start_matches('#');
    if h.len() >= 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            return Color32::from_rgb(r, g, b);
        }
    }
    fallback
}
use egui::{
    pos2, vec2, Align, Align2, CornerRadius, FontId, Frame, Layout, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, Ui,
};
use std::collections::HashSet;

enum ListHeadAction {
    AddFiles,
    AddFolder,
    NewGroup,
    SetAutoNext(bool),
    SetAutoNextTracks(bool),
    Clear,
    BatchDelete,
    BatchMoveGroup(Option<u64>),
}

enum GroupAction {
    NewGroup,
    ToggleAutoNext(u64, bool),
    ToggleCollapse(u64),
    OpenProps(u64),
    Rename(u64),
    Delete(u64),
}

/// 组头行：折叠箭头 + 组名 + 组内自动下一首开关 + 属性菜单（组属性 / 重命名 / 删除）
fn group_header_row(
    ui: &mut Ui,
    p: &Palette,
    width: f32,
    g: &MusicGroup,
    collapsed: bool,
    actions: &mut Vec<GroupAction>,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
    let painter = ui.painter();
    let radius = CornerRadius::same(6);
    painter.rect_filled(rect, radius, p.tile_bg);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );
    // 折叠箭头：点击展开 / 收起该组
    let arrow_rect = Rect::from_min_size(
        pos2(rect.left() + 6.0, rect.center().y - 8.0),
        vec2(16.0, 16.0),
    );
    let arrow = ui.interact(
        arrow_rect,
        ui.id().with(("grp_fold", g.id)),
        Sense::click(),
    );
    paint_icon(
        painter,
        arrow_rect.shrink(2.0),
        if collapsed {
            Icon::ChevronRight
        } else {
            Icon::ChevronDown
        },
        if arrow.hovered() { p.text } else { p.text_secondary },
    );
    if arrow.clicked() {
        actions.push(GroupAction::ToggleCollapse(g.id));
    }
    let _ = arrow.on_hover_text(if collapsed {
        "展开该音乐组"
    } else {
        "收起该音乐组"
    });
    paint_icon(
        painter,
        Rect::from_min_size(pos2(rect.left() + 26.0, rect.center().y - 7.0), vec2(14.0, 14.0)),
        Icon::Folder,
        p.accent,
    );
    // M13：组颜色点（无颜色时用强调色）
    let dot_center = pos2(rect.left() + 44.0, rect.center().y);
    let dot_col = if g.color.trim().is_empty() {
        p.accent
    } else {
        hex_color(&g.color, p.accent)
    };
    painter.circle_filled(dot_center, 3.5, dot_col);
    // 组状态徽标：静音 / 独奏 / 循环 / 组末停止
    let mut badges: Vec<(&str, Color32)> = Vec::new();
    if g.muted { badges.push(("M", p.danger)); }
    if g.solo { badges.push(("S", p.warning)); }
    if g.play_mode == crate::model::GroupPlayMode::LoopGroup { badges.push(("循环", p.success)); }
    if g.play_mode == crate::model::GroupPlayMode::StopAfter { badges.push(("停", p.text_tertiary)); }
    if !badges.is_empty() {
        let mut bx = rect.right() - 232.0;
        for (label, col) in badges {
            let w = label.chars().count() as f32 * 7.0 + 8.0;
            let r = Rect::from_min_size(pos2(bx, rect.center().y - 8.0), vec2(w, 16.0));
            painter.rect_filled(r, CornerRadius::same(3), col.gamma_multiply(0.25));
            painter.text(r.center(), egui::Align2::CENTER_CENTER, label, FontId::proportional(9.5), col);
            bx -= w + 4.0;
        }
    }
    let name_clip = Rect::from_min_max(
        pos2(rect.left() + 46.0, rect.top()),
        pos2((rect.right() - 240.0).max(rect.left() + 70.0), rect.bottom()),
    );
    let clipped = painter.with_clip_rect(name_clip);
    let galley = clipped.layout_no_wrap(g.name.clone(), FontId::proportional(12.5), p.text);
    clipped.galley(
        pos2(rect.left() + 46.0, rect.center().y - galley.size().y / 2.0),
        galley,
        p.text,
    );
    // 组内自动下一首开关
    let mut auto = g.auto_next;
    let cb_rect = Rect::from_min_size(
        pos2(rect.right() - 220.0, rect.center().y - 10.0),
        vec2(180.0, 20.0),
    );
    let cb = ui
        .scope_builder(egui::UiBuilder::new().max_rect(cb_rect), |ui| {
            toggle(ui, &mut auto, &tr("组内自动下一首"), p)
        })
        .inner;
    if cb.changed() {
        actions.push(GroupAction::ToggleAutoNext(g.id, auto));
    }
    // 右侧「…」菜单：组属性 / 重命名 / 删除
    let menu_rect = Rect::from_min_size(
        pos2(rect.right() - 28.0, rect.center().y - 11.0),
        vec2(22.0, 22.0),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(menu_rect), |ui| {
        more_menu(ui, p, |ui| {
            if ui.button(tr("组属性…")).clicked() {
                actions.push(GroupAction::OpenProps(g.id));
                ui.close_menu();
            }
            if ui.button(tr("重命名音乐组")).clicked() {
                actions.push(GroupAction::Rename(g.id));
                ui.close_menu();
            }
            ui.separator();
            if ui.button(tr("删除音乐组（曲目保留）")).clicked() {
                actions.push(GroupAction::Delete(g.id));
                ui.close_menu();
            }
        });
    });
    resp.context_menu(|ui| {
        if ui
            .button(if collapsed {
                "展开该音乐组"
            } else {
                "收起该音乐组"
            })
            .clicked()
        {
            actions.push(GroupAction::ToggleCollapse(g.id));
            ui.close_menu();
        }
        ui.separator();
        if ui.button(tr("组属性…")).clicked() {
            actions.push(GroupAction::OpenProps(g.id));
            ui.close_menu();
        }
        if ui.button(tr("重命名音乐组")).clicked() {
            actions.push(GroupAction::Rename(g.id));
            ui.close_menu();
        }
        if ui.button(tr("删除音乐组（曲目保留）")).clicked() {
            actions.push(GroupAction::Delete(g.id));
            ui.close_menu();
        }
    });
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
                    &tr("还没有项目"),
                    &tr("新建项目时需要选择存储位置：引用模式（单个项目文件，引用原音频）或复制模式（项目文件夹，复制音频）"),
                    &p,
                );
                if btn_primary(ui, &tr("＋ 新建项目"), &p).clicked() {
                    self.new_project = Some(NewProjectDialog {
                        name: String::new(),
                        mode: NewProjectMode::File,
                        path: String::new(),
                        error: None,
                    });
                }
                ui.add_space(4.0);
                if btn(ui, &tr("打开已有项目…"), &p).clicked() {
                    self.open_project = Some(crate::app::OpenProjectDialog { error: None });
                }
            });
            return;
        };
        let Some(program) = self.current_program().cloned() else {
            ui.vertical_centered(|ui| {
                empty_state(
                    ui,
                    Icon::Music,
                    &trf("「{}」还没有节目", &[&project.name]),
                    "在左侧项目的节目列表末尾点击「＋ 新建节目」",
                    &p,
                );
                if btn_primary(ui, &tr("＋ 新建节目"), &p).clicked() {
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

        let avail_w = (ui.available_width() - 24.0).max(360.0);
        // 预留 add_space 与 item_spacing 带来的额外垂直占用，避免下方属性面板超出中央面板被底部栏裁切
        let avail_h = (ui.available_height() - 18.0).max(240.0);
        let props_h = 320.0f32.min((avail_h * 0.5).max(240.0));
        let list_h = (avail_h - props_h - 8.0).max(120.0);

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
        let mut group_actions: Vec<GroupAction> = Vec::new();
        let mut click_events: Vec<(u64, egui::Modifiers)> = Vec::new();
        let mut drag_start: Option<u64> = None;
        let mut playlist_area = Rect::NOTHING;
        let mut row_rects: Vec<(u64, Rect)> = Vec::new();
        let mut group_rects: Vec<(u64, Rect)> = Vec::new();
        let mut visible_indices: Vec<usize> = Vec::new();

        ui.add_space(8.0);
        // ---------- 播放列表卡片 ----------
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            Frame::new()
                .fill(p.card_bg)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(CornerRadius::same(8))
                .show(ui, |ui| {
                    ui.set_min_size(vec2(avail_w, list_h));
                    ui.set_max_size(vec2(avail_w, list_h));
                    ui.vertical(|ui| {
                        ui.set_width(avail_w);
                        let total_dur: f64 =
                            program.playlist.iter().filter_map(|t| t.clip_len()).sum();
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.add_space(14.0);
                            ui.label(
                                RichText::new(&project.name)
                                    .size(13.0)
                                    .color(p.text_secondary),
                            );
                            ui.label(RichText::new("›").size(13.0).color(p.text_tertiary));
                            ui.label(RichText::new(&program.name).size(14.0).strong().color(p.text));
                            ui.label(
                                RichText::new(format!(
                                    "· {} 首 · {}",
                                    program.playlist.len(),
                                    fmt_time(total_dur)
                                ))
                                .size(11.5)
                                .color(p.text_tertiary),
                            );
                            ui.add_space(4.0);
                            // 音乐列表级：自动下一组（组结束后是否自动进入下一组）
                            let mut list_auto = program.auto_next_group;
                            if toggle(ui, &mut list_auto, &tr("自动下一组"), &p)
                                .on_hover_text(&tr("音乐列表级开关：音乐组结束后是否自动进入下一组；不在组内的歌曲由「清空列表」下方的「自动下一首」控制"))
                                .changed()
                            {
                                head_actions.push(ListHeadAction::SetAutoNext(list_auto));
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add_space(10.0);
                                if btn_small(ui, &tr("清空列表"), &p).clicked() {
                                    head_actions.push(ListHeadAction::Clear);
                                }
                                if btn_small(ui, &tr("＋ 添加文件夹"), &p).clicked() {
                                    head_actions.push(ListHeadAction::AddFolder);
                                }
                                if btn_primary_small(ui, "＋ 添加曲目", &p).clicked() {
                                    head_actions.push(ListHeadAction::AddFiles);
                                }
                                if btn_small(ui, &tr("＋ 新建组"), &p).clicked() {
                                    head_actions.push(ListHeadAction::NewGroup);
                                }
                            });
                        });
                        ui.add_space(4.0);
                        // 搜索栏（Ctrl+F 聚焦）
                        ui.horizontal(|ui| {
                            ui.add_space(14.0);
                            let search_resp = ui
                                .add(
                                    egui::TextEdit::singleline(&mut self.playlist_search)
                                        .hint_text(tr("搜索音乐（Ctrl+F）"))
                                        .desired_width(250.0),
                                )
                                .on_hover_text(&tr("搜索标题 / 文件名 / 艺术家 / 专辑 / 标记名"));
                            if self.focus_search {
                                search_resp.request_focus();
                                self.focus_search = false;
                            }
                            let q = self.playlist_search.trim().to_lowercase();
                            if !q.is_empty() {
                                let matched = program
                                    .playlist
                                    .iter()
                                    .filter(|t| track_matches_search(t, &q))
                                    .count();
                                ui.label(
                                    RichText::new(format!(
                                        "匹配 {} / {} 首",
                                        matched,
                                        program.playlist.len()
                                    ))
                                    .size(11.5)
                                    .color(p.accent),
                                );
                                if btn_small(ui, &tr("清除"), &p).clicked() {
                                    self.playlist_search.clear();
                                }
                            }
                            // 列表级「自动下一首」：控制不在音乐组内的歌曲播完后是否自动播放下一首
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add_space(10.0);
                                let mut auto_tracks = program.auto_next_tracks;
                                if toggle(ui, &mut auto_tracks, &tr("自动下一首"), &p)
                                    .on_hover_text(&tr("不在音乐组内的歌曲播完后是否自动播放下一首"))
                                    .changed()
                                {
                                    head_actions.push(ListHeadAction::SetAutoNextTracks(auto_tracks));
                                }
                            });
                        });
                        ui.add_space(4.0);
                        hline(ui, &p);
                        let inner_w = (avail_w - 20.0).max(300.0);
                        ui.horizontal(|ui| {
                            ui.add_space(10.0);
                            track_table_header(ui, &p, inner_w);
                        });
                        hline(ui, &p);
                        // 预留底部状态行（间距6+add_space4+分隔线1+间距6+文字行+间距）约 46px，再留 2px 余量
                        let scroll_h = (ui.available_height() - 48.0).max(50.0);
                        let groups_list: Vec<(u64, String)> = program
                            .groups
                            .iter()
                            .map(|g| (g.id, g.name.clone()))
                            .collect();
                        let search_query = self.playlist_search.trim().to_lowercase();
                        let filtering = !search_query.is_empty();
                        egui::ScrollArea::vertical()
                            .id_salt("playlist_scroll")
                            .max_height(scroll_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                scroll_pad_top(ui);
                                playlist_area = ui.max_rect();
                                if filtering {
                                    let matched: Vec<usize> = program
                                        .playlist
                                        .iter()
                                        .enumerate()
                                        .filter(|(_, t)| track_matches_search(t, &search_query))
                                        .map(|(i, _)| i)
                                        .collect();
                                    if matched.is_empty() {
                                        inline_empty(
                                            ui,
                                            Icon::Search,
                                            "没有匹配的曲目",
                                            "换个关键词，或点击「清除」恢复完整列表",
                                            &p,
                                        );
                                    } else {
                                        for i in matched {
                                            let item = &program.playlist[i];
                                            visible_indices.push(i);
                                            let is_playing = playing_item == Some(item.id);
                                            let selected = self.is_selected(item.id);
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
                                                    &groups_list,
                                                    &mut row_actions,
                                                );
                                                row_rects.push((item.id, hit.rect));
                                                if hit.clicked {
                                                    click_events.push((item.id, hit.modifiers));
                                                }
                                                if hit.double_clicked {
                                                    row_actions.push(RowAction::Play(i));
                                                }
                                                if hit.drag_started {
                                                    drag_start = Some(item.id);
                                                }
                                            });
                                        }
                                    }
                                } else if program.playlist.is_empty() && program.groups.is_empty() {
                                    inline_empty(
                                        ui,
                                        Icon::Music,
                                        "播放列表是空的",
                                        "点击标题上的「添加曲目」，或把音频文件拖到播放列表（拖到右侧音效板会作为音效添加）",
                                        &p,
                                    );
                                } else {
                                    let mut rendered_groups: HashSet<u64> = HashSet::new();
                                    let mut last_group: Option<u64> = None;
                                    let mut skipping: Option<u64> = None;
                                    for (i, item) in program.playlist.iter().enumerate() {
                                        // 折叠组内的曲目跳过渲染
                                        if let Some(sg) = skipping {
                                            if item.group_id == Some(sg) {
                                                continue;
                                            }
                                            skipping = None;
                                        }
                                        if item.group_id != last_group {
                                            if let Some(g) = item
                                                .group_id
                                                .and_then(|gid| program.groups.iter().find(|g| g.id == gid))
                                            {
                                                let collapsed =
                                                    program.collapsed_groups.contains(&g.id);
                                                ui.horizontal(|ui| {
                                                    ui.add_space(10.0);
                                                    let gr = group_header_row(
                                                        ui,
                                                        &p,
                                                        inner_w,
                                                        g,
                                                        collapsed,
                                                        &mut group_actions,
                                                    );
                                                    group_rects.push((g.id, gr.rect));
                                                });
                                                rendered_groups.insert(g.id);
                                                if collapsed {
                                                    skipping = Some(g.id);
                                                    last_group = item.group_id;
                                                    continue;
                                                }
                                            }
                                            last_group = item.group_id;
                                        }
                                        visible_indices.push(i);
                                        let indent = if item.group_id.is_some() { 16.0 } else { 0.0 };
                                        let is_playing = playing_item == Some(item.id);
                                        let selected = self.is_selected(item.id);
                                        ui.horizontal(|ui| {
                                            ui.add_space(10.0 + indent);
                                            let hit = track_row(
                                                ui,
                                                &p,
                                                inner_w - indent,
                                                item,
                                                i,
                                                is_playing,
                                                paused,
                                                selected,
                                                &groups_list,
                                                &mut row_actions,
                                            );
                                            row_rects.push((item.id, hit.rect));
                                            if hit.clicked {
                                                click_events.push((item.id, hit.modifiers));
                                            }
                                            if hit.double_clicked {
                                                row_actions.push(RowAction::Play(i));
                                            }
                                            if hit.drag_started {
                                                drag_start = Some(item.id);
                                            }
                                        });
                                    }
                                    // 空组（还没有曲目）也显示组头
                                    for g in &program.groups {
                                        if !rendered_groups.contains(&g.id) {
                                            ui.horizontal(|ui| {
                                                ui.add_space(10.0);
                                                let gr = group_header_row(
                                                    ui,
                                                    &p,
                                                    inner_w,
                                                    g,
                                                    program.collapsed_groups.contains(&g.id),
                                                    &mut group_actions,
                                                );
                                                group_rects.push((g.id, gr.rect));
                                            });
                                        }
                                    }
                                    // 列表末尾：新建音乐组
                                    ui.horizontal(|ui| {
                                        ui.add_space(10.0);
                                        let (rect, resp) = ui.allocate_exact_size(
                                            vec2(inner_w, 26.0),
                                            Sense::click(),
                                        );
                                        let painter = ui.painter();
                                        if resp.hovered() {
                                            painter.rect_filled(
                                                rect,
                                                CornerRadius::same(6),
                                                p.hover,
                                            );
                                        }
                                        paint_icon(
                                            painter,
                                            Rect::from_center_size(
                                                pos2(rect.left() + 18.0, rect.center().y),
                                                vec2(12.0, 12.0),
                                            ),
                                            Icon::Plus,
                                            p.accent,
                                        );
                                        painter.text(
                                            pos2(rect.left() + 30.0, rect.center().y),
                                            Align2::LEFT_CENTER,
                                            "新建音乐组",
                                            FontId::proportional(12.0),
                                            p.accent,
                                        );
                                        if resp.clicked() {
                                            group_actions.push(GroupAction::NewGroup);
                                        }
                                    });
                                }
                                scroll_bottom_pad(ui);
                            });
                        ui.add_space(4.0);
                        hline(ui, &p);
                        let sel_count = program
                            .playlist
                            .iter()
                            .filter(|t| self.is_selected(t.id))
                            .count();
                        ui.horizontal(|ui| {
                            ui.add_space(14.0);
                            ui.label(
                                RichText::new(format!(
                                    "共 {} 首 · 总时长 {} · 拖动左侧手柄可排序，拖入/拖出组可加入或移出音乐组",
                                    program.playlist.len(),
                                    fmt_time(total_dur)
                                ))
                                .size(11.5)
                                .color(p.text_tertiary),
                            );
                            if playing_here {
                                ui.label(
                                    RichText::new(tr("· 正在播放本节目")).size(11.5).color(p.accent),
                                );
                            }
                            if sel_count > 1 {
                                ui.label(
                                    RichText::new(format!("· 已选 {sel_count} 首"))
                                        .size(11.5)
                                        .color(p.accent),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.add_space(10.0);
                                    if btn_small(ui, &tr("删除选中"), &p).clicked() {
                                        head_actions.push(ListHeadAction::BatchDelete);
                                    }
                                    egui::ComboBox::from_id_salt("batch_group_move")
                                        .selected_text(RichText::new(tr("移入音乐组")).size(11.5))
                                        .width(104.0)
                                        .show_ui(ui, |ui| {
                                            for g in &program.groups {
                                                if ui.selectable_label(false, &g.name).clicked() {
                                                    head_actions.push(
                                                        ListHeadAction::BatchMoveGroup(Some(g.id)),
                                                    );
                                                    ui.close_menu();
                                                }
                                            }
                                            if !program.groups.is_empty() {
                                                ui.separator();
                                            }
                                            if ui.selectable_label(false, "移出音乐组").clicked() {
                                                head_actions
                                                    .push(ListHeadAction::BatchMoveGroup(None));
                                                ui.close_menu();
                                            }
                                        });
                                });
                            }
                        });
                    });
                });
        });

        ui.add_space(8.0);

        // 底部属性面板高度取中央面板实际剩余空间，避免列表卡片实际高度超出预估时被底部栏裁切
        let props_h = (ui.max_rect().bottom() - ui.cursor().top() - 2.0).max(150.0);

        // ---------- 下方属性面板（横向） ----------
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            Frame::new()
                .fill(p.card_bg)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(CornerRadius::same(8))
                .show(ui, |ui| {
                    ui.set_min_size(vec2(avail_w, props_h));
                    ui.set_max_size(vec2(avail_w, props_h));
                    ui.vertical(|ui| {
                        ui.set_width(avail_w);
                        self.ui_props_bottom(ui, avail_w, props_h);
                    });
                });
        });

        // 应用交互动作
        self.playlist_rect = playlist_area;
        self.playlist_rows = row_rects;
        self.playlist_group_rects = group_rects;
        self.playlist_visible_indices = visible_indices;
        let order: Vec<u64> = self
            .playlist_visible_indices
            .iter()
            .filter_map(|i| program.playlist.get(*i))
            .map(|t| t.id)
            .collect();
        for (id, modifiers) in click_events {
            self.handle_row_select(id, modifiers, &order);
        }
        if let Some(id) = drag_start {
            self.start_drag_track(
                DragSource::Playlist {
                    project_id: pid,
                    program_id: gid,
                },
                id,
            );
        }
        for a in head_actions {
            self.apply_list_head_action(pid, gid, a);
        }
        self.apply_group_actions(pid, gid, group_actions);
        self.apply_playlist_row_actions(pid, gid, row_actions);
    }

    fn apply_list_head_action(&mut self, pid: u64, gid: u64, action: ListHeadAction) {
        // 演出锁定：只允许播放级设置（自动下一组 / 自动下一首），其余编辑动作拦截
        if self.is_locked() {
            match action {
                ListHeadAction::SetAutoNext(_) | ListHeadAction::SetAutoNextTracks(_) => {}
                _ => {
                    self.block_edit("播放列表编辑");
                    return;
                }
            }
        }
        match action {
            ListHeadAction::AddFiles => self.pick_files(AddTarget::Playlist),
            ListHeadAction::AddFolder => self.pick_folder(AddTarget::Playlist),
            ListHeadAction::NewGroup => self.open_input_dialog(
                "新建音乐组",
                "输入音乐组名称（当前选中的曲目会自动移入该组；之后可右键曲目或拖动加入/移出）",
                "",
                DialogAction::NewGroup {
                    project_id: pid,
                    program_id: gid,
                },
            ),
            ListHeadAction::SetAutoNext(v) => {
                if let Some(prog) = self.data.program_mut(pid, gid) {
                    prog.auto_next_group = v;
                }
                self.mark_dirty();
            }
            ListHeadAction::SetAutoNextTracks(v) => {
                if let Some(prog) = self.data.program_mut(pid, gid) {
                    prog.auto_next_tracks = v;
                }
                self.mark_dirty();
            }
            ListHeadAction::Clear => {
                self.open_confirm(
                    "清空播放列表",
                    "确定清空当前节目的播放列表吗？此操作不会删除音效板和音乐组定义。",
                    "清空",
                    ConfirmAction::ClearPlaylist {
                        project_id: pid,
                        program_id: gid,
                    },
                );
            }
            ListHeadAction::BatchDelete => self.delete_selected_playlist_items(pid, gid),
            ListHeadAction::BatchMoveGroup(group_id) => {
                self.move_selected_playlist_items_to_group(pid, gid, group_id)
            }
        }
    }

    fn delete_selected_playlist_items(&mut self, pid: u64, gid: u64) {
        let ids: HashSet<u64> = self.selected_set.iter().copied().collect();
        if ids.is_empty() {
            return;
        }
        let Some(prog) = self.data.program_mut(pid, gid) else {
            return;
        };
        let removed: Vec<u64> = prog
            .playlist
            .iter()
            .filter(|t| ids.contains(&t.id))
            .map(|t| t.id)
            .collect();
        if removed.is_empty() {
            return;
        }
        prog.playlist.retain(|t| !ids.contains(&t.id));
        for id in removed {
            self.controller
                .on_item_removed(self.engine.as_ref(), id);
        }
        self.clear_selection();
        self.mark_dirty();
        self.sync_playback_index();
    }

    fn move_selected_playlist_items_to_group(
        &mut self,
        pid: u64,
        gid: u64,
        group_id: Option<u64>,
    ) {
        let ids: HashSet<u64> = self.selected_set.iter().copied().collect();
        if ids.is_empty() {
            return;
        }
        let Some(prog) = self.data.program_mut(pid, gid) else {
            return;
        };
        match group_id {
            Some(g) => {
                if !prog.groups.iter().any(|x| x.id == g) {
                    return;
                }
                let mut moving = Vec::new();
                let mut rest = Vec::new();
                for t in prog.playlist.drain(..) {
                    if ids.contains(&t.id) {
                        let mut t = t;
                        t.group_id = Some(g);
                        moving.push(t);
                    } else {
                        rest.push(t);
                    }
                }
                if moving.is_empty() {
                    prog.playlist = rest;
                    return;
                }
                // 插入到该组最后一个曲目之后（空组则追加到末尾）
                let insert_at = rest
                    .iter()
                    .rposition(|t| t.group_id == Some(g))
                    .map(|i| i + 1)
                    .unwrap_or(rest.len());
                let mut result = Vec::with_capacity(rest.len() + moving.len());
                result.extend(rest.drain(..insert_at));
                result.extend(moving);
                result.extend(rest);
                prog.playlist = result;
            }
            None => {
                for t in &mut prog.playlist {
                    if ids.contains(&t.id) {
                        t.group_id = None;
                    }
                }
            }
        }
        self.mark_dirty();
        self.sync_playback_index();
    }

    fn apply_group_actions(&mut self, pid: u64, gid: u64, actions: Vec<GroupAction>) {
        for a in actions {
            // 演出锁定：仅允许折叠（纯视图操作）
            if self.is_locked() && !matches!(a, GroupAction::ToggleCollapse(_)) {
                self.block_edit("音乐组编辑");
                continue;
            }
            match a {
                GroupAction::NewGroup => {
                    self.open_input_dialog(
                        "新建音乐组",
                        "输入音乐组名称（当前选中的曲目会自动移入该组）",
                        "",
                        DialogAction::NewGroup {
                            project_id: pid,
                            program_id: gid,
                        },
                    );
                }
                GroupAction::ToggleAutoNext(group_id, v) => {
                    if let Some(prog) = self.data.program_mut(pid, gid) {
                        if let Some(g) = prog.groups.iter_mut().find(|g| g.id == group_id) {
                            g.auto_next = v;
                        }
                    }
                    self.mark_dirty();
                }
                GroupAction::ToggleCollapse(group_id) => {
                    if let Some(prog) = self.data.program_mut(pid, gid) {
                        if let Some(pos) =
                            prog.collapsed_groups.iter().position(|g| *g == group_id)
                        {
                            prog.collapsed_groups.remove(pos);
                        } else {
                            prog.collapsed_groups.push(group_id);
                        }
                    }
                    self.mark_dirty();
                }
                GroupAction::OpenProps(group_id) => {
                    self.group_props = Some(crate::app::GroupProps {
                        project_id: pid,
                        program_id: gid,
                        group_id,
                    });
                }
                GroupAction::Rename(group_id) => {
                    let name = self
                        .data
                        .program(pid, gid)
                        .and_then(|prog| prog.groups.iter().find(|g| g.id == group_id))
                        .map(|g| g.name.clone())
                        .unwrap_or_default();
                    self.open_input_dialog(
                        "重命名音乐组",
                        "输入新的音乐组名称",
                        &name,
                        DialogAction::RenameGroup {
                            project_id: pid,
                            program_id: gid,
                            group_id,
                        },
                    );
                }
                GroupAction::Delete(group_id) => {
                    if let Some(prog) = self.data.program_mut(pid, gid) {
                        for item in &mut prog.playlist {
                            if item.group_id == Some(group_id) {
                                item.group_id = None;
                            }
                        }
                        prog.groups.retain(|g| g.id != group_id);
                    }
                    self.mark_dirty();
                }
            }
        }
    }

    fn apply_playlist_row_actions(&mut self, pid: u64, gid: u64, actions: Vec<RowAction>) {
        for action in actions {
            // 演出锁定：仅允许播放与跳转标记
            if self.is_locked()
                && !matches!(action, RowAction::Play(_) | RowAction::JumpMarker { .. })
            {
                self.block_edit("曲目编辑");
                continue;
            }
            match action {
                RowAction::Play(i) => {
                    if let Some(id) = self
                        .data
                        .program(pid, gid)
                        .and_then(|g| g.playlist.get(i))
                        .map(|t| t.id)
                    {
                        self.select_single(id);
                    }
                    self.controller
                        .play_project(self.engine.as_ref(), &self.data, pid, gid, i);
                }
                RowAction::OpenWave(i) => {
                    if let Some(id) = self
                        .data
                        .program(pid, gid)
                        .and_then(|g| g.playlist.get(i))
                        .map(|t| t.id)
                    {
                        self.select_single(id);
                        self.open_wave_editor(id);
                    }
                }
                RowAction::MoveUp(i) => self.move_playlist_item(pid, gid, i, -1),
                RowAction::MoveDown(i) => self.move_playlist_item(pid, gid, i, 1),
                RowAction::Duplicate(i) => self.duplicate_playlist_item(pid, gid, i),
                RowAction::Delete(i) => self.delete_playlist_item(pid, gid, i),
                RowAction::MoveToGroup { index, group_id } => {
                    self.move_playlist_item_to_group(pid, gid, index, group_id)
                }
                RowAction::JumpMarker { index, time } => {
                    if let Some(id) = self
                        .data
                        .program(pid, gid)
                        .and_then(|g| g.playlist.get(index))
                        .map(|t| t.id)
                    {
                        self.jump_to_marker(id, time);
                    }
                }
                RowAction::StopAfterThis(_) | RowAction::PlayNext(_) => {}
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
        // 重排后按相邻关系刷新组归属，保证组内曲目连续
        let groups: Vec<u64> = prog.groups.iter().map(|g| g.id).collect();
        for i in 0..prog.playlist.len() {
            let cur = prog.playlist[i].group_id;
            if let Some(g) = cur {
                if !groups.contains(&g) {
                    prog.playlist[i].group_id = None;
                }
            }
        }
        self.mark_dirty();
        self.sync_playback_index();
    }

    /// 把播放列表中第 index 首移入指定音乐组（group_id = None 表示移出组）
    pub fn move_playlist_item_to_group(
        &mut self,
        pid: u64,
        gid: u64,
        index: usize,
        group_id: Option<u64>,
    ) {
        let Some(prog) = self.data.program_mut(pid, gid) else {
            return;
        };
        if index >= prog.playlist.len() {
            return;
        }
        match group_id {
            Some(g) => {
                if !prog.groups.iter().any(|x| x.id == g) {
                    return;
                }
                let mut item = prog.playlist.remove(index);
                item.group_id = Some(g);
                let insert_at = prog
                    .playlist
                    .iter()
                    .rposition(|t| t.group_id == Some(g))
                    .map(|i| i + 1)
                    .unwrap_or(prog.playlist.len());
                prog.playlist.insert(insert_at, item);
            }
            None => {
                prog.playlist[index].group_id = None;
            }
        }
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
        copy.title = trf("{} (副本)", &[&copy.title]);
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
        self.remove_from_selection(removed.id);
        self.mark_dirty();
        self.sync_playback_index();
    }
}
