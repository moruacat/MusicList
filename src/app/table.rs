//! 曲目表格（播放列表 / 播放队列共用）：表头与自绘行

use crate::app::i18n::tr;
use crate::app::theme::Palette;
use crate::app::widgets::*;
use crate::model::TrackItem;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontId, Rect, Sense, Ui};

/// 曲目是否匹配搜索关键词（标题 / 文件名 / 路径 / 艺术家 / 专辑 / 标记名）
pub fn track_matches_search(item: &TrackItem, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    item.title.to_lowercase().contains(&q)
        || item.artist.to_lowercase().contains(&q)
        || item.album.to_lowercase().contains(&q)
        || item.path.to_string_lossy().to_lowercase().contains(&q)
        || item
            .markers
            .iter()
            .any(|m| m.name.to_lowercase().contains(&q))
}

#[derive(Clone, Debug, PartialEq)]
pub enum RowAction {
    Play(usize),
    /// 打开专用波形视图（精确区段 / 标记编辑）
    OpenWave(usize),
    MoveUp(usize),
    MoveDown(usize),
    Duplicate(usize),
    Delete(usize),
    MoveToGroup { index: usize, group_id: Option<u64> },
    JumpMarker { index: usize, time: f64 },
    /// 播放器：播放完这首后停止
    StopAfterThis(usize),
    /// 播放器：立即播放下一首
    PlayNext(usize),
}

pub struct TrackCols {
    pub idx: f32,
    pub title: f32,
    pub dur: f32,
    pub vol: f32,
    pub range: f32,
    pub eq: f32,
    pub fade: f32,
    pub lp: f32,
}

pub fn track_cols(width: f32) -> TrackCols {
    let idx = 38.0;
    let dur = 56.0;
    let vol = 64.0;
    let range = 104.0;
    let eq = 44.0;
    let fade = 66.0;
    let lp = 40.0;
    let title = (width - 16.0 - idx - dur - vol - range - eq - fade - lp - 8.0).max(100.0);
    TrackCols {
        idx,
        title,
        dur,
        vol,
        range,
        eq,
        fade,
        lp,
    }
}

pub fn track_table_header(ui: &mut Ui, p: &Palette, width: f32) {
    let cols = track_cols(width);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
    let painter = ui.painter();
    let font = FontId::proportional(11.5);
    let color = p.text_tertiary;
    let items: [(String, f32, bool); 8] = [
        ("#".to_string(), cols.idx, false),
        (tr("标题"), cols.title, true),
        (tr("时长"), cols.dur, false),
        (tr("音量"), cols.vol, false),
        (tr("区间"), cols.range, false),
        ("EQ".to_string(), cols.eq, false),
        (tr("淡入/出"), cols.fade, false),
        (tr("循环"), cols.lp, false),
    ];
    let mut x = rect.left() + 4.0 + 16.0;
    for (text, w, left) in items {
        let r = Rect::from_min_size(pos2(x, rect.top()), vec2(w, rect.height()));
        if left {
            painter.text(
                pos2(r.left() + 6.0, r.center().y),
                Align2::LEFT_CENTER,
                text,
                font.clone(),
                color,
            );
        } else {
            painter.text(r.center(), Align2::CENTER_CENTER, text, font.clone(), color);
        }
        x += w;
    }
}

fn cell_text(
    painter: &egui::Painter,
    rect: Rect,
    x: f32,
    w: f32,
    text: &str,
    font: FontId,
    color: Color32,
) {
    let r = Rect::from_min_size(pos2(x, rect.top()), vec2(w, rect.height()));
    painter.text(r.center(), Align2::CENTER_CENTER, text, font, color);
}

pub struct RowHit {
    pub clicked: bool,
    pub double_clicked: bool,
    pub drag_started: bool,
    pub modifiers: egui::Modifiers,
    pub rect: Rect,
}

