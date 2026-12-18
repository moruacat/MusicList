//! 右侧属性面板：单曲音量、起始段、淡入淡出、10 段均衡器、循环

use crate::app::theme::Palette;
use crate::app::widgets::*;
use crate::app::MusicListApp;
use crate::model::*;
use egui::{vec2, Align, Align2, CornerRadius, FontId, Layout, RichText, Sense, Ui};

fn section_title(ui: &mut Ui, p: &Palette, title: &str) {
    ui.label(RichText::new(title).size(12.0).strong().color(p.text_secondary));
    ui.add_space(2.0);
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
                        self.selected_item = None;
                        self.library_selected = None;
                    }
                }
            });
        });
        ui.add_space(6.0);
        hline(ui, &p);
        egui::ScrollArea::vertical()
            .id_salt("props_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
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
                self.selected_item = None;
                return;
            };
            let is_sfx = self.data.is_sfx(id);
            let mut dirty = false;
            let mut restart = false;
            let mut play_clicked = false;
            let mut open_wave = false;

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
            ui.add_space(10.0);
            hline(ui, &p);
            ui.add_space(10.0);

            // ---------- 音量 ----------
            section_title(ui, &p, "音量");
            let mut gain = item.gain_db;
            ui.horizontal(|ui| {
                if h_slider(ui, &mut gain, -24.0, 12.0, 176.0, &p, p.accent).changed() {
                    item.gain_db = (gain * 10.0).round() / 10.0;
                    dirty = true;
                }
                ui.label(
                    RichText::new(fmt_db(item.gain_db))
                        .size(12.5)
                        .color(p.text)
                        .monospace(),
                );
            });
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("范围 -24 ~ +12 dB，步进 0.1 dB")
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

            // ---------- 起始段 ----------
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
            if ui
                .checkbox(
                    &mut has_end,
                    RichText::new("在指定时间结束").size(12.5).color(p.text),
                )
                .changed()
            {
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

            // ---------- 淡入淡出 ----------
            section_title(ui, &p, "淡入 / 淡出");
            ui.horizontal(|ui| {
                ui.add_sized(
                    vec2(30.0, 18.0),
                    egui::Label::new(RichText::new("淡入").size(12.0).color(p.text_secondary)),
                );
                let mut v = item.fade_in as f32;
                if h_slider(ui, &mut v, 0.0, 15.0, 160.0, &p, p.accent).changed() {
                    item.fade_in = ((v as f64) * 10.0).round() / 10.0;
                    dirty = true;
                }
                ui.label(
                    RichText::new(format!("{:.1} s", item.fade_in))
                        .size(12.0)
                        .color(p.text_secondary)
                        .monospace(),
                );
            });
            ui.horizontal(|ui| {
                ui.add_sized(
                    vec2(30.0, 18.0),
                    egui::Label::new(RichText::new("淡出").size(12.0).color(p.text_secondary)),
                );
                let mut v = item.fade_out as f32;
                if h_slider(ui, &mut v, 0.0, 15.0, 160.0, &p, p.accent).changed() {
                    item.fade_out = ((v as f64) * 10.0).round() / 10.0;
                    dirty = true;
                }
                ui.label(
                    RichText::new(format!("{:.1} s", item.fade_out))
                        .size(12.0)
                        .color(p.text_secondary)
                        .monospace(),
                );
            });
            ui.add_space(10.0);
            hline(ui, &p);
            ui.add_space(10.0);

            // ---------- 均衡器 ----------
            section_title(ui, &p, "均衡器（10 段）");
            ui.horizontal(|ui| {
                if ui
                    .checkbox(&mut item.eq.enabled, RichText::new("启用").size(12.5).color(p.text))
                    .changed()
                {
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
                    egui::Label::new(RichText::new("前级").size(12.0).color(p.text_secondary)),
                );
                let mut pre = item.eq.preamp_db;
                if h_slider(ui, &mut pre, -12.0, 12.0, 160.0, &p, p.accent).changed() {
                    item.eq.preamp_db = (pre * 2.0).round() / 2.0;
                    dirty = true;
                }
                ui.label(
                    RichText::new(fmt_db(item.eq.preamp_db))
                        .size(12.0)
                        .color(p.text_secondary)
                        .monospace(),
                );
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for i in 0..10 {
                    ui.allocate_ui_with_layout(
                        vec2(26.0, 124.0),
                        Layout::top_down(Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.set_width(26.0);
                            let val = item.eq.bands_db[i];
                            ui.label(
                                RichText::new(format!("{:+.0}", val)).size(10.0).color(
                                    if val.abs() > 0.05 {
                                        p.accent
                                    } else {
                                        p.text_tertiary
                                    },
                                ),
                            );
                            let mut v = val;
                            let resp = eq_fader(ui, &mut v, &p, 88.0);
                            if resp.changed() {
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

            // ---------- 循环 ----------
            section_title(ui, &p, "循环");
            let loop_text = if is_sfx {
                "循环播放（再次点击音效按钮停止）"
            } else {
                "单曲循环"
            };
            if ui
                .checkbox(
                    &mut item.loop_track,
                    RichText::new(loop_text).size(12.5).color(p.text),
                )
                .changed()
            {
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
            section_title(ui, &p, "自动下一首");
            if ui
                .checkbox(
                    &mut item.auto_next,
                    RichText::new("本曲结束后自动下一首").size(12.5).color(p.text),
                )
                .changed()
            {
                dirty = true;
            }
            let mut ov = item.auto_next_override.is_some();
            if ui
                .checkbox(
                    &mut ov,
                    RichText::new("覆盖上一级设置（音乐组 / 列表）")
                        .size(12.5)
                        .color(p.text),
                )
                .changed()
            {
                item.auto_next_override = if ov { Some(true) } else { None };
                dirty = true;
            }
            if let Some(val) = &mut item.auto_next_override {
                let mut v = *val;
                if ui
                    .checkbox(
                        &mut v,
                        RichText::new("覆盖为：自动下一首（不勾选 = 强制停止）")
                            .size(12.0)
                            .color(p.text_secondary),
                    )
                    .changed()
                {
                    *val = v;
                    dirty = true;
                }
            }
            ui.add_space(14.0);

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
                    self.selected_item = None;
                }
            });
        });
        ui.add_space(4.0);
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
            self.selected_item = None;
            return;
        };
        let is_sfx = self.data.is_sfx(id);
        let mut dirty = false;
        let mut restart = false;
        let mut play_clicked = false;
        let mut open_wave = false;

        let scroll_h = (height - 56.0).max(120.0);
        egui::ScrollArea::both()
            .id_salt("props_bottom_scroll")
            .max_height(scroll_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.add_space(10.0);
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
                        if ui
                            .checkbox(
                                &mut item.auto_next,
                                RichText::new("自动下一首").size(12.0).color(p.text),
                            )
                            .changed()
                        {
                            dirty = true;
                        }
                        let mut ov = item.auto_next_override.is_some();
                        if ui
                            .checkbox(
                                &mut ov,
                                RichText::new("覆盖上级").size(12.0).color(p.text),
                            )
                            .on_hover_text("覆盖音乐组 / 音乐列表的自动下一首设置")
                            .changed()
                        {
                            item.auto_next_override = if ov { Some(true) } else { None };
                            dirty = true;
                        }
                        if let Some(val) = &mut item.auto_next_override {
                            let mut v = *val;
                            if ui
                                .checkbox(
                                    &mut v,
                                    RichText::new("强制自动下一首")
                                        .size(11.5)
                                        .color(p.text_secondary),
                                )
                                .on_hover_text("不勾选 = 强制停止，即使上级开关开启也不自动下一首")
                                .changed()
                            {
                                *val = v;
                                dirty = true;
                            }
                        }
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
                            if h_slider(ui, &mut v, 0.0, 15.0, 104.0, &p, p.accent).changed() {
                                item.fade_in = ((v as f64) * 10.0).round() / 10.0;
                                dirty = true;
                            }
                            ui.label(
                                RichText::new(format!("{:.1}s", item.fade_in))
                                    .size(11.0)
                                    .color(p.text_secondary)
                                    .monospace(),
                            );
                        });
                        ui.horizontal(|ui| {
                            let mut v = item.fade_out as f32;
                            if h_slider(ui, &mut v, 0.0, 15.0, 104.0, &p, p.accent).changed() {
                                item.fade_out = ((v as f64) * 10.0).round() / 10.0;
                                dirty = true;
                            }
                            ui.label(
                                RichText::new(format!("{:.1}s", item.fade_out))
                                    .size(11.0)
                                    .color(p.text_secondary)
                                    .monospace(),
                            );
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
                            if ui
                                .checkbox(
                                    &mut item.loop_track,
                                    RichText::new("循环").size(12.0).color(p.text),
                                )
                                .changed()
                            {
                                dirty = true;
                            }
                        });
                    });
                    vline_bottom(ui, &p, scroll_h - 6.0);
                    // 列3：起始段
                    ui.vertical(|ui| {
                        ui.set_width(164.0);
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
                        if ui
                            .checkbox(
                                &mut has_end,
                                RichText::new("指定结束点").size(12.0).color(p.text),
                            )
                            .changed()
                        {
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
                    // 列4：均衡器
                    ui.vertical(|ui| {
                        ui.set_width(264.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("均衡器")
                                    .size(11.5)
                                    .strong()
                                    .color(p.text_secondary),
                            );
                            if ui
                                .checkbox(
                                    &mut item.eq.enabled,
                                    RichText::new("启用").size(12.0).color(p.text),
                                )
                                .changed()
                            {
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
                            ui.label(RichText::new("前级").size(11.5).color(p.text_secondary));
                            let mut pre = item.eq.preamp_db;
                            if h_slider(ui, &mut pre, -12.0, 12.0, 110.0, &p, p.accent).changed() {
                                item.eq.preamp_db = (pre * 2.0).round() / 2.0;
                                dirty = true;
                            }
                            ui.label(
                                RichText::new(fmt_db(item.eq.preamp_db))
                                    .size(11.0)
                                    .color(p.text_secondary)
                                    .monospace(),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 1.0;
                            for i in 0..10 {
                                ui.allocate_ui_with_layout(
                                    vec2(25.0, 100.0),
                                    Layout::top_down(Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.set_width(25.0);
                                        let val = item.eq.bands_db[i];
                                        ui.label(
                                            RichText::new(format!("{:+.0}", val)).size(9.5).color(
                                                if val.abs() > 0.05 {
                                                    p.accent
                                                } else {
                                                    p.text_tertiary
                                                },
                                            ),
                                        );
                                        let mut v = val;
                                        let resp = eq_fader(ui, &mut v, &p, 68.0);
                                        if resp.changed() {
                                            item.eq.bands_db[i] = v;
                                            if !item.eq.enabled {
                                                item.eq.enabled = true;
                                            }
                                            dirty = true;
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
