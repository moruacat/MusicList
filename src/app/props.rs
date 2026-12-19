//! 右侧属性面板：单曲音量、起始段、淡入淡出、10 段均衡器、循环

use crate::app::theme::Palette;
use crate::app::widgets::*;
use crate::app::MusicListApp;
use crate::model::*;
use egui::{pos2, vec2, Align, Align2, CornerRadius, FontId, Layout, Rect, RichText, Sense, Ui};

fn section_title(ui: &mut Ui, p: &Palette, title: &str) {
    ui.label(RichText::new(title).size(12.0).strong().color(p.text_secondary));
    ui.add_space(2.0);
}

/// 属性面板选项卡栏：属性 / 均衡器 / 标记与选区
fn props_tab_bar(ui: &mut Ui, p: &Palette, tab: &mut u8, lead: f32) {
    ui.horizontal(|ui| {
        if lead > 0.0 {
            ui.add_space(lead);
        }
        ui.spacing_mut().item_spacing.x = 6.0;
        for (i, label) in ["属性", "均衡器", "标记与选区"].iter().enumerate() {
            let active = *tab == i as u8;
            let w = if i == 2 { 96.0 } else { 62.0 };
            let (rect, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
            {
                let painter = ui.painter();
                if active {
                    painter.rect_filled(rect, CornerRadius::same(6), p.selection);
                } else if resp.hovered() {
                    painter.rect_filled(rect, CornerRadius::same(6), p.hover);
                }
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    *label,
                    FontId::proportional(12.5),
                    if active { p.accent } else { p.text_secondary },
                );
                if active {
                    let bar = Rect::from_min_size(
                        pos2(rect.left() + 10.0, rect.bottom() - 3.0),
                        vec2(rect.width() - 20.0, 2.0),
                    );
                    painter.rect_filled(bar, CornerRadius::same(1), p.accent);
                }
            }
            if resp.clicked() {
                *tab = i as u8;
            }
        }
    });
}

fn type_badge(ui: &mut Ui, p: &Palette, text: &str) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(11.0), p.accent);
    let (r, _) = ui.allocate_exact_size(vec2(galley.size().x + 14.0, 18.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(4), p.selection);
    ui.painter()
        .text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(11.0), p.accent);
}