/// 绘制一行曲目，右键菜单动作写入 actions；`groups` 为可移入的音乐组列表
pub fn track_row(
    ui: &mut Ui,
    p: &Palette,
    width: f32,
    item: &TrackItem,
    index: usize,
    is_playing: bool,
    is_paused: bool,
    selected: bool,
    groups: &[(u64, String)],
    actions: &mut Vec<RowAction>,
) -> RowHit {
    let cols = track_cols(width);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let clicked = resp.clicked();
    let double = resp.double_clicked();
    let modifiers = ui.input(|i| i.modifiers);
    let hovered = resp.hovered();
    let painter = ui.painter();
    let radius = CornerRadius::same(6);
    if selected {
        painter.rect_filled(rect, radius, p.selection);
    } else if hovered {
        painter.rect_filled(rect, radius, p.hover);
    }
    if is_playing {
        let bar = Rect::from_min_size(
            pos2(rect.left() + 1.0, rect.top() + 6.0),
            vec2(3.0, rect.height() - 12.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), p.accent);
    }

    // 拖动手柄
    let handle_rect = Rect::from_min_max(
        pos2(rect.left() + 3.0, rect.top()),
        pos2(rect.left() + 19.0, rect.bottom()),
    );
    let handle = ui.interact(handle_rect, ui.id().with(("grip", item.id)), Sense::drag());
    let grip_color = if handle.hovered() || handle.dragged() {
        p.accent
    } else if hovered {
        p.text_secondary
    } else {
        p.text_tertiary
    };
    paint_icon(
        painter,
        Rect::from_center_size(handle_rect.center(), vec2(12.0, 14.0)),
        Icon::Grip,
        grip_color,
    );
    let drag_started = handle.drag_started();

    let mut x = rect.left() + 4.0 + 16.0;
    // 序号 / 播放指示
    let idx_rect = Rect::from_min_size(pos2(x, rect.top()), vec2(cols.idx, rect.height()));
    if is_playing {
        paint_icon(
            painter,
            Rect::from_center_size(idx_rect.center(), vec2(11.0, 11.0)),
            if is_paused { Icon::Pause } else { Icon::Play },
            p.accent,
        );
    } else {
        painter.text(
            idx_rect.center(),
            Align2::CENTER_CENTER,
            format!("{}", index + 1),
            FontId::proportional(12.0),
            p.text_tertiary,
        );
    }
    x += cols.idx;

    // 标题（单行截断）
    let title_rect = Rect::from_min_size(pos2(x, rect.top()), vec2(cols.title, rect.height()));
    let title_color = if is_playing { p.accent } else { p.text };
    let clipped = painter.with_clip_rect(title_rect.shrink2(vec2(0.0, 2.0)));
    let g = clipped.layout_no_wrap(item.title.clone(), FontId::proportional(13.0), title_color);
    clipped.galley(
        pos2(title_rect.left() + 6.0, title_rect.center().y - g.size().y / 2.0),
        g,
        title_color,
    );
    x += cols.title;

    let font = FontId::proportional(12.0);
    let dur = item
        .duration
        .map(fmt_time)
        .unwrap_or_else(|| "—".to_string());
    cell_text(painter, rect, x, cols.dur, &dur, font.clone(), p.text_secondary);
    x += cols.dur;

    let vol = fmt_db(item.gain_db);
    cell_text(
        painter,
        rect,
        x,
        cols.vol,
        &vol,
        font.clone(),
        if item.gain_db.abs() > 0.05 {
            p.text
        } else {
            p.text_tertiary
        },
    );
    x += cols.vol;

    let (range, range_color) = if item.has_trim() {
        let end = item
            .effective_end()
            .map(fmt_time)
            .unwrap_or_else(|| "尾".to_string());
        (format!("{}→{}", fmt_time(item.start_time), end), p.text_secondary)
    } else {
        ("完整".to_string(), p.text_tertiary)
    };
    cell_text(painter, rect, x, cols.range, &range, font.clone(), range_color);
    x += cols.range;

    let (eq, eq_color) = if item.eq.enabled {
        ("启用".to_string(), p.accent)
    } else {
        ("关".to_string(), p.text_tertiary)
    };
    cell_text(painter, rect, x, cols.eq, &eq, font.clone(), eq_color);
    x += cols.eq;

    let (fade, fade_color) = if item.fade_in > 0.001 || item.fade_out > 0.001 {
        (
            format!("{:.1}/{:.1}", item.fade_in, item.fade_out),
            p.text_secondary,
        )
    } else {
        ("—".to_string(), p.text_tertiary)
    };
    cell_text(painter, rect, x, cols.fade, &fade, font.clone(), fade_color);
    x += cols.fade;

    let (lp, lp_color) = if item.loop_track {
        ("循环".to_string(), p.accent)
    } else {
        ("—".to_string(), p.text_tertiary)
    };
    cell_text(painter, rect, x, cols.lp, &lp, font, lp_color);

    resp.context_menu(|ui| {
        if ui.button(tr("播放")).clicked() {
            actions.push(RowAction::Play(index));
            ui.close_menu();
        }
        if ui.button(tr("打开波形视图…")).clicked() {
            actions.push(RowAction::OpenWave(index));
            ui.close_menu();
        }
        ui.separator();
        if ui.button(tr("上移")).clicked() {
            actions.push(RowAction::MoveUp(index));
            ui.close_menu();
        }
        if ui.button(tr("下移")).clicked() {
            actions.push(RowAction::MoveDown(index));
            ui.close_menu();
        }
        if ui.button(tr("复制一份")).clicked() {
            actions.push(RowAction::Duplicate(index));
            ui.close_menu();
        }
        if !groups.is_empty() || item.group_id.is_some() {
            ui.separator();
            ui.menu_button(tr("移入音乐组"), |ui| {
                for (gid, name) in groups {
                    let checked = item.group_id == Some(*gid);
                    if ui
                        .button(format!("{} {}", if checked { "●" } else { "○" }, name))
                        .clicked()
                    {
                        actions.push(RowAction::MoveToGroup {
                            index,
                            group_id: Some(*gid),
                        });
                        ui.close_menu();
                    }
                }
                if item.group_id.is_some() {
                    ui.separator();
                    if ui.button(tr("移出音乐组")).clicked() {
                        actions.push(RowAction::MoveToGroup {
                            index,
                            group_id: None,
                        });
                        ui.close_menu();
                    }
                }
            });
        }
        if !item.markers.is_empty() {
            ui.separator();
            ui.menu_button(tr("跳转到标记"), |ui| {
                for m in &item.markers {
                    if ui
                        .button(format!("{}  {}", fmt_time(m.time), m.name))
                        .clicked()
                    {
                        actions.push(RowAction::JumpMarker {
                            index,
                            time: m.time,
                        });
                        ui.close_menu();
                    }
                }
            });
        }
        ui.separator();
        if ui.button(tr("删除")).clicked() {
            actions.push(RowAction::Delete(index));
            ui.close_menu();
        }
    });

    RowHit {
        clicked,
        double_clicked: double,
        drag_started,
        modifiers,
        rect,
    }
}

