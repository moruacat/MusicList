//! 播放器模式主区域：播放队列 + 音乐库

use crate::app::i18n::trf;
use crate::app::i18n::tr;
use crate::app::table::{
    inline_empty, track_matches_search, track_row_player, track_table_header_player, RowAction,
};
use crate::app::theme::Palette;
use crate::app::widgets::*;
use crate::app::{AddTarget, ConfirmAction, DragSource, MusicListApp, ToastKind};
use crate::controller::PlaySource;
use crate::model::{LibraryEntry, RepeatMode, SmartList};
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Rect, RichText, Sense,
    Ui,
};

#[derive(Clone, Debug)]
enum LibAction {
    Play(String),
    SetRating(String, u8),
    AddToQueue(String),
    RemoveEntry(String),
    Select(String),
}

enum QueueHeadAction {
    Clear,
    RemoveSelected,
    AddFiles,
    AddFolder,
    ToggleShuffle,
    CycleRepeat,
}

struct LibCols {
    title: f32,
    artist: f32,
    album: f32,
    dur: f32,
    folder: f32,
}

fn lib_cols(width: f32, hidden: u16) -> LibCols {
    let hide = |bit: u16, w: f32| if hidden & bit != 0 { 0.0 } else { w };
    let dur = hide(4, 56.0);
    let folder = hide(8, 96.0);
    let artist = hide(1, 120.0);
    let album = hide(2, 110.0);
    let title = (width - dur - folder - artist - album - 12.0).max(100.0);
    LibCols {
        title,
        artist,
        album,
        dur,
        folder,
    }
}

/// 点击表头切换排序：同列 升序 → 降序 → 取消排序
fn toggle_sort(cur: Option<(u8, bool)>, col: u8) -> Option<(u8, bool)> {
    match cur {
        Some((c, true)) if c == col => Some((col, false)),
        Some((c, false)) if c == col => None,
        _ => Some((col, true)),
    }
}