impl MusicListApp {
    pub fn ui_props_panel(&mut self, ui: &mut Ui) {
        let p = self.p;
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.label(RichText::new("属性").size(15.0).strong().color(p.text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(10.0);
                if self.selected_item.is_some() || self.library_selected.is_some() {
                    if icon_button(ui, Icon::Close, 24.0, &p, false, "取消选择").clicked() {
                        self.clear_selection();
                        self.library_selected = None;
                    }
                }
            });
        });
        ui.add_space(6.0);
        hline(ui, &p);
        if self.selected_item.is_some() {
            let mut tab = self.props_tab;
            props_tab_bar(ui, &p, &mut tab, 14.0);
            self.props_tab = tab;
        }
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("props_scroll")
            .auto_shrink([false, false]);
        if let Ok(v) = std::env::var("MUSICLIST_PROPS_SCROLL") {
            if let Ok(offset) = v.parse::<f32>() {
                scroll = scroll.vertical_scroll_offset(offset);
            }
        }
        scroll.show(ui, |ui| {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 14.0).max(200.0));
                        self.ui_props_body(ui);
                    });
                });
                ui.add_space(16.0);
            });
    }

    fn ui_props_body(&mut self, ui: &mut Ui) {
        let p = self.p;
        if let Some(id) = self.selected_item {
            let Some(mut item) = self.data.find_track(id).cloned() else {
                self.clear_selection();
                return;
            };
            let is_sfx = self.data.is_sfx(id);
            let mut dirty = false;
            let mut restart = false;
            let mut play_clicked = false;
            let mut open_wave = false;
            let mut add_marker = false;
            let mut jump_marker: Option<f64> = None;
            let mut remove_marker_idx: Option<usize> = None;
            let tab = self.props_tab;

            // ===== 选项卡 0：属性（名称 / 音量 / 淡入淡出 / 循环 / 自动下一首） =====
            if tab == 0 {
            // 名称
            ui.label(RichText::new("名称").size(11.5).color(p.text_tertiary));
            ui.add_space(2.0);
            if ui
                .add(
                    egui::TextEdit::singleline(&mut item.title)
                        .desired_width(f32::INFINITY)
                        .font(egui::TextStyle::Body),
                )
                .changed()
            {
                dirty = true;
            }
            ui.add_space(6.0);
            let file_name = item
                .path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            ui.horizontal(|ui| {
                type_badge(ui, &p, if is_sfx { "音效" } else { "音乐" });
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 18.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_max_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new(&file_name).size(11.5).color(p.text_tertiary),
                            )
                            .truncate(),
                        )
                        .on_hover_text(item.path.to_string_lossy().to_string());
                    },
                );
            });
            ui.add_space(2.0);
            ui.label(
                RichText::new(format!(
                    "时长 {}",
                    item.duration
                        .map(fmt_time)
                        .unwrap_or_else(|| "未知".to_string())
                ))
                .size(11.5)
                .color(p.text_tertiary),
            );
            if !item.artist.is_empty() {
                ui.label(
                    RichText::new(format!("艺术家 {}", item.artist))
                        .size(11.5)
                        .color(p.text_tertiary),
                );
            }
            if !item.album.is_empty() {
                ui.label(
                    RichText::new(format!("专辑 {}", item.album))
                        .size(11.5)
                        .color(p.text_tertiary),
                );
            }
            ui.add_space(10.0);
            hline(ui, &p);
            ui.add_space(10.0);
            } // end tab 0 名称

            // ---------- 音量 ----------
            if tab == 0 {
            section_title(ui, &p, "音量");
            let mut gain = item.gain_db;
            ui.horizontal(|ui| {
                if h_slider(ui, &mut gain, -24.0, 12.0, 146.0, &p, p.accent).changed() {
                    item.gain_db = (gain * 10.0).round() / 10.0;
                    dirty = true;
                }
                if drag_f32(ui, &mut item.gain_db, -24.0..=12.0, 0.5, " dB", 1, 72.0).changed() {
                    item.gain_db = (item.gain_db * 10.0).round() / 10.0;
                    dirty = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("范围 -24 ~ +12 dB，可直接输入")
                        .size(11.0)
                        .color(p.text_tertiary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn_small(ui, "归零", &p).clicked() {
                        item.gain_db = 0.0;
                        dirty = true;
                    }
                });
            });
            ui.add_space(10.0);
            hline(ui, &p);
            ui.add_space(10.0);
            } // end tab 0 音量

            // ---------- 起始段 ----------
            if tab == 2 {
            section_title(ui, &p, "起始段");
            let dur = item.duration.unwrap_or(0.0);
            let max_start = if dur > 0.0 {
                (dur - 0.1).max(0.0)
            } else {
                36000.0
            };
            ui.horizontal(|ui| {
                ui.add_sized(
                    vec2(30.0, 18.0),
                    egui::Label::new(RichText::new("起始").size(12.0).color(p.text_secondary)),
                );
                let resp = ui.add(
                    egui::DragValue::new(&mut item.start_time)
                        .speed(0.1)
                        .range(0.0..=max_start)
                        .suffix(" s")
                        .fixed_decimals(1),
                );
                ui.label(
                    RichText::new(fmt_time(item.start_time))
                        .size(12.0)
                        .color(p.text_tertiary),
                );
                if resp.changed() {
                    dirty = true;
                    self.trim_dirty = true;
                }
                if resp.drag_stopped() || resp.lost_focus() {
                    if self.trim_dirty {
                        restart = true;
                        self.trim_dirty = false;
                    }
                }
            });
            ui.add_space(4.0);
            let mut has_end = item.end_time.is_some();
            if toggle(ui, &mut has_end, "在指定时间结束", &p).changed() {
                item.end_time = if has_end {
                    let d = if dur > 0.0 { dur } else { item.start_time + 60.0 };
                    Some(d.max(item.start_time + 0.1))
                } else {
                    None
                };
                dirty = true;
                restart = true;
            }
            if let Some(end) = &mut item.end_time {
                let min_end = item.start_time + 0.1;
                let max_end = if dur > 0.0 {
                    dur.max(min_end + 0.1)
                } else {
                    min_end + 36000.0
                };
                ui.horizontal(|ui| {
                    ui.add_sized(
                        vec2(30.0, 18.0),
                        egui::Label::new(RichText::new("结束").size(12.0).color(p.text_secondary)),
                    );
                    let resp = ui.add(
                        egui::DragValue::new(end)
                            .speed(0.1)
                            .range(min_end..=max_end)
                            .suffix(" s")
                            .fixed_decimals(1),
                    );
                    ui.label(
                        RichText::new(fmt_time(*end))
                            .size(12.0)
                            .color(p.text_tertiary),
                    );
                    if resp.changed() {
                        dirty = true;
                        self.trim_dirty = true;
                    }
                    if resp.drag_stopped() || resp.lost_focus() {
                        if self.trim_dirty {
                            restart = true;
                            self.trim_dirty = false;
                        }
                    }
                });
            }
            ui.add_space(4.0);
            let clip_text = match item.clip_len() {
                Some(len) => {
                    let end = item.effective_end().unwrap_or(0.0);
                    format!(
                        "区间 {} → {}（{}）",
                        fmt_time(item.start_time),
                        fmt_time(end),
                        fmt_time(len)
                    )
                }
                None => format!("从 {} 开始，到结尾", fmt_time(item.start_time)),
            };
            ui.label(RichText::new(clip_text).size(11.5).color(p.text_tertiary));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if btn_primary_small(ui, "精确区段选取（波形图）…", &p).clicked() {
                    open_wave = true;
                }
                if item.has_trim() && btn_small(ui, "重置区间", &p).clicked() {
                    item.start_time = 0.0;
                    item.end_time = None;
                    dirty = true;
                    restart = true;
                }
            });
            ui.add_space(10.0);
            hline(ui, &p);
            ui.add_space(10.0);

            // ---------- 标记 ----------
            if !is_sfx {
                section_title(ui, &p, "标记（快速跳转）");
                ui.horizontal(|ui| {
                    if btn_small(ui, "＋ 添加标记", &p)
                        .on_hover_text("正在播放本曲时添加到当前播放位置，否则添加到起始点")
                        .clicked()
                    {
                        add_marker = true;
                    }
                    ui.label(
                        RichText::new(format!("{} 个", item.markers.len()))
                            .size(11.0)
                            .color(p.text_tertiary),
                    );
                });
                if item.markers.is_empty() {
                    ui.label(
                        RichText::new("还没有标记；添加后点击左侧时间即可快速跳转")
                            .size(11.0)
                            .color(p.text_tertiary),
                    );
                } else {
                    for (mi, m) in item.markers.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            if btn_small(ui, &format!("▶ {}", fmt_time(m.time)), &p)
                                .on_hover_text("点击跳转到该标记")
                                .clicked()
                            {
                                jump_marker = Some(m.time);
                            }
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut m.name)
                                        .desired_width((ui.available_width() - 30.0).max(50.0))
                                        .font(egui::TextStyle::Small),
                                )
                                .changed()
                            {
                                dirty = true;
                            }
                            if icon_button(ui, Icon::Close, 18.0, &p, false, "删除标记").clicked() {
                                remove_marker_idx = Some(mi);
                            }
                        });
                    }
                }
                ui.add_space(10.0);
                hline(ui, &p);
                ui.add_space(10.0);
            }
            } // end tab 2 标记与选区

            // ---------- 淡入淡出 ----------
            if tab == 0 {
            section_title(ui, &p, "淡入 / 淡出");
            ui.horizontal(|ui| {
                ui.add_sized(
                    vec2(30.0, 18.0),
                    egui::Label::new(RichText::new("淡入").size(12.0).color(p.text_secondary)),
                );
                let mut v = item.fade_in as f32;
                if h_slider(ui, &mut v, 0.0, 15.0, 122.0, &p, p.accent).changed() {
                    item.fade_in = ((v as f64) * 10.0).round() / 10.0;
                    dirty = true;
                }
                let mut fi = item.fade_in as f32;
                if drag_f32(ui, &mut fi, 0.0..=15.0, 0.1, " s", 1, 64.0).changed() {
                    item.fade_in = ((fi as f64) * 10.0).round() / 10.0;
                    dirty = true;
                }
            });
            ui.horizontal(|ui| {
                ui.add_sized(
                    vec2(30.0, 18.0),
                    egui::Label::new(RichText::new("淡出").size(12.0).color(p.text_secondary)),
                );
                let mut v = item.fade_out as f32;
                if h_slider(ui, &mut v, 0.0, 15.0, 122.0, &p, p.accent).changed() {
                    item.fade_out = ((v as f64) * 10.0).round() / 10.0;
                    dirty = true;
                }
                let mut fo = item.fade_out as f32;
                if drag_f32(ui, &mut fo, 0.0..=15.0, 0.1, " s", 1, 64.0).changed() {
                    item.fade_out = ((fo as f64) * 10.0).round() / 10.0;
                    dirty = true;
                }
            });
            ui.add_space(10.0);
            hline(ui, &p);
            ui.add_space(10.0);
            } // end tab 0 淡入淡出

            // ---------- 均衡器 ----------
            if tab == 1 {
            section_title(ui, &p, "均衡器（10 段）");
            ui.horizontal(|ui| {
                if toggle(ui, &mut item.eq.enabled, "启用", &p).changed() {
                    dirty = true;
                }
                egui::ComboBox::from_id_salt("eq_preset")
                    .selected_text(RichText::new("预设").size(12.0))
                    .width(90.0)
                    .show_ui(ui, |ui| {
                        for preset in EQ_PRESETS {
                            if ui.selectable_label(false, preset.name).clicked() {
                                item.eq.set_preset(preset);
                                item.eq.enabled = true;
                                dirty = true;
                            }
                        }
                    });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn_small(ui, "重置", &p).clicked() {
                        item.eq.reset();
                        dirty = true;
                    }
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_sized(
                    vec2(30.0, 18.0),
                    egui::Label::new(RichText::new("模式").size(12.0).color(p.text_secondary)),
                );
                egui::ComboBox::from_id_salt("eq_mode_top")
                    .selected_text(
                        RichText::new(match item.eq_mode {
                            TrackEqMode::Additive => "叠加（与总均衡器共同作用）",
                            TrackEqMode::Override => "覆盖（替代总均衡器）",
                        })
                        .size(11.5),
                    )
                    .width(198.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(
                                item.eq_mode == TrackEqMode::Additive,
                                "叠加：与总均衡器共同作用",
                            )
                            .clicked()
                        {
                            item.eq_mode = TrackEqMode::Additive;
                            dirty = true;
                            ui.close_menu();
                        }
                        if ui
                            .selectable_label(
                                item.eq_mode == TrackEqMode::Override,
                                "覆盖：本曲均衡器替代总均衡器（旁路总均衡器）",
                            )
                            .clicked()
                        {
                            item.eq_mode = TrackEqMode::Override;
                            dirty = true;
                            ui.close_menu();
                        }
                    })
                    .response
                    .on_hover_text("叠加：本曲均衡器与总均衡器共同作用；覆盖：本曲均衡器替代总均衡器");
            });
            ui.horizontal(|ui| {
                ui.add_sized(
                    vec2(30.0, 18.0),
                    egui::Label::new(RichText::new("前级").size(12.0).color(p.text_secondary)),
                );
                let mut pre = item.eq.preamp_db;
                if h_slider(ui, &mut pre, -12.0, 12.0, 118.0, &p, p.accent).changed() {
                    item.eq.preamp_db = (pre * 2.0).round() / 2.0;
                    dirty = true;
                }
                if drag_f32(ui, &mut item.eq.preamp_db, -12.0..=12.0, 0.5, " dB", 1, 68.0).changed() {
                    item.eq.preamp_db = (item.eq.preamp_db * 2.0).round() / 2.0;
                    dirty = true;
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for i in 0..10 {
                    ui.allocate_ui_with_layout(
                        vec2(26.0, 190.0),
                        Layout::top_down(Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.set_width(26.0);
                            let mut v = item.eq.bands_db[i];
                            let dresp = band_drag(ui, &mut v, 26.0);
                            let fresp = eq_fader(ui, &mut v, &p, 150.0);
                            if dresp.changed() || fresp.changed() {
                                item.eq.bands_db[i] = v;
                                if !item.eq.enabled {
                                    item.eq.enabled = true;
                                }
                                dirty = true;
                            }
                            ui.label(RichText::new(EQ_LABELS[i]).size(10.0).color(p.text_tertiary));
                        },
                    );
                }
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new("拖动推子微调各频段，范围 ±12 dB；可在上方选择预设")
                    .size(11.0)
                    .color(p.text_tertiary),
            );
            ui.add_space(10.0);
            hline(ui, &p);
            ui.add_space(10.0);
            } // end tab 1 均衡器

            // ---------- 循环 ----------
            if tab == 0 {
            section_title(ui, &p, "循环");
            let loop_text = if is_sfx {
                "循环播放（再次点击音效按钮停止）"
            } else {
                "单曲循环"
            };
            if toggle(ui, &mut item.loop_track, loop_text, &p).changed() {
                dirty = true;
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_sized(
                    vec2(30.0, 18.0),
                    egui::Label::new(RichText::new("重复").size(12.0).color(p.text_secondary)),
                );
                let mut rep = item.repeat_count.max(1) as i32;
                let resp = ui.add(
                    egui::DragValue::new(&mut rep)
                        .range(1..=99)
                        .speed(1.0)
                        .suffix(" 次"),
                );
                if resp.changed() {
                    item.repeat_count = rep.clamp(1, 99) as u32;
                    dirty = true;
                }
                ui.label(
                    RichText::new("播完一遍后自动重播，播满次数后结束")
                        .size(11.0)
                        .color(p.text_tertiary),
                );
            });
            ui.add_space(10.0);
            hline(ui, &p);
            ui.add_space(10.0);
            } // end tab 0 循环

            if tab == 0 {
            section_title(ui, &p, "自动下一首");
            let mut ov = item.auto_next_override.is_some();
            if toggle(ui, &mut ov, "覆盖上级", &p)
                .on_hover_text("开启后可单独设置本曲是否自动下一首；关闭时跟随音乐组 / 音乐列表的上级开关")
                .changed()
            {
                item.auto_next_override = if ov { Some(item.auto_next) } else { None };
                dirty = true;
            }
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                ui.add_enabled_ui(ov, |ui| {
                    if toggle(ui, &mut item.auto_next, "自动下一首", &p)
                        .on_hover_text("仅在上方「覆盖上级」开启时可设置；关闭时本曲跟随上级设置")
                        .changed()
                    {
                        item.auto_next_override = Some(item.auto_next);
                        dirty = true;
                    }
                });
            });
            ui.label(
                RichText::new("未开启「覆盖上级」时，本曲自动下一首跟随音乐组 / 音乐列表的开关。")
                    .size(11.0)
                    .color(p.text_tertiary),
            );
            ui.add_space(14.0);
            } // end tab 0 自动下一首

            // 操作按钮
            ui.horizontal(|ui| {
                let label = if is_sfx {
                    "触发 / 停止"
                } else {
                    "播放此曲目"
                };
                if btn_primary(ui, label, &p).clicked() {
                    play_clicked = true;
                }
                if btn(ui, "重置属性", &p).clicked() {
                    item.gain_db = 0.0;
                    item.start_time = 0.0;
                    item.end_time = None;
                    item.fade_in = 0.0;
                    item.fade_out = 0.0;
                    item.eq = EqSettings::default();
                    item.loop_track = false;
                    item.repeat_count = 1;
                    item.auto_next = true;
                    item.auto_next_override = None;
                    dirty = true;
                    restart = true;
                }
            });

            if dirty {
                if let Some(t) = self.data.find_track_mut(id) {
                    *t = item.clone();
                }
                self.mark_dirty();
                self.controller
                    .on_item_edited(self.engine.as_ref(), &self.data, &item, restart);
            }
            if play_clicked {
                self.play_track_by_id(id);
            }
            if open_wave {
                self.open_wave_editor(id);
            }
            if add_marker {
                self.add_marker_at_playhead(id);
            }
            if let Some(t) = jump_marker {
                self.jump_to_marker(id, t);
            }
            if let Some(mi) = remove_marker_idx {
                self.remove_marker(id, mi);
            }
            return;
        }

        // 音乐库选中条目（只读信息 + 加入队列）
        if let Some(path) = self.library_selected.clone() {
            if let Some(entry) = self
                .data
                .player
                .library
                .iter()
                .find(|e| e.path == path)
                .cloned()
            {
                let mut add_clicked = false;
                let mut play_clicked = false;
                ui.label(RichText::new("音乐库曲目").size(11.5).color(p.text_tertiary));
                ui.add_space(4.0);
                ui.label(RichText::new(&entry.title).size(15.0).strong().color(p.text));
                ui.add_space(6.0);
                type_badge(ui, &p, "音乐库");
                ui.add_space(8.0);
                let rows = [
                    ("艺术家", if entry.artist.is_empty() { "—".to_string() } else { entry.artist.clone() }),
                    ("专辑", if entry.album.is_empty() { "—".to_string() } else { entry.album.clone() }),
                    ("时长", entry.duration.map(fmt_time).unwrap_or_else(|| "未知".into())),
                    ("文件夹", entry.folder.clone()),
                ];
                for (k, v) in rows {
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            vec2(46.0, 18.0),
                            egui::Label::new(RichText::new(k).size(12.0).color(p.text_tertiary)),
                        );
                        ui.add(
                            egui::Label::new(RichText::new(v).size(12.0).color(p.text_secondary))
                                .truncate(),
                        );
                    });
                }
                ui.add_space(8.0);
                ui.label(
                    RichText::new(&entry.path)
                        .size(11.0)
                        .color(p.text_tertiary),
                );
                ui.add_space(12.0);
                ui.label(
                    RichText::new("加入播放队列后，可在队列中选中它并单独设置音量、起始段、淡入淡出与均衡器。")
                        .size(11.5)
                        .color(p.text_tertiary),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if btn_primary(ui, "立即播放", &p).clicked() {
                        play_clicked = true;
                    }
                    if btn(ui, "添加到队列", &p).clicked() {
                        add_clicked = true;
                    }
                });
                if add_clicked || play_clicked {
                    self.add_library_to_queue(vec![entry], play_clicked);
                }
                return;
            }
        }

        // 未选中任何条目：显示概览
        ui.add_space(6.0);
        let (icon, title, lines): (Icon, &str, Vec<String>) = match self.mode {
            AppMode::Project => {
                if let Some(program) = self.current_program() {
                    let total: f64 = program.playlist.iter().filter_map(|t| t.clip_len()).sum();
                    (
                        Icon::Music,
                        "当前节目概览",
                        vec![
                            format!("节目：{}", program.name),
                            format!("播放列表：{} 首 · {}", program.playlist.len(), fmt_time(total)),
                            format!("音效板：{} 个音效", program.soundboard.len()),
                        ],
                    )
                } else {
                    (Icon::Folder, "未选择节目", vec!["在左侧选择或创建一个节目".to_string()])
                }
            }
            AppMode::Player => {
                let total: f64 = self.data.player.queue.iter().filter_map(|t| t.clip_len()).sum();
                (
                    Icon::Speaker,
                    "播放队列概览",
                    vec![
                        format!("队列：{} 首 · {}", self.data.player.queue.len(), fmt_time(total)),
                        format!("音乐库：{} 首", self.data.player.library.len()),
                    ],
                )
            }
            AppMode::Home => (
                Icon::Music,
                "首页",
                vec!["选择项目模式或播放器模式开始使用".to_string()],
            ),
        };
        let (rect, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 22.0, p.hover);
        paint_icon(ui.painter(), rect.shrink(11.0), icon, p.text_tertiary);
        ui.add_space(8.0);
        ui.label(RichText::new(title).size(14.0).color(p.text_secondary));
        ui.add_space(4.0);
        for line in lines {
            ui.label(RichText::new(line).size(12.0).color(p.text_tertiary));
        }
        ui.add_space(14.0);
        hline(ui, &p);
        ui.add_space(10.0);
        ui.label(
            RichText::new("在列表中点击一首曲目，即可在这里单独设置：")
                .size(12.0)
                .color(p.text_secondary),
        );
        ui.add_space(4.0);
        for tip in [
            "• 播放音量（-24 ~ +12 dB）",
            "• 起始段与结束点（截取播放区间）",
            "• 淡入 / 淡出时长",
            "• 10 段均衡器与前级增益",
            "• 单曲循环",
        ] {
            ui.label(RichText::new(tip).size(11.5).color(p.text_tertiary));
        }
        ui.add_space(12.0);
        ui.label(
            RichText::new("播放中修改属性会立即生效；修改起始段 / 结束点会在松开时从新起点重新播放。")
                .size(11.0)
                .color(p.text_tertiary),
        );
    }

    /// 项目模式下方属性面板（横向多列布局）
    pub fn ui_props_bottom(&mut self, ui: &mut Ui, _width: f32, height: f32) {
        let p = self.p;
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.label(RichText::new("属性").size(14.0).strong().color(p.text));
            if let Some(id) = self.selected_item {
                if let Some(item) = self.data.find_track(id) {
                    let kind = if self.data.is_sfx(id) { "音效" } else { "音乐" };
                    ui.label(
                        RichText::new(format!("· {} · {}", kind, item.title))
                            .size(11.5)
                            .color(p.text_tertiary),
                    );
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(10.0);
                if self.selected_item.is_some()
                    && icon_button(ui, Icon::Close, 22.0, &p, false, "取消选择").clicked()
                {
                    self.clear_selection();
                }
            });
        });
        ui.add_space(4.0);
        if self.selected_item.is_some() {
            let mut tab = self.props_tab;
            props_tab_bar(ui, &p, &mut tab, 12.0);
            self.props_tab = tab;
        }
        hline(ui, &p);
        ui.add_space(6.0);

        let Some(id) = self.selected_item else {
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.label(
                    RichText::new(
                        "在播放列表中点击一首曲目（或点击右侧音效板中的音效），即可在此编辑它的音量、起始段、淡入淡出、均衡器、重复次数与循环设置。",
                    )
                    .size(12.0)
                    .color(p.text_tertiary),
                );
            });
            return;
        };
        let Some(mut item) = self.data.find_track(id).cloned() else {
            self.clear_selection();
            return;
        };
        let is_sfx = self.data.is_sfx(id);
        let mut dirty = false;
        let mut restart = false;
        let mut play_clicked = false;
        let mut open_wave = false;
        let mut add_marker = false;
        let mut jump_marker: Option<f64> = None;
        let mut remove_marker_idx: Option<usize> = None;
        let tab = self.props_tab;

        let scroll_h = (height - 76.0).max(120.0);
        egui::ScrollArea::both()
            .id_salt("props_bottom_scroll")
            .max_height(scroll_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.add_space(10.0);
                    match tab {
                    0 => {
                    // 列1：名称与操作
                    ui.vertical(|ui| {
                        ui.set_width(124.0);
                        ui.label(RichText::new("名称").size(11.0).color(p.text_tertiary));
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut item.title)
                                    .desired_width(f32::INFINITY),
                            )
                            .changed()
                        {
                            dirty = true;
                        }
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!(
                                "时长 {}",
                                item.duration
                                    .map(fmt_time)
                                    .unwrap_or_else(|| "未知".into())
                            ))
                            .size(11.0)
                            .color(p.text_tertiary),
                        );
                        ui.add_space(6.0);
                        let label = if is_sfx { "触发 / 停止" } else { "播放此曲目" };
                        if btn_primary_small(ui, label, &p).clicked() {
                            play_clicked = true;
                        }
                        ui.add_space(2.0);
                        if btn_small(ui, "重置属性", &p).clicked() {
                            item.gain_db = 0.0;
                            item.start_time = 0.0;
                            item.end_time = None;
                            item.fade_in = 0.0;
                            item.fade_out = 0.0;
                            item.eq = EqSettings::default();
                            item.loop_track = false;
                            item.repeat_count = 1;
                            item.auto_next = true;
                            item.auto_next_override = None;
                            dirty = true;
                            restart = true;
                        }
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("自动下一首")
                                .size(11.5)
                                .strong()
                                .color(p.text_secondary),
                        );
                        let mut ov = item.auto_next_override.is_some();
                        if toggle(ui, &mut ov, "覆盖上级", &p)
                            .on_hover_text("开启后可单独设置本曲是否自动下一首；关闭时跟随上级")
                            .changed()
                        {
                            item.auto_next_override = if ov { Some(item.auto_next) } else { None };
                            dirty = true;
                        }
                        ui.horizontal(|ui| {
                            ui.add_space(10.0);
                            ui.add_enabled_ui(ov, |ui| {
                                if toggle(ui, &mut item.auto_next, "自动下一首", &p)
                                    .on_hover_text("仅在上方「覆盖上级」开启时可设置")
                                    .changed()
                                {
                                    item.auto_next_override = Some(item.auto_next);
                                    dirty = true;
                                }
                            });
                        });
                    });
                    vline_bottom(ui, &p, scroll_h - 6.0);
                    // 列2：音量 / 淡入淡出 / 重复 / 循环
                    ui.vertical(|ui| {
                        ui.set_width(160.0);
                        ui.label(RichText::new("音量").size(11.5).strong().color(p.text_secondary));
                        let mut gain = item.gain_db;
                        ui.horizontal(|ui| {
                            if h_slider(ui, &mut gain, -24.0, 12.0, 92.0, &p, p.accent).changed() {
                                item.gain_db = (gain * 10.0).round() / 10.0;
                                dirty = true;
                            }
                            let mut g = item.gain_db;
                            if ui
                                .add_sized(
                                    vec2(58.0, 18.0),
                                    egui::DragValue::new(&mut g)
                                        .range(-24.0..=12.0)
                                        .speed(0.5)
                                        .suffix(" dB")
                                        .fixed_decimals(1),
                                )
                                .changed()
                            {
                                item.gain_db = (g * 10.0).round() / 10.0;
                                dirty = true;
                            }
                        });
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("淡入 / 淡出")
                                .size(11.5)
                                .strong()
                                .color(p.text_secondary),
                        );
                        ui.horizontal(|ui| {
                            let mut v = item.fade_in as f32;
                            if h_slider(ui, &mut v, 0.0, 15.0, 82.0, &p, p.accent).changed() {
                                item.fade_in = ((v as f64) * 10.0).round() / 10.0;
                                dirty = true;
                            }
                            let mut fi = item.fade_in as f32;
                            if drag_f32(ui, &mut fi, 0.0..=15.0, 0.1, " s", 1, 54.0).changed() {
                                item.fade_in = ((fi as f64) * 10.0).round() / 10.0;
                                dirty = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            let mut v = item.fade_out as f32;
                            if h_slider(ui, &mut v, 0.0, 15.0, 82.0, &p, p.accent).changed() {
                                item.fade_out = ((v as f64) * 10.0).round() / 10.0;
                                dirty = true;
                            }
                            let mut fo = item.fade_out as f32;
                            if drag_f32(ui, &mut fo, 0.0..=15.0, 0.1, " s", 1, 54.0).changed() {
                                item.fade_out = ((fo as f64) * 10.0).round() / 10.0;
                                dirty = true;
                            }
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("重复").size(11.5).color(p.text_secondary));
                            let mut rep = item.repeat_count.max(1) as i32;
                            if ui
                                .add(
                                    egui::DragValue::new(&mut rep)
                                        .range(1..=99)
                                        .speed(1.0)
                                        .suffix(" 次"),
                                )
                                .changed()
                            {
                                item.repeat_count = rep.clamp(1, 99) as u32;
                                dirty = true;
                            }
                            if toggle(ui, &mut item.loop_track, "循环", &p).changed() {
                                dirty = true;
                            }
                        });
                    });
                    }
                    2 => {
                    // 标记与选区页：左列起始段，右列标记列表
                    ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(300.0);
                        ui.label(
                            RichText::new("起始段")
                                .size(11.5)
                                .strong()
                                .color(p.text_secondary),
                        );
                        let dur = item.duration.unwrap_or(0.0);
                        let max_start = if dur > 0.0 {
                            (dur - 0.1).max(0.0)
                        } else {
                            36000.0
                        };
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("起").size(11.5).color(p.text_secondary));
                            let resp = ui.add(
                                egui::DragValue::new(&mut item.start_time)
                                    .speed(0.1)
                                    .range(0.0..=max_start)
                                    .suffix(" s")
                                    .fixed_decimals(1),
                            );
                            ui.label(
                                RichText::new(fmt_time(item.start_time))
                                    .size(11.0)
                                    .color(p.text_tertiary),
                            );
                            if resp.changed() {
                                dirty = true;
                                self.trim_dirty = true;
                            }
                            if (resp.drag_stopped() || resp.lost_focus()) && self.trim_dirty {
                                restart = true;
                                self.trim_dirty = false;
                            }
                        });
                        let mut has_end = item.end_time.is_some();
                        if toggle(ui, &mut has_end, "指定结束点", &p).changed() {
                            item.end_time = if has_end {
                                let d = if dur > 0.0 { dur } else { item.start_time + 60.0 };
                                Some(d.max(item.start_time + 0.1))
                            } else {
                                None
                            };
                            dirty = true;
                            restart = true;
                        }
                        if let Some(end) = &mut item.end_time {
                            let min_end = item.start_time + 0.1;
                            let max_end = if dur > 0.0 {
                                dur.max(min_end + 0.1)
                            } else {
                                min_end + 36000.0
                            };
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("止").size(11.5).color(p.text_secondary));
                                let resp = ui.add(
                                    egui::DragValue::new(end)
                                        .speed(0.1)
                                        .range(min_end..=max_end)
                                        .suffix(" s")
                                        .fixed_decimals(1),
                                );
                                ui.label(
                                    RichText::new(fmt_time(*end))
                                        .size(11.0)
                                        .color(p.text_tertiary),
                                );
                                if resp.changed() {
                                    dirty = true;
                                    self.trim_dirty = true;
                                }
                                if (resp.drag_stopped() || resp.lost_focus())
                                    && self.trim_dirty
                                {
                                    restart = true;
                                    self.trim_dirty = false;
                                }
                            });
                        }
                        ui.add_space(2.0);
                        let clip_text = match item.clip_len() {
                            Some(len) => format!(
                                "区间 {}（{} → {}）",
                                fmt_time(len),
                                fmt_time(item.start_time),
                                fmt_time(item.effective_end().unwrap_or(0.0))
                            ),
                            None => "到结尾".to_string(),
                        };
                        ui.label(
                            RichText::new(clip_text).size(11.0).color(p.text_tertiary),
                        );
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            if btn_primary_small(ui, "精确选取…", &p).clicked() {
                                open_wave = true;
                            }
                            if item.has_trim() && btn_small(ui, "重置区间", &p).clicked() {
                                item.start_time = 0.0;
                                item.end_time = None;
                                dirty = true;
                                restart = true;
                            }
                        });
                        });
                        vline_bottom(ui, &p, scroll_h - 6.0);
                        ui.vertical(|ui| {
                            ui.set_width(380.0);
                        if !is_sfx {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("标记（快速跳转，可重命名）")
                                    .size(11.5)
                                    .strong()
                                    .color(p.text_secondary),
                            );
                            ui.horizontal(|ui| {
                                if btn_small(ui, "＋ 添加标记", &p)
                                    .on_hover_text("正在播放本曲时添加到当前播放位置，否则添加到起始点")
                                    .clicked()
                                {
                                    add_marker = true;
                                }
                                ui.label(
                                    RichText::new(format!("{} 个", item.markers.len()))
                                        .size(11.0)
                                        .color(p.text_tertiary),
                                );
                            });
                            for (mi, m) in item.markers.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    if btn_small(ui, &format!("▶ {}", fmt_time(m.time)), &p)
                                        .on_hover_text("点击跳转到该标记")
                                        .clicked()
                                    {
                                        jump_marker = Some(m.time);
                                    }
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(&mut m.name)
                                                .desired_width(150.0)
                                                .font(egui::TextStyle::Small),
                                        )
                                        .on_hover_text("标记名称（可重命名）")
                                        .changed()
                                    {
                                        dirty = true;
                                    }
                                    if icon_button(ui, Icon::Close, 18.0, &p, false, "删除标记")
                                        .clicked()
                                    {
                                        remove_marker_idx = Some(mi);
                                    }
                                });
                            }
                        }
                    });
                    });
                    }
                    _ => {
                    // 列4：均衡器（均衡器页）
                    ui.vertical(|ui| {
                        ui.set_width(312.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("均衡器")
                                    .size(11.5)
                                    .strong()
                                    .color(p.text_secondary),
                            );
                            if toggle(ui, &mut item.eq.enabled, "启用", &p).changed() {
                                dirty = true;
                            }
                            egui::ComboBox::from_id_salt("eq_preset_bottom")
                                .selected_text(RichText::new("预设").size(11.5))
                                .width(80.0)
                                .show_ui(ui, |ui| {
                                    for preset in EQ_PRESETS {
                                        if ui.selectable_label(false, preset.name).clicked() {
                                            item.eq.set_preset(preset);
                                            item.eq.enabled = true;
                                            dirty = true;
                                        }
                                    }
                                });
                            if btn_small(ui, "重置", &p).clicked() {
                                item.eq.reset();
                                dirty = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("模式").size(11.5).color(p.text_secondary));
                            egui::ComboBox::from_id_salt("eq_mode_bottom")
                                .selected_text(
                                    RichText::new(match item.eq_mode {
                                        TrackEqMode::Additive => "叠加",
                                        TrackEqMode::Override => "覆盖",
                                    })
                                    .size(11.5),
                                )
                                .width(86.0)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_label(
                                            item.eq_mode == TrackEqMode::Additive,
                                            "叠加：与总均衡器共同作用",
                                        )
                                        .clicked()
                                    {
                                        item.eq_mode = TrackEqMode::Additive;
                                        dirty = true;
                                        ui.close_menu();
                                    }
                                    if ui
                                        .selectable_label(
                                            item.eq_mode == TrackEqMode::Override,
                                            "覆盖：替代总均衡器（旁路总均衡器）",
                                        )
                                        .clicked()
                                    {
                                        item.eq_mode = TrackEqMode::Override;
                                        dirty = true;
                                        ui.close_menu();
                                    }
                                })
                                .response
                                .on_hover_text("叠加：与总均衡器共同作用；覆盖：本曲均衡器替代总均衡器");
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("前级").size(11.5).color(p.text_secondary));
                            let mut pre = item.eq.preamp_db;
                            if h_slider(ui, &mut pre, -12.0, 12.0, 82.0, &p, p.accent).changed() {
                                item.eq.preamp_db = (pre * 2.0).round() / 2.0;
                                dirty = true;
                            }
                            if drag_f32(ui, &mut item.eq.preamp_db, -12.0..=12.0, 0.5, " dB", 1, 56.0)
                                .changed()
                            {
                                item.eq.preamp_db = (item.eq.preamp_db * 2.0).round() / 2.0;
                                dirty = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for i in 0..10 {
                                ui.allocate_ui_with_layout(
                                    vec2(27.0, 152.0),
                                    Layout::top_down(Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.set_width(27.0);
                                        let mut v = item.eq.bands_db[i];
                                        let dresp = band_drag(ui, &mut v, 25.0);
                                        let fresp = eq_fader(ui, &mut v, &p, 118.0);
                                        if dresp.changed() || fresp.changed() {
                                            item.eq.bands_db[i] = v;
                                            if !item.eq.enabled {
                                                item.eq.enabled = true;
                                            }
                                            dirty = true;
                                        }
                                        ui.label(
                                            RichText::new(EQ_LABELS[i])
                                                .size(10.0)
                                                .color(p.text_tertiary),
                                        );
                                    },
                                );
                            }
                        });
                    });
                    }
                    }
                });
            });

        if dirty {
            if let Some(t) = self.data.find_track_mut(id) {
                *t = item.clone();
            }
            self.mark_dirty();
            self.controller
                .on_item_edited(self.engine.as_ref(), &self.data, &item, restart);
        }
        if play_clicked {
            self.play_track_by_id(id);
        }
        if open_wave {
            self.open_wave_editor(id);
        }
        if add_marker {
            self.add_marker_at_playhead(id);
        }
        if let Some(t) = jump_marker {
            self.jump_to_marker(id, t);
        }
        if let Some(mi) = remove_marker_idx {
            self.remove_marker(id, mi);
        }
    }
}

fn vline_bottom(ui: &mut Ui, p: &Palette, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(5.0, height), Sense::hover());
    ui.painter().line_segment(
        [
            egui::pos2(rect.center().x, rect.top() + 2.0),
            egui::pos2(rect.center().x, rect.bottom() - 2.0),
        ],
        egui::Stroke::new(1.0_f32, p.divider),
    );
}