/// 播放器队列列宽（日常播放器布局：标题 / 艺术家 / 专辑 / 时长 / 音量 / 循环）
pub struct PlayerCols {
    pub idx: f32,
    pub title: f32,
    pub artist: f32,
    pub album: f32,
    pub dur: f32,
    pub vol: f32,
    pub lp: f32,
}

pub fn player_cols(width: f32, hidden: u16) -> PlayerCols {
    let idx = 38.0;
    let hide = |bit: u16, w: f32| if hidden & bit != 0 { 0.0 } else { w };
    let artist = hide(1, 112.0);
    let album = hide(2, 110.0);
    let dur = hide(4, 56.0);
    let vol = hide(8, 58.0);
    let lp = hide(16, 42.0);
    let title = (width - 16.0 - idx - artist - album - dur - vol - lp - 6.0).max(100.0);
    PlayerCols {
        idx,
        title,
        artist,
        album,
        dur,
        vol,
        lp,
    }
}

/// 播放器队列表头：点击列名返回该列索引（1 标题 / 2 艺术家 / 3 专辑 / 4 时长 / 5 音量 / 6 循环）
pub fn track_table_header_player(
    ui: &mut Ui,
    p: &Palette,
    width: f32,
    sort: Option<(u8, bool)>,
    hidden: u16,
) -> Option<u8> {
    let cols = player_cols(width, hidden);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
    let painter = ui.painter().clone();
    let font = FontId::proportional(11.5);
    let items: [(String, f32, bool, u8); 7] = [
        ("#".to_string(), cols.idx, false, 0),
        (tr("标题"), cols.title, true, 1),
        (tr("艺术家"), cols.artist, true, 2),
        (tr("专辑"), cols.album, true, 3),
        (tr("时长"), cols.dur, false, 4),
        (tr("音量"), cols.vol, false, 5),
        (tr("循环"), cols.lp, false, 6),
    ];
    let mut clicked = None;
    let mut x = rect.left() + 4.0 + 16.0;
    for (text, w, left, col) in items {
        if w <= 0.0 {
            continue;
        }
        let r = Rect::from_min_size(pos2(x, rect.top()), vec2(w, rect.height()));
        if col > 0 {
            let resp = ui.interact(r, ui.id().with(("th_player", col)), Sense::click());
            if resp.clicked() {
                clicked = Some(col);
            }
            if resp.hovered() {
                painter.rect_filled(
                    r.shrink2(vec2(2.0, 4.0)),
                    CornerRadius::same(4),
                    p.hover,
                );
            }
        }
        let active = sort.map(|(c, _)| c == col).unwrap_or(false);
        let color = if active {
            p.accent
        } else if col > 0 {
            p.text_secondary
        } else {
            p.text_tertiary
        };
        let label = if active {
            let arrow = if sort.map(|(_, asc)| asc).unwrap_or(true) {
                "▲"
            } else {
                "▼"
            };
            format!("{text} {arrow}")
        } else {
            text.to_string()
        };
        if left {
            painter.text(
                pos2(r.left() + 6.0, r.center().y),
                Align2::LEFT_CENTER,
                label,
                font.clone(),
                color,
            );
        } else {
            painter.text(r.center(), Align2::CENTER_CENTER, label, font.clone(), color);
        }
        x += w;
    }
    clicked
}