/// 音乐库表头：点击列名返回列索引（1 标题 / 2 艺术家 / 3 专辑 / 4 时长 / 5 文件夹）
fn library_header(
    ui: &mut Ui,
    p: &Palette,
    width: f32,
    sort: Option<(u8, bool)>,
    hidden: u16,
) -> Option<u8> {
    let cols = lib_cols(width, hidden);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
    let painter = ui.painter().clone();
    let font = FontId::proportional(11.5);
    let items: [(String, f32, bool, u8); 5] = [
        (tr("标题"), cols.title, true, 1),
        (tr("艺术家"), cols.artist, true, 2),
        (tr("专辑"), cols.album, true, 3),
        (tr("时长"), cols.dur, false, 4),
        (tr("文件夹"), cols.folder, true, 5),
    ];
    let mut clicked = None;
    let mut x = rect.left() + 4.0;
    for (text, w, left, col) in items {
        if w <= 0.0 {
            continue;
        }
        let r = Rect::from_min_size(pos2(x, rect.top()), vec2(w, rect.height()));
        let resp = ui.interact(r, ui.id().with(("th_lib", col)), Sense::click());
        if resp.clicked() {
            clicked = Some(col);
        }
        if resp.hovered() {
            painter.rect_filled(r.shrink2(vec2(2.0, 4.0)), CornerRadius::same(4), p.hover);
        }
        let active = sort.map(|(c, _)| c == col).unwrap_or(false);
        let color = if active { p.accent } else { p.text_secondary };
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

fn cell_clipped(
    painter: &egui::Painter,
    rect: Rect,
    x: f32,
    w: f32,
    text: &str,
    color: Color32,
) {
    let r = Rect::from_min_size(pos2(x, rect.top()), vec2(w, rect.height()));
    let clipped = painter.with_clip_rect(r.shrink2(vec2(4.0, 2.0)));
    let g = clipped.layout_no_wrap(text.to_string(), FontId::proportional(12.5), color);
    clipped.galley(
        pos2(r.left() + 6.0, r.center().y - g.size().y / 2.0),
        g,
        color,
    );
}

struct LibHit {
    clicked: bool,
    double_clicked: bool,
}

fn library_row(
    ui: &mut Ui,
    p: &Palette,
    width: f32,
    entry: &LibraryEntry,
    playing: bool,
    selected: bool,
    actions: &mut Vec<LibAction>,
    hidden: u16,
) -> LibHit {
    let cols = lib_cols(width, hidden);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
    let clicked = resp.clicked();
    let double = resp.double_clicked();
    let hovered = resp.hovered();
    let painter = ui.painter();
    let radius = CornerRadius::same(6);
    if selected {
        painter.rect_filled(rect, radius, p.selection);
    } else if hovered {
        painter.rect_filled(rect, radius, p.hover);
    }
    if playing {
        let bar = Rect::from_min_size(
            pos2(rect.left() + 1.0, rect.top() + 5.0),
            vec2(3.0, rect.height() - 10.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), p.accent);
        paint_icon(
            painter,
            Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(11.0, 11.0)),
            Icon::Play,
            p.accent,
        );
    }
    let mut x = rect.left() + 4.0;
    let title_color = if playing { p.accent } else { p.text };
    cell_clipped(painter, rect, x, cols.title, &entry.title, title_color);
    x += cols.title;
    if cols.artist > 0.0 {
        let artist = if entry.artist.is_empty() { "—" } else { &entry.artist };
        cell_clipped(
            painter,
            rect,
            x,
            cols.artist,
            artist,
            if entry.artist.is_empty() { p.text_tertiary } else { p.text_secondary },
        );
    }
    x += cols.artist;
    if cols.album > 0.0 {
        let album = if entry.album.is_empty() { "—" } else { &entry.album };
        cell_clipped(
            painter,
            rect,
            x,
            cols.album,
            album,
            if entry.album.is_empty() { p.text_tertiary } else { p.text_secondary },
        );
    }
    x += cols.album;
    if cols.dur > 0.0 {
        let dur = entry
            .duration
            .map(fmt_time)
            .unwrap_or_else(|| "—".to_string());
        let dur_rect = Rect::from_min_size(pos2(x, rect.top()), vec2(cols.dur, rect.height()));
        painter.text(
            dur_rect.center(),
            Align2::CENTER_CENTER,
            dur,
            FontId::proportional(12.0),
            p.text_secondary,
        );
    }
    x += cols.dur;
    if cols.folder > 0.0 {
        let folder = crate::app::sidebar::folder_display_name(&entry.folder);
        cell_clipped(painter, rect, x, cols.folder, &folder, p.text_tertiary);
    }

    let path = entry.path.clone();
    resp.context_menu(|ui| {
        if ui.button(tr("立即播放")).clicked() {
            actions.push(LibAction::Play(path.clone()));
            ui.close_menu();
        }
        if ui.button(tr("添加到队列")).clicked() {
            actions.push(LibAction::AddToQueue(path.clone()));
            ui.close_menu();
        }
        ui.separator();
        ui.label(&tr("评分"));
        ui.horizontal(|ui| {
            for star in 1..=5u8 {
                let label = if star <= entry.rating { "★" } else { "☆" };
                if ui.button(label).clicked() {
                    actions.push(LibAction::SetRating(path.clone(), star));
                    ui.close_menu();
                }
            }
            if ui.button(tr("清除")).clicked() {
                actions.push(LibAction::SetRating(path.clone(), 0));
                ui.close_menu();
            }
        });
        ui.separator();
        if ui.button(tr("从音乐库移除")).clicked() {
            actions.push(LibAction::RemoveEntry(path.clone()));
            ui.close_menu();
        }
    });

    LibHit {
        clicked,
        double_clicked: double,
    }
}

impl MusicListApp {
    /// 智能列表匹配（纯函数，便于测试）
    pub fn smart_matches(smart: &SmartList, e: &LibraryEntry, now_secs: u64) -> bool {
        match smart {
            SmartList::All => true,
            SmartList::RecentlyAdded { days } => {
                now_secs.saturating_sub(e.mtime) <= (*days as u64) * 86400
            }
            SmartList::MostPlayed => e.play_count > 0,
            SmartList::HighlyRated { min } => e.rating >= *min,
            SmartList::Unrated => e.rating == 0,
            SmartList::ByArtist(v) => e.artist.eq_ignore_ascii_case(v),
            SmartList::ByAlbum(v) => e.album.eq_ignore_ascii_case(v),
            SmartList::ByYear(y) => e.year == Some(*y),
            SmartList::ByFolder(v) => e.folder == *v,
        }
    }

    pub fn ui_player_mode(&mut self, ui: &mut Ui) {
        let p = self.p;
        let avail_w = (ui.available_width() - 28.0).max(360.0);
        let avail_h = (ui.available_height() - 12.0).max(240.0);
        let queue_h = (avail_h * 0.44).clamp(140.0, (avail_h - 140.0).max(140.0));
        let lib_h = (avail_h - queue_h - 10.0).max(120.0);

        ui.add_space(8.0);

        let now = self.controller.now.clone();
        let paused = self.controller.paused;
        let playing_item = match now.as_ref().map(|n| &n.source) {
            Some(PlaySource::Player { .. }) => now.as_ref().map(|n| n.item_id),
            _ => None,
        };
        let playing_index = match now.as_ref().map(|n| &n.source) {
            Some(PlaySource::Player { index }) => Some(*index),
            _ => None,
        };

        let mut row_actions: Vec<RowAction> = Vec::new();
        let mut head_actions: Vec<QueueHeadAction> = Vec::new();
        let mut click_events: Vec<(u64, egui::Modifiers)> = Vec::new();
        let mut drag_start: Option<u64> = None;
        let mut queue_area = Rect::NOTHING;
        let mut queue_row_rects: Vec<(u64, Rect)> = Vec::new();
        let mut queue_visible_indices: Vec<usize> = Vec::new();
        // 列显示配置（表格底部统一写回，避免与队列数据的不可变借用冲突）
        let mut queue_hidden = self.data.settings.queue_hidden_cols;
        let mut lib_hidden = self.data.settings.lib_hidden_cols;

        // ---------- 播放队列卡片 ----------
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            Frame::new()
                .fill(p.card_bg)
                .stroke(egui::Stroke::new(1.0_f32, p.border))
                .corner_radius(CornerRadius::same(8))
                .show(ui, |ui| {
                    ui.set_min_size(vec2(avail_w, queue_h));
                    ui.set_max_size(vec2(avail_w, queue_h));
                    ui.vertical(|ui| {
                    ui.set_width(avail_w);
                    let queue = &self.data.player.queue;
                    let total_dur: f64 = queue.iter().filter_map(|t| t.clip_len()).sum();
                    let sel_count = queue.iter().filter(|t| self.is_selected(t.id)).count();
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        ui.label(RichText::new(tr("播放队列")).size(14.0).strong().color(p.text));
                        ui.label(
                            RichText::new(trf("{} 首 · {}", &[&queue.len(), &fmt_time(total_dur)]))
                                .size(11.5)
                                .color(p.text_tertiary),
                        );
                        if sel_count > 1 {
                            ui.label(
                                RichText::new(format!("· 已选 {sel_count} 首"))
                                    .size(11.5)
                                    .color(p.accent),
                            );
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(12.0);
                            // 重复模式：关 / 列表循环 / 单曲循环
                            let repeat_label = match self.data.settings.player_repeat {
                                RepeatMode::Off => "↻ 关",
                                RepeatMode::All => "↻ 列表",
                                RepeatMode::One => "↻ 单曲",
                            };
                            if btn_small(ui, repeat_label, &p).clicked() {
                                head_actions.push(QueueHeadAction::CycleRepeat);
                            }
                            // 随机播放
                            let shuffle_label = if self.data.settings.player_shuffle {
                                "🔀 随机"
                            } else {
                                "🔀 顺序"
                            };
                            if btn_small(ui, shuffle_label, &p)
                                .on_hover_text(&tr("随机播放：下一首从队列中随机选取（不重复当前曲目）"))
                                .clicked()
                            {
                                head_actions.push(QueueHeadAction::ToggleShuffle);
                            }
                            ui.menu_button(
                                RichText::new(tr("列")).size(11.5).color(p.text_secondary),
                                |ui| {
                                    for (bit, label) in [
                                        (1u16, "艺术家"),
                                        (2, "专辑"),
                                        (4, "时长"),
                                        (8, "音量"),
                                        (16, "循环"),
                                    ] {
                                        let mut vis = queue_hidden & bit == 0;
                                        if ui.checkbox(&mut vis, label).changed() {
                                            if vis {
                                                queue_hidden &= !bit;
                                            } else {
                                                queue_hidden |= bit;
                                            }
                                        }
                                    }
                                    ui.separator();
                                    if ui.button(tr("显示全部列")).clicked() {
                                        queue_hidden = 0;
                                        ui.close_menu();
                                    }
                                },
                            )
                            .response
                            .on_hover_text(tr("选择要显示的表格列"));
                            if btn_small(ui, &tr("清空队列"), &p).clicked() {
                                head_actions.push(QueueHeadAction::Clear);
                            }
                            let remove_label = if sel_count > 1 {
                                trf("移除选中 ({sel_count})", &[&sel_count])
                            } else {
                                tr("移除选中")
                            };
                            if btn_small(ui, &remove_label, &p).clicked() {
                                head_actions.push(QueueHeadAction::RemoveSelected);
                            }
                            if btn_small(ui, &tr("＋ 添加文件夹"), &p).clicked() {
                                head_actions.push(QueueHeadAction::AddFolder);
                            }
                            if btn_primary_small(ui, &tr("＋ 添加文件"), &p).clicked() {
                                head_actions.push(QueueHeadAction::AddFiles);
                            }
                        });
                    });
                    ui.add_space(4.0);
                    // 队列搜索（Ctrl+F 在播放器模式聚焦音乐库搜索，此处提供队列内过滤）
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        let _ = ui
                            .add(
                                egui::TextEdit::singleline(&mut self.queue_search)
                                    .hint_text(&tr("搜索队列：标题 / 艺术家 / 专辑"))
                                    .desired_width(230.0),
                            )
                            .on_hover_text(&tr("搜索队列中的标题 / 艺术家 / 专辑 / 文件名 / 标记名"));
                        let q = self.queue_search.trim().to_lowercase();
                        if !q.is_empty() {
                            let matched = queue
                                .iter()
                                .filter(|t| track_matches_search(t, &q))
                                .count();
                            ui.label(
                                RichText::new(trf("匹配 {} / {} 首", &[&matched, &queue.len()]))
                                    .size(11.5)
                                    .color(p.accent),
                            );
                            if btn_small(ui, &tr("清除"), &p).clicked() {
                                self.queue_search.clear();
                            }
                        }
                    });
                    ui.add_space(4.0);
                    hline(ui, &p);
                    let inner_w = (avail_w - 20.0).max(300.0);
                    let mut hdr_click: Option<u8> = None;
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        hdr_click =
                            track_table_header_player(ui, &p, inner_w, self.queue_sort, queue_hidden);
                    });
                    if let Some(col) = hdr_click {
                        self.queue_sort = toggle_sort(self.queue_sort, col);
                    }
                    hline(ui, &p);
                    let scroll_h = (ui.available_height() - 32.0).max(50.0);
                    let queue_query = self.queue_search.trim().to_lowercase();
                    let queue_filtering = !queue_query.is_empty();
                    let mut matched: Vec<usize> = queue
                        .iter()
                        .enumerate()
                        .filter(|(_, t)| {
                            !queue_filtering || track_matches_search(t, &queue_query)
                        })
                        .map(|(i, _)| i)
                        .collect();
                    if queue.is_empty() || matched.is_empty() {
                        let (icon, title, desc) = if queue.is_empty() {
                            (
                                Icon::Music,
                                "播放队列是空的",
                                "在下方音乐库中双击曲目，或点击「添加文件」/ 把音频拖进窗口",
                            )
                        } else {
                            (
                                Icon::Search,
                                "没有匹配的曲目",
                                "换个关键词，或点击「清除」恢复完整队列",
                            )
                        };
                        egui::ScrollArea::vertical()
                            .id_salt("queue_scroll")
                            .max_height(scroll_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                queue_area = ui.max_rect();
                                inline_empty(ui, icon, title, desc, &p);
                            });
                    } else {
                        // 视图排序（不修改队列数据）
                        if let Some((col, asc)) = self.queue_sort {
                            matched.sort_by(|a, b| {
                                let ta = &queue[*a];
                                let tb = &queue[*b];
                                let ord = match col {
                                    1 => ta
                                        .title
                                        .to_lowercase()
                                        .cmp(&tb.title.to_lowercase()),
                                    2 => ta
                                        .artist
                                        .to_lowercase()
                                        .cmp(&tb.artist.to_lowercase()),
                                    3 => ta
                                        .album
                                        .to_lowercase()
                                        .cmp(&tb.album.to_lowercase()),
                                    4 => ta
                                        .duration
                                        .unwrap_or(0.0)
                                        .partial_cmp(&tb.duration.unwrap_or(0.0))
                                        .unwrap_or(std::cmp::Ordering::Equal),
                                    5 => ta
                                        .gain_db
                                        .partial_cmp(&tb.gain_db)
                                        .unwrap_or(std::cmp::Ordering::Equal),
                                    6 => ta.loop_track.cmp(&tb.loop_track),
                                    _ => std::cmp::Ordering::Equal,
                                };
                                if asc {
                                    ord
                                } else {
                                    ord.reverse()
                                }
                            });
                        }
                        // 虚拟滚动：仅渲染可见行
                        ui.spacing_mut().item_spacing.y = 0.0;
                        egui::ScrollArea::vertical()
                            .id_salt("queue_scroll")
                            .max_height(scroll_h)
                            .auto_shrink([false, false])
                            .show_rows(ui, 32.0, matched.len() + 1, |ui, range| {
                                queue_area = ui.max_rect();
                                for row in range {
                                    if row >= matched.len() {
                                        // 末尾留白行：滚到底时最后一项不贴边
                                        ui.add_space(SCROLL_PAD);
                                        continue;
                                    }
                                    let i = matched[row];
                                    let item = &queue[i];
                                    queue_visible_indices.push(i);
                                    let is_playing = playing_item == Some(item.id);
                                    let selected = self.is_selected(item.id);
                                    ui.horizontal(|ui| {
                                        ui.add_space(10.0);
                                        let hit = track_row_player(
                                            ui,
                                            &p,
                                            inner_w,
                                            item,
                                            i,
                                            is_playing,
                                            paused,
                                            selected,
                                            &mut row_actions,
                                            queue_hidden,
                                        );
                                        queue_row_rects.push((item.id, hit.rect));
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
                            });
                    }
                    ui.add_space(4.0);
                    hline(ui, &p);
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new(trf(
                                "共 {} 首 · 总时长 {}",
                                &[&queue.len(), &fmt_time(total_dur)]
                            ))
                            .size(11.5)
                            .color(p.text_tertiary),
                        );
                        if let Some(idx) = playing_index {
                            if idx < queue.len() {
                                ui.label(
                                    RichText::new(trf("· 正在播放第 {} 首", &[&(idx + 1)]))
                                        .size(11.5)
                                        .color(p.accent),
                                );
                            }
                        }
                    });
                    });
                });
        });

        ui.add_space(10.0);

        // ---------- 音乐库卡片 ----------
        let mut lib_actions: Vec<LibAction> = Vec::new();
        let mut lib_head: Vec<&'static str> = Vec::new();

        let selected_folder = self.selected_folder.clone();
        let selected_smart = self.selected_smart.clone();
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let search = self.search.trim().to_lowercase();
        let mut filtered: Vec<usize> = self
            .data
            .player
            .library
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                if let Some(smart) = &selected_smart {
                    if !Self::smart_matches(smart, e, now_secs) {
                        return false;
                    }
                } else if let Some(folder) = &selected_folder {
                    if &e.folder != folder {
                        return false;
                    }
                }
                if !search.is_empty() {
                    let hay = format!(
                        "{} {} {} {}",
                        e.title.to_lowercase(),
                        e.artist.to_lowercase(),
                        e.album.to_lowercase(),
                        e.path.to_lowercase()
                    );
                    if !hay.contains(&search) {
                        return false;
                    }
                }
                true
            })
            .map(|(i, _)| i)
            .collect();
        let total_lib = self.data.player.library.len();
        let playing_path: Option<String> = playing_item
            .and_then(|id| self.data.player.queue.iter().find(|t| t.id == id))
            .map(|t| t.path.to_string_lossy().to_string());
        let library_selected = self.library_selected.clone();

        ui.horizontal(|ui| {
            ui.add_space(14.0);
            Frame::new()
                .fill(p.card_bg)
                .stroke(egui::Stroke::new(1.0_f32, p.border))
                .corner_radius(CornerRadius::same(8))
                .show(ui, |ui| {
                    ui.set_min_size(vec2(avail_w, lib_h));
                    ui.set_max_size(vec2(avail_w, lib_h));
                    ui.vertical(|ui| {
                    ui.set_width(avail_w);
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        ui.label(RichText::new(tr("音乐库")).size(14.0).strong().color(p.text));
                        ui.label(
                            RichText::new(trf("{} / {} 首", &[&filtered.len(), &total_lib]))
                                .size(11.5)
                                .color(p.text_tertiary),
                        );
                        ui.add_space(8.0);
                        let search_resp = ui
                            .add(
                                egui::TextEdit::singleline(&mut self.search)
                                    .hint_text(tr("搜索音乐（Ctrl+F）"))
                                    .desired_width(190.0),
                            )
                            .on_hover_text(&tr("搜索标题 / 艺术家 / 专辑 / 文件夹"));
                        if self.focus_search {
                            search_resp.request_focus();
                            self.focus_search = false;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(12.0);
                            ui.menu_button(
                                RichText::new(tr("列")).size(11.5).color(p.text_secondary),
                                |ui| {
                                    for (bit, label) in [
                                        (1u16, "艺术家"),
                                        (2, "专辑"),
                                        (4, "时长"),
                                        (8, "文件夹"),
                                    ] {
                                        let mut vis = lib_hidden & bit == 0;
                                        if ui.checkbox(&mut vis, label).changed() {
                                            if vis {
                                                lib_hidden &= !bit;
                                            } else {
                                                lib_hidden |= bit;
                                            }
                                        }
                                    }
                                    ui.separator();
                                    if ui.button(tr("显示全部列")).clicked() {
                                        lib_hidden = 0;
                                        ui.close_menu();
                                    }
                                },
                            )
                            .response
                            .on_hover_text(tr("选择要显示的表格列"));
                            if btn(ui, &tr("立即播放"), &p).clicked() {
                                lib_head.push("play_selected");
                            }
                            if btn(ui, &tr("添加到队列"), &p).clicked() {
                                lib_head.push("add_selected");
                            }
                            if btn(ui, &tr("＋ 添加文件夹"), &p).clicked() {
                                lib_head.push("add_folder");
                            }
                            if btn(ui, &tr("＋ 添加文件"), &p).clicked() {
                                lib_head.push("add_files");
                            }
                        });
                    });
                    ui.add_space(6.0);
                    hline(ui, &p);
                    let inner_w = (avail_w - 20.0).max(300.0);
                    let mut lib_hdr_click: Option<u8> = None;
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        lib_hdr_click = library_header(ui, &p, inner_w, self.library_sort, lib_hidden);
                    });
                    if let Some(col) = lib_hdr_click {
                        self.library_sort = toggle_sort(self.library_sort, col);
                    }
                    // 视图排序（不修改音乐库数据）
                    if let Some((col, asc)) = self.library_sort {
                        let lib = &self.data.player.library;
                        filtered.sort_by(|a, b| {
                            let ea = &lib[*a];
                            let eb = &lib[*b];
                            let ord = match col {
                                1 => ea.title.to_lowercase().cmp(&eb.title.to_lowercase()),
                                2 => ea
                                    .artist
                                    .to_lowercase()
                                    .cmp(&eb.artist.to_lowercase()),
                                3 => ea.album.to_lowercase().cmp(&eb.album.to_lowercase()),
                                4 => ea
                                    .duration
                                    .unwrap_or(0.0)
                                    .partial_cmp(&eb.duration.unwrap_or(0.0))
                                    .unwrap_or(std::cmp::Ordering::Equal),
                                5 => ea.folder.to_lowercase().cmp(&eb.folder.to_lowercase()),
                                _ => std::cmp::Ordering::Equal,
                            };
                            if asc {
                                ord
                            } else {
                                ord.reverse()
                            }
                        });
                    }
                    hline(ui, &p);
                    let scroll_h = (ui.available_height() - 32.0).max(50.0);
                    if total_lib == 0 || filtered.is_empty() {
                        egui::ScrollArea::vertical()
                            .id_salt("library_scroll")
                            .max_height(scroll_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                if total_lib == 0 {
                                    if self.data.player.folders.is_empty() {
                                        inline_empty(
                                            ui,
                                            Icon::Folder,
                                            &tr("音乐库是空的"),
                                            &tr("点击「添加文件夹」扫描本地音乐，或直接添加音频文件到队列"),
                                            &p,
                                        );
                                    } else {
                                        inline_empty(
                                            ui,
                                            Icon::Search,
                                            "正在等待扫描结果",
                                            "扫描完成后音乐会自动出现在这里，也可以在左侧重新扫描",
                                            &p,
                                        );
                                    }
                                } else {
                                    inline_empty(
                                        ui,
                                        Icon::Search,
                                        "没有匹配的曲目",
                                        "换个关键词，或在左侧选择「全部音乐」",
                                        &p,
                                    );
                                }
                            });
                    } else {
                        // 虚拟滚动：仅渲染可见行
                        ui.spacing_mut().item_spacing.y = 0.0;
                        egui::ScrollArea::vertical()
                            .id_salt("library_scroll")
                            .max_height(scroll_h)
                            .auto_shrink([false, false])
                            .show_rows(ui, 30.0, filtered.len() + 1, |ui, range| {
                                for row in range {
                                    if row >= filtered.len() {
                                        ui.add_space(SCROLL_PAD);
                                        continue;
                                    }
                                    let idx = filtered[row];
                                    let entry = &self.data.player.library[idx];
                                    let is_playing = playing_path
                                        .as_deref()
                                        .map(|pp| pp == entry.path)
                                        .unwrap_or(false);
                                    let selected = library_selected
                                        .as_deref()
                                        .map(|sp| sp == entry.path)
                                        .unwrap_or(false);
                                    ui.horizontal(|ui| {
                                        ui.add_space(10.0);
                                        let hit = library_row(
                                            ui,
                                            &p,
                                            inner_w,
                                            entry,
                                            is_playing,
                                            selected,
                                            &mut lib_actions,
                                            lib_hidden,
                                        );
                                        if hit.clicked {
                                            lib_actions.push(LibAction::Select(entry.path.clone()));
                                        }
                                        if hit.double_clicked {
                                            lib_actions.push(LibAction::Play(entry.path.clone()));
                                        }
                                    });
                                }
                            });
                    }
                    });
                });
        });

        // 应用队列交互
        self.queue_rect = queue_area;
        self.queue_rows = queue_row_rects;
        self.queue_visible_indices = queue_visible_indices;
        if let Some(id) = drag_start {
            self.start_drag_track(DragSource::Queue, id);
        }
        let order: Vec<u64> = self
            .queue_visible_indices
            .iter()
            .filter_map(|i| self.data.player.queue.get(*i))
            .map(|t| t.id)
            .collect();
        for (id, modifiers) in click_events {
            self.handle_row_select(id, modifiers, &order);
        }
        for a in head_actions {
            self.apply_queue_head_action(a);
        }
        self.apply_queue_row_actions(row_actions);
        self.apply_lib_actions(lib_actions, lib_head);
        // 列显示配置写回（仅在变化时）
        if queue_hidden != self.data.settings.queue_hidden_cols {
            self.data.settings.queue_hidden_cols = queue_hidden;
            self.mark_dirty();
        }
        if lib_hidden != self.data.settings.lib_hidden_cols {
            self.data.settings.lib_hidden_cols = lib_hidden;
            self.mark_dirty();
        }
    }

    fn apply_queue_head_action(&mut self, action: QueueHeadAction) {
        // 演出锁定：队列结构编辑全部拦截
        if self.block_edit("播放队列编辑") {
            return;
        }
        match action {
            QueueHeadAction::Clear => {
                if self.data.player.queue.is_empty() {
                    return;
                }
                self.open_confirm(
                    "清空播放队列",
                    "确定清空播放队列吗？不会删除音乐库中的曲目。",
                    "清空",
                    ConfirmAction::ClearQueue,
                );
            }
            QueueHeadAction::RemoveSelected => {
                let ids: Vec<u64> = self
                    .data
                    .player
                    .queue
                    .iter()
                    .filter(|t| self.is_selected(t.id))
                    .map(|t| t.id)
                    .collect();
                if ids.is_empty() {
                    self.show_toast(ToastKind::Info, tr("请先在队列中选择要移除的曲目"));
                    return;
                }
                for id in ids {
                    if let Some(pos) = self.data.player.queue.iter().position(|t| t.id == id) {
                        let removed = self.data.player.queue.remove(pos);
                        self.controller
                            .on_item_removed(self.engine.as_ref(), removed.id);
                        self.remove_from_selection(removed.id);
                    }
                }
                self.mark_dirty();
                self.sync_playback_index();
            }
            QueueHeadAction::AddFiles => self.pick_files(AddTarget::Queue),
            QueueHeadAction::AddFolder => self.pick_folder(AddTarget::Queue),
            QueueHeadAction::ToggleShuffle => {
                self.data.settings.player_shuffle = !self.data.settings.player_shuffle;
                self.mark_dirty();
            }
            QueueHeadAction::CycleRepeat => {
                self.data.settings.player_repeat = match self.data.settings.player_repeat {
                    RepeatMode::Off => RepeatMode::All,
                    RepeatMode::All => RepeatMode::One,
                    RepeatMode::One => RepeatMode::Off,
                };
                self.mark_dirty();
            }
        }
    }

    fn apply_queue_row_actions(&mut self, actions: Vec<RowAction>) {
        // 演出锁定：仅允许播放与跳转标记
        let actions: Vec<RowAction> = if self.is_locked() {
            let filtered: Vec<RowAction> = actions
                .into_iter()
                .filter(|a| matches!(
                    a,
                    RowAction::Play(_)
                        | RowAction::JumpMarker { .. }
                        | RowAction::StopAfterThis(_)
                        | RowAction::PlayNext(_)
                ))
                .collect();
            if filtered.is_empty() {
                self.block_edit("播放队列编辑");
            }
            filtered
        } else {
            actions
        };
        for action in actions {
            match action {
                RowAction::Play(i) => {
                    if let Some(id) = self.data.player.queue.get(i).map(|t| t.id) {
                        self.select_single(id);
                    }
                    self.controller
                        .play_player(self.engine.as_ref(), &self.data, i);
                }
                RowAction::OpenWave(i) => {
                    if let Some(id) = self.data.player.queue.get(i).map(|t| t.id) {
                        self.select_single(id);
                        self.open_wave_editor(id);
                    }
                }
                RowAction::MoveUp(i) => self.move_queue_item(i, -1),
                RowAction::MoveDown(i) => self.move_queue_item(i, 1),
                RowAction::Duplicate(i) => self.duplicate_queue_item(i),
                RowAction::Delete(i) => self.delete_queue_item(i),
                RowAction::MoveToGroup { .. } => {}
                RowAction::JumpMarker { index, time } => {
                    if let Some(id) = self.data.player.queue.get(index).map(|t| t.id) {
                        self.jump_to_marker(id, time);
                    }
                }
                RowAction::StopAfterThis(index) => {
                    // 若当前播放的不是这首，先播放它再标记停止；否则直接标记
                    let target_id = self.data.player.queue.get(index).map(|t| t.id);
                    let is_current = self
                        .controller
                        .now
                        .as_ref()
                        .map(|n| Some(n.item_id) == target_id)
                        .unwrap_or(false);
                    if !is_current {
                        self.controller
                            .play_player(self.engine.as_ref(), &self.data, index);
                    }
                    self.controller.request_stop_after_current();
                    self.show_toast(ToastKind::Info, tr("播放完这首后停止"));
                }
                RowAction::PlayNext(index) => {
                    self.controller.next(self.engine.as_ref(), &self.data);
                    let _ = index;
                }
            }
        }
    }

    pub fn move_queue_item(&mut self, index: usize, delta: i32) {
        let len = self.data.player.queue.len() as i32;
        let target = index as i32 + delta;
        if target < 0 || target >= len {
            return;
        }
        self.data.player.queue.swap(index, target as usize);
        self.mark_dirty();
        self.sync_playback_index();
    }

    fn duplicate_queue_item(&mut self, index: usize) {
        if index >= self.data.player.queue.len() {
            return;
        }
        let new_id = self.data.new_id();
        let mut copy = self.data.player.queue[index].clone();
        copy.id = new_id;
        copy.title = trf("{} (副本)", &[&copy.title]);
        self.data.player.queue.insert(index + 1, copy);
        self.mark_dirty();
        self.sync_playback_index();
    }

    fn delete_queue_item(&mut self, index: usize) {
        if index >= self.data.player.queue.len() {
            return;
        }
        let removed = self.data.player.queue.remove(index);
        self.controller
            .on_item_removed(self.engine.as_ref(), removed.id);
        self.remove_from_selection(removed.id);
        self.mark_dirty();
        self.sync_playback_index();
    }

    fn apply_lib_actions(&mut self, actions: Vec<LibAction>, head: Vec<&'static str>) {
        // 演出锁定：音乐库仅允许选择与播放，其余编辑动作拦截
        let (actions, head) = if self.is_locked() {
            let head_kept: Vec<&'static str> = head
                .iter()
                .copied()
                .filter(|h| *h == "play_selected")
                .collect();
            if head_kept.len() != head.len() {
                self.block_edit("音乐库编辑");
            }
            let kept: Vec<LibAction> = actions
                .into_iter()
                .filter(|a| matches!(a, LibAction::Play(_) | LibAction::Select(_)))
                .collect();
            (kept, head_kept)
        } else {
            (actions, head)
        };
        for a in actions {
            match a {
                LibAction::Select(path) => {
                    self.library_selected = Some(path);
                    self.clear_selection();
                }
                LibAction::Play(path) => self.play_library_path(&path),
                LibAction::SetRating(path, rating) => {
                    if let Some(e) = self.data.player.library.iter_mut().find(|e| e.path == path) {
                        e.rating = rating;
                        self.mark_dirty();
                    }
                }
                LibAction::AddToQueue(path) => {
                    if let Some(entry) = self
                        .data
                        .player
                        .library
                        .iter()
                        .find(|e| e.path == path)
                        .cloned()
                    {
                        self.add_library_to_queue(vec![entry], false);
                    }
                }
                LibAction::RemoveEntry(path) => {
                    self.data.player.library.retain(|e| e.path != path);
                    if self.library_selected.as_deref() == Some(path.as_str()) {
                        self.library_selected = None;
                    }
                    self.mark_dirty();
                }
            }
        }
        for h in head {
            match h {
                "add_files" => self.pick_files(AddTarget::Queue),
                "add_folder" => self.add_library_folder(),
                "add_selected" => {
                    if let Some(path) = self.library_selected.clone() {
                        if let Some(entry) = self
                            .data
                            .player
                            .library
                            .iter()
                            .find(|e| e.path == path)
                            .cloned()
                        {
                            self.add_library_to_queue(vec![entry], false);
                        }
                    } else {
                        self.show_toast(ToastKind::Info, tr("请先在音乐库中选择一首曲目"));
                    }
                }
                "play_selected" => {
                    if let Some(path) = self.library_selected.clone() {
                        self.play_library_path(&path);
                    } else {
                        self.show_toast(ToastKind::Info, tr("请先在音乐库中选择一首曲目"));
                    }
                }
                _ => {}
            }
        }
    }

    /// 库曲目播放计数 +1 并记录最近播放时间
    fn note_library_played(&mut self, path: &str) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if let Some(e) = self.data.player.library.iter_mut().find(|e| e.path == path) {
            e.play_count = e.play_count.saturating_add(1);
            e.last_played = now;
            self.mark_dirty();
        }
    }

    fn play_library_path(&mut self, path: &str) {
        self.note_library_played(path);
        // 队列中已有相同路径则直接播放，否则加入队列后播放
        if let Some(idx) = self
            .data
            .player
            .queue
            .iter()
            .position(|t| t.path.to_string_lossy() == path)
        {
            if let Some(id) = self.data.player.queue.get(idx).map(|t| t.id) {
                self.select_single(id);
            }
            self.controller
                .play_player(self.engine.as_ref(), &self.data, idx);
            return;
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(rating: u8, play_count: u32, mtime: u64) -> LibraryEntry {
        LibraryEntry {
            path: "a.mp3".into(),
            title: "A".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            duration: None,
            folder: "F".into(),
            mtime,
            year: Some(2020),
            rating,
            play_count,
            last_played: 0,
        }
    }

    #[test]
    fn smart_list_matches() {
        let e = entry(4, 3, 1000);
        let now = 1000 + 3 * 86400;
        assert!(MusicListApp::smart_matches(&SmartList::All, &e, now));
        assert!(MusicListApp::smart_matches(&SmartList::RecentlyAdded { days: 7 }, &e, now));
        assert!(!MusicListApp::smart_matches(&SmartList::RecentlyAdded { days: 1 }, &e, now));
        assert!(MusicListApp::smart_matches(&SmartList::MostPlayed, &e, now));
        assert!(MusicListApp::smart_matches(&SmartList::HighlyRated { min: 4 }, &e, now));
        assert!(!MusicListApp::smart_matches(&SmartList::Unrated, &e, now));
        assert!(MusicListApp::smart_matches(&SmartList::ByArtist("artist".into()), &e, now));
        assert!(MusicListApp::smart_matches(&SmartList::ByAlbum("Album".into()), &e, now));
        assert!(MusicListApp::smart_matches(&SmartList::ByYear(2020), &e, now));
        assert!(MusicListApp::smart_matches(&SmartList::ByFolder("F".into()), &e, now));
        let e2 = entry(0, 0, 1000);
        assert!(MusicListApp::smart_matches(&SmartList::Unrated, &e2, now));
        assert!(!MusicListApp::smart_matches(&SmartList::MostPlayed, &e2, now));
    }
}