/// 播放器队列行：使用标题 / 艺术家 / 专辑等元数据展示，更偏向日常听歌
pub fn track_row_player(
    ui: &mut Ui,
    p: &Palette,
    width: f32,
    item: &TrackItem,
    index: usize,
    is_playing: bool,
    is_paused: bool,
    selected: bool,
    actions: &mut Vec<RowAction>,
    hidden: u16,
) -> RowHit {
    let cols = player_cols(width, hidden);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let clicked = resp.clicked();
    let double = resp.double_clicked();
    let modifiers = ui.input(|i| i.modifiers);
    let hovered = resp.hovered();
    let painter = ui.painter();
    let radius = CornerRadius::same(6);
    if selected {
        painter.rect_filled(rect, radius, p.selection);
    } else if hovered {
        painter.rect_filled(rect, radius, p.hover);
    }
    if is_playing {
        let bar = Rect::from_min_size(
            pos2(rect.left() + 1.0, rect.top() + 6.0),
            vec2(3.0, rect.height() - 12.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), p.accent);
    }
    // 拖动手柄
    let handle_rect = Rect::from_min_max(
        pos2(rect.left() + 3.0, rect.top()),
        pos2(rect.left() + 19.0, rect.bottom()),
    );
    let handle = ui.interact(handle_rect, ui.id().with(("grip_p", item.id)), Sense::drag());
    let grip_color = if handle.hovered() || handle.dragged() {
        p.accent
    } else if hovered {
        p.text_secondary
    } else {
        p.text_tertiary
    };
    paint_icon(
        painter,
        Rect::from_center_size(handle_rect.center(), vec2(12.0, 14.0)),
        Icon::Grip,
        grip_color,
    );
    let drag_started = handle.drag_started();

    let mut x = rect.left() + 4.0 + 16.0;
    let idx_rect = Rect::from_min_size(pos2(x, rect.top()), vec2(cols.idx, rect.height()));
    if is_playing {
        paint_icon(
            painter,
            Rect::from_center_size(idx_rect.center(), vec2(11.0, 11.0)),
            if is_paused { Icon::Pause } else { Icon::Play },
            p.accent,
        );
    } else {
        painter.text(
            idx_rect.center(),
            Align2::CENTER_CENTER,
            format!("{}", index + 1),
            FontId::proportional(12.0),
            p.text_tertiary,
        );
    }
    x += cols.idx;

    // 标题（元数据标题，单行截断）
    let title_rect = Rect::from_min_size(pos2(x, rect.top()), vec2(cols.title, rect.height()));
    let title_color = if is_playing { p.accent } else { p.text };
    let clipped = painter.with_clip_rect(title_rect.shrink2(vec2(0.0, 2.0)));
    let g = clipped.layout_no_wrap(item.title.clone(), FontId::proportional(13.0), title_color);
    clipped.galley(
        pos2(title_rect.left() + 6.0, title_rect.center().y - g.size().y / 2.0),
        g,
        title_color,
    );
    x += cols.title;

    // 艺术家
    if cols.artist > 0.0 {
        let artist = if item.artist.is_empty() { "—" } else { item.artist.as_str() };
        let artist_rect = Rect::from_min_size(pos2(x, rect.top()), vec2(cols.artist, rect.height()));
        let ac = painter.with_clip_rect(artist_rect.shrink2(vec2(0.0, 2.0)));
        let ag = ac.layout_no_wrap(
            artist.to_string(),
            FontId::proportional(12.0),
            if item.artist.is_empty() { p.text_tertiary } else { p.text_secondary },
        );
        ac.galley(
            pos2(artist_rect.left() + 6.0, artist_rect.center().y - ag.size().y / 2.0),
            ag,
            if item.artist.is_empty() { p.text_tertiary } else { p.text_secondary },
        );
    }
    x += cols.artist;

    // 专辑
    if cols.album > 0.0 {
        let album = if item.album.is_empty() { "—" } else { item.album.as_str() };
        let album_rect = Rect::from_min_size(pos2(x, rect.top()), vec2(cols.album, rect.height()));
        let alc = painter.with_clip_rect(album_rect.shrink2(vec2(0.0, 2.0)));
        let alg = alc.layout_no_wrap(
            album.to_string(),
            FontId::proportional(12.0),
            if item.album.is_empty() { p.text_tertiary } else { p.text_secondary },
        );
        alc.galley(
            pos2(album_rect.left() + 6.0, album_rect.center().y - alg.size().y / 2.0),
            alg,
            if item.album.is_empty() { p.text_tertiary } else { p.text_secondary },
        );
    }
    x += cols.album;

    let font = FontId::proportional(12.0);
    if cols.dur > 0.0 {
        let dur = item
            .duration
            .map(fmt_time)
            .unwrap_or_else(|| "—".to_string());
        cell_text(painter, rect, x, cols.dur, &dur, font.clone(), p.text_secondary);
    }
    x += cols.dur;

    if cols.vol > 0.0 {
        let vol = fmt_db(item.gain_db);
        cell_text(
            painter,
            rect,
            x,
            cols.vol,
            &vol,
            font.clone(),
            if item.gain_db.abs() > 0.05 {
                p.text
            } else {
                p.text_tertiary
            },
        );
    }
    x += cols.vol;

    if cols.lp > 0.0 {
        let (lp, lp_color) = if item.loop_track {
            ("循环".to_string(), p.accent)
        } else if item.repeat_count > 1 {
            (format!("×{}", item.repeat_count), p.text_secondary)
        } else {
            ("—".to_string(), p.text_tertiary)
        };
        cell_text(painter, rect, x, cols.lp, &lp, font, lp_color);
    }

    resp.context_menu(|ui| {
        if ui.button(tr("播放")).clicked() {
            actions.push(RowAction::Play(index));
            ui.close_menu();
        }
        if ui.button(tr("打开波形视图…")).clicked() {
            actions.push(RowAction::OpenWave(index));
            ui.close_menu();
        }
        ui.separator();
        if ui.button(tr("播放完这首后停止")).clicked() {
            actions.push(RowAction::StopAfterThis(index));
            ui.close_menu();
        }
        if ui.button(tr("立即播放下一首")).clicked() {
            actions.push(RowAction::PlayNext(index));
            ui.close_menu();
        }
        ui.separator();
        if ui.button(tr("上移")).clicked() {
            actions.push(RowAction::MoveUp(index));
            ui.close_menu();
        }
        if ui.button(tr("下移")).clicked() {
            actions.push(RowAction::MoveDown(index));
            ui.close_menu();
        }
        if ui.button(tr("复制一份")).clicked() {
            actions.push(RowAction::Duplicate(index));
            ui.close_menu();
        }
        if !item.markers.is_empty() {
            ui.separator();
            ui.menu_button(tr("跳转到标记"), |ui| {
                for m in &item.markers {
                    if ui
                        .button(format!("{}  {}", fmt_time(m.time), m.name))
                        .clicked()
                    {
                        actions.push(RowAction::JumpMarker {
                            index,
                            time: m.time,
                        });
                        ui.close_menu();
                    }
                }
            });
        }
        ui.separator();
        if ui.button(tr("删除")).clicked() {
            actions.push(RowAction::Delete(index));
            ui.close_menu();
        }
    });

    RowHit {
        clicked,
        double_clicked: double,
        drag_started,
        modifiers,
        rect,
    }
}

/// 小号空列表提示（用于卡片内部）
pub fn inline_empty(ui: &mut Ui, icon: Icon, title: &str, desc: &str, p: &Palette) {
    ui.vertical_centered(|ui| {
        ui.add_space(18.0);
        let (rect, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 20.0, p.hover);
        paint_icon(ui.painter(), rect.shrink(10.0), icon, p.text_tertiary);
        ui.add_space(6.0);
        ui.label(egui::RichText::new(title).size(13.0).color(p.text_secondary));
        ui.add_space(2.0);
        ui.label(egui::RichText::new(desc).size(11.5).color(p.text_tertiary));
        ui.add_space(14.0);
    });
}
