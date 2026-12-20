//! 设置窗口：外观、音频输出、音量、数据与快捷键

use crate::app::i18n::trf;
use crate::app::i18n::tr;
use crate::app::hotkeys;
use crate::app::integration;
use crate::app::theme::Palette;
use crate::app::widgets::*;
use crate::app::{HotkeyTarget, MusicListApp, ToastKind};
use crate::model::{DuckMode, DuckSidechain, Language, ThemeMode};
use crate::persist;
use egui::{vec2, Align2, CornerRadius, FontId, RichText, Sense, Stroke, StrokeKind, Ui};

fn name_label(ui: &mut Ui, p: &Palette, text: &str) {
    ui.allocate_ui_with_layout(
        vec2(170.0, 18.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_max_width(170.0);
            ui.add(
                egui::Label::new(RichText::new(text).size(12.0).color(p.text_secondary))
                    .truncate(),
            );
        },
    );
}

fn choice_button(ui: &mut Ui, p: &Palette, label: &str, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(86.0, 30.0), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter();
    let bg = if active {
        p.selection
    } else if hovered {
        p.hover
    } else {
        p.tile_bg
    };
    painter.rect_filled(rect, CornerRadius::same(6), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, if active { p.accent } else { p.border }),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(13.0),
        if active { p.accent } else { p.text },
    );
    resp
}

fn setting_row(ui: &mut Ui, p: &Palette, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.add_sized(
            vec2(84.0, 20.0),
            egui::Label::new(RichText::new(label).size(12.5).color(p.text_secondary)),
        );
        add(ui);
    });
}

/// 设置中心分类（P3-M11）：索引 / 名称 / 搜索关键词（中英）
pub const SETTINGS_CATEGORIES: [(&str, &str); 7] = [
    ("外观", "外观 主题 颜色 字体 theme color font appearance 深色 浅色 语言 language"),
    ("音频", "音频 输出 设备 音量 限幅 电平 采样率 audio device volume limiter meter"),
    ("播放", "播放 过渡 交叉淡化 gapless crossfade replaygain 队列 历史 queue"),
    ("闪避", "闪避 侧链 duck sidechain alt 压制 阈值 attack release"),
    ("远程与字幕", "远程 osc midi vmix 字幕 推送 subtitle remote 控制"),
    ("数据", "数据 备份 便携 文件关联 诊断 配置 backup portable association diagnostics"),
    ("快捷键", "快捷键 按键 绑定 hotkey key shortcut 冲突"),
];

impl MusicListApp {
    /// 某分类在当前搜索/选中状态下是否显示其内容
    fn settings_cat_visible(&self, cat: u8) -> bool {
        let (name, keywords) = SETTINGS_CATEGORIES[cat as usize];
        let q = self.settings_search.trim().to_lowercase();
        if q.is_empty() {
            self.data.settings.settings_last_category == cat
        } else {
            name.to_lowercase().contains(&q) || keywords.to_lowercase().contains(&q)
        }
    }

    /// 重置某个分类的设置项为默认值（P3-M11「重置本页」）
    fn reset_settings_category(&mut self, cat: u8) {
        let d = crate::model::AppSettings::default();
        let s = &mut self.data.settings;
        match cat {
            0 => {
                s.theme = d.theme;
                s.language = d.language;
                s.animation_enabled = d.animation_enabled;
                s.reduced_motion = d.reduced_motion;
            }
            1 => {
                s.audio_device = d.audio_device;
                s.master_volume = d.master_volume;
                s.music_volume = d.music_volume;
                s.sfx_volume = d.sfx_volume;
                s.auto_limit = d.auto_limit;
                s.limit_threshold_db = d.limit_threshold_db;
                s.limiter_attack_ms = d.limiter_attack_ms;
                s.limiter_release_ms = d.limiter_release_ms;
                s.meter_peak_hold_ms = d.meter_peak_hold_ms;
                s.replay_gain_enabled = d.replay_gain_enabled;
            }
            2 => {
                s.player_shuffle = d.player_shuffle;
                s.player_crossfade_sec = d.player_crossfade_sec;
                s.player_repeat = d.player_repeat;
            }
            3 => {
                s.auto_duck = d.auto_duck;
                s.duck_amount = d.duck_amount;
                s.duck_mode = d.duck_mode;
                s.duck_threshold_db = d.duck_threshold_db;
                s.duck_attack_ms = d.duck_attack_ms;
                s.duck_release_ms = d.duck_release_ms;
                s.duck_hold_ms = d.duck_hold_ms;
                s.duck_sidechain = d.duck_sidechain;
            }
            4 => {
                s.osc_enabled = d.osc_enabled;
                s.osc_port = d.osc_port;
                s.osc_send_host = d.osc_send_host;
                s.osc_send_port = d.osc_send_port;
                s.midi_enabled = d.midi_enabled;
                s.midi_device = d.midi_device;
                s.vmix = d.vmix;
            }
            5 => {
                s.auto_save = d.auto_save;
                s.queue_hidden_cols = d.queue_hidden_cols;
                s.lib_hidden_cols = d.lib_hidden_cols;
            }
            6 => { s.hotkeys = d.hotkeys; s.sfx_keys_enabled = d.sfx_keys_enabled; }
            _ => {}
        }
        self.mark_dirty();
        self.sync_volumes();
        self.sync_duck();
        self.sync_limiter();
    }

    pub fn ui_settings(&mut self, ctx: &egui::Context) {
        let mut open = self.show_settings;
        let mut new_theme: Option<ThemeMode> = None;
        let mut new_language: Option<Language> = None;
        let mut volume_changed = false;
        let mut open_dir = false;
        let mut save_clicked = false;
        let mut backup_clicked = false;
        let mut toggle_portable = false;
        let mut register_assoc = false;
        let mut unregister_assoc = false;
        let mut duck_mode_changed = false;
        let mut duck_shape_changed = false;
        let mut limiter_param_changed = false;
        let mut replay_gain_changed = false;
        let mut osc_changed = false;
        let mut midi_changed = false;
        let mut preview_duck = false;
        let mut reset_confirm = false;
        let mut pick_device: Option<Option<String>> = None;
        let mut new_recording: Option<HotkeyTarget> = None;
        let recording = self.recording.clone();
        let devices = self.audio_devices.clone();
        let cur_device = self.data.settings.audio_device.clone();

        let screen = ctx.screen_rect();
        let win_w = (screen.width() - 80.0).max(760.0);
        let win_h = (screen.height() - 60.0).max(520.0);
        let p = self.p;
        egui::Window::new(tr("设置中心"))
            .id(egui::Id::new("settings_full_page"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([win_w, win_h])
            .min_size([480.0, 400.0])
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                // 全页设置中心：左侧分类导航 + 右侧内容区
                // 窄窗口（< 640px）导航折叠为图标条，点击可临时展开
                let content_w = ui.available_width();
                let collapsed = content_w < 640.0 && !self.settings_nav_expanded;
                let nav_w = if collapsed { 52.0 } else { 190.0 };
                ui.horizontal_top(|ui| {
                    // ===== 左侧分类导航 =====
                    ui.vertical(|ui| {
                            ui.set_max_width(nav_w);
                            if collapsed {
                                // 折叠图标条：展开按钮 + 分类首字（tooltip 全名）
                                if crate::app::widgets::icon_button(ui, crate::app::widgets::Icon::ChevronRight, 26.0, &p, false, "展开设置导航").clicked() {
                                    self.settings_nav_expanded = true;
                                }
                                ui.add_space(8.0);
                            } else {
                                crate::app::theme::bold_label(ui, tr("设置"), 17.0, p.text);
                                ui.add_space(8.0);
                                // 搜索框
                                let search_resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.settings_search)
                                        .desired_width(nav_w - 10.0)
                                        .hint_text(trf("{} 设置…", &[&tr("搜索")])),
                                );
                                if search_resp.clicked() {
                                    self.settings_search_focus = true;
                                }
                                ui.add_space(8.0);
                            }
                            // 分类列表
                            let q = self.settings_search.trim().to_lowercase();
                            let cur = self.data.settings.settings_last_category;
                            for (i, (name, keywords)) in SETTINGS_CATEGORIES.iter().enumerate() {
                                if !q.is_empty()
                                    && !name.to_lowercase().contains(&q)
                                    && !keywords.to_lowercase().contains(&q)
                                {
                                    continue;
                                }
                                let selected = q.is_empty() && cur == i as u8;
                                let (rect, resp) = ui.allocate_exact_size(
                                    vec2(nav_w - 8.0, 34.0),
                                    egui::Sense::click(),
                                );
                                if selected {
                                    ui.painter().rect_filled(rect, egui::CornerRadius::same(6), p.selection);
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
                                        egui::CornerRadius::same(2), p.accent,
                                    );
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(rect, egui::CornerRadius::same(6), p.hover);
                                }
                                // 折叠时只显示首字，全名放 tooltip
                                let shown = if collapsed {
                                    name.chars().next().map(|c| c.to_string()).unwrap_or_default()
                                } else {
                                    (*name).to_string()
                                };
                                ui.painter().text(
                                    rect.center(),
                                    Align2::CENTER_CENTER,
                                    shown,
                                    FontId::proportional(13.0),
                                    if selected { p.accent } else { p.text_secondary },
                                );
                                let tip = resp.on_hover_text(*name);
                                if tip.clicked() {
                                    self.data.settings.settings_last_category = i as u8;
                                    self.settings_search.clear();
                                    self.mark_dirty();
                                }
                            }
                    }); // 左侧导航 vertical

                    // ===== 右侧内容区 =====
                    ui.separator();
                    ui.vertical(|ui| {
                            let q_right = self.settings_search.trim().to_lowercase();
                            if !q_right.is_empty() {
                                ui.label(
                                    RichText::new(trf("搜索“{}”的设置", &[&self.settings_search.trim()]))
                                        .size(12.0).color(p.text_secondary),
                                );
                                ui.add_space(6.0);
                            }
                            let mut scroll = egui::ScrollArea::vertical()
                                .id_salt("settings_scroll")
                                .auto_shrink([false, false])
                                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible);
                            if let Ok(v) = std::env::var("MUSICLIST_SETTINGS_SCROLL") {
                                if let Ok(offset) = v.parse::<f32>() {
                                    scroll = scroll.vertical_scroll_offset(offset);
                                }
                            }
                            scroll.show(ui, |ui| {
                            ui.set_width(ui.available_width());

                if self.settings_cat_visible(0) {
                // 外观
                ui.label(RichText::new(tr("外观")).size(13.0).strong().color(p.text));
                ui.add_space(6.0);
                setting_row(ui, &p, "主题", |ui| {
                    for (mode, label) in [(ThemeMode::Dark, "深色"), (ThemeMode::Light, "浅色")] {
                        let active = self.data.settings.theme == mode;
                        if choice_button(ui, &p, label, active).clicked() && !active {
                            new_theme = Some(mode);
                        }
                    }
                });
                setting_row(ui, &p, "语言 / Language", |ui| {
                    for info in &crate::app::i18n::available_languages() {
                        let active = self.data.settings.language == info.code;
                        if choice_button(ui, &p, &info.name, active).clicked() && !active {
                            new_language = Some(info.code.clone());
                        }
                    }
                    if ui.button(tr("重载")).clicked() {
                        match crate::app::i18n::reload(&self.data.settings.language) {
                            Ok(n) => self.show_toast(ToastKind::Success, format!("已加载 {n} 条翻译")),
                            Err(e) => self.show_toast(ToastKind::Error, format!("重载失败：{e}")),
                        }
                    }
                });
                ui.add_space(6.0);
                // 过渡动画（P3-M12）
                setting_row(ui, &p, "过渡动画", |ui| {
                    if toggle(ui, &mut self.data.settings.animation_enabled, &tr("启用界面过渡动画"), &p).changed() {
                        self.mark_dirty();
                    }
                });
                setting_row(ui, &p, "减少动态效果", |ui| {
                    if toggle(ui, &mut self.data.settings.reduced_motion, &tr("无障碍/低性能：动画立即完成"), &p).changed() {
                        self.mark_dirty();
                    }
                });
                ui.add_space(12.0);
                hline(ui, &p);
                ui.add_space(10.0);

                }
                if self.settings_cat_visible(1) {
                // 音频输出
                ui.label(RichText::new(tr("音频输出")).size(13.0).strong().color(p.text));
                ui.add_space(6.0);
                setting_row(ui, &p, "输出设备", |ui| {
                    let cur_text = match &cur_device {
                        Some(n) => n.clone(),
                        None => "系统默认设备".to_string(),
                    };
                    egui::ComboBox::from_id_salt("settings_device")
                        .width(280.0)
                        .selected_text(RichText::new(cur_text).size(12.5).color(p.text))
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(cur_device.is_none(), "系统默认设备")
                                .clicked()
                            {
                                pick_device = Some(None);
                                ui.close_menu();
                            }
                            for d in &devices {
                                if ui
                                    .selectable_label(cur_device.as_deref() == Some(d.as_str()), d)
                                    .clicked()
                                {
                                    pick_device = Some(Some(d.clone()));
                                    ui.close_menu();
                                }
                            }
                        });
                });
                match &self.engine {
                    Some(engine) => {
                        setting_row(ui, &p, "当前输出", |ui| {
                            ui.label(RichText::new(&engine.device_name).size(12.5).color(p.text));
                        });
                        setting_row(ui, &p, "采样率", |ui| {
                            ui.label(
                                RichText::new(format!("{} Hz", engine.sample_rate))
                                    .size(12.5)
                                    .color(p.text),
                            );
                        });
                        setting_row(ui, &p, "播放引擎", |ui| {
                            ui.label(
                                RichText::new(tr("Symphonia 解码 + 10 段参数均衡器 + CPAL 输出"))
                                    .size(12.0)
                                    .color(p.text_secondary),
                            );
                        });
                    }
                    None => {
                        let msg = self
                            .engine_error
                            .clone()
                            .unwrap_or_else(|| "音频引擎未启动".to_string());
                        ui.label(
                            RichText::new(format!("音频引擎不可用：{msg}")).size(12.5).color(p.danger),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(tr("请检查系统是否有可用的音频输出设备，然后重启软件。"))
                                .size(11.5)
                                .color(p.text_tertiary),
                        );
                    }
                }
                ui.add_space(12.0);
                hline(ui, &p);
                ui.add_space(10.0);

                }
                if self.settings_cat_visible(1) {
                // 音量
                ui.label(RichText::new(tr("音量")).size(13.0).strong().color(p.text));
                ui.add_space(6.0);
                setting_row(ui, &p, "总音量", |ui| {
                    if h_slider(ui, &mut self.data.settings.master_volume, 0.0, 1.0, 180.0, &p, p.accent)
                        .changed()
                    {
                        volume_changed = true;
                    }
                    let mut pct = (self.data.settings.master_volume * 100.0).round() as i32;
                    if ui
                        .add_sized(
                            vec2(54.0, 18.0),
                            egui::DragValue::new(&mut pct).range(0..=100).speed(1.0).suffix("%"),
                        )
                        .changed()
                    {
                        self.data.settings.master_volume = pct.clamp(0, 100) as f32 / 100.0;
                        volume_changed = true;
                    }
                });
                setting_row(ui, &p, "音乐音量", |ui| {
                    if h_slider(ui, &mut self.data.settings.music_volume, 0.0, 1.0, 180.0, &p, p.accent)
                        .changed()
                    {
                        volume_changed = true;
                    }
                    let mut pct = (self.data.settings.music_volume * 100.0).round() as i32;
                    if ui
                        .add_sized(
                            vec2(54.0, 18.0),
                            egui::DragValue::new(&mut pct).range(0..=100).speed(1.0).suffix("%"),
                        )
                        .changed()
                    {
                        self.data.settings.music_volume = pct.clamp(0, 100) as f32 / 100.0;
                        volume_changed = true;
                    }
                });
                setting_row(ui, &p, "音效音量", |ui| {
                    if h_slider(ui, &mut self.data.settings.sfx_volume, 0.0, 1.0, 180.0, &p, p.accent)
                        .changed()
                    {
                        volume_changed = true;
                    }
                    let mut pct = (self.data.settings.sfx_volume * 100.0).round() as i32;
                    if ui
                        .add_sized(
                            vec2(54.0, 18.0),
                            egui::DragValue::new(&mut pct).range(0..=100).speed(1.0).suffix("%"),
                        )
                        .changed()
                    {
                        self.data.settings.sfx_volume = pct.clamp(0, 100) as f32 / 100.0;
                        volume_changed = true;
                    }
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(tr("总音量作用于全部声音；音乐与音效音量分别控制音乐通道与音效板。"))
                        .size(11.5)
                        .color(p.text_tertiary),
                );
                ui.add_space(12.0);
                hline(ui, &p);
                ui.add_space(10.0);

                }
                if self.settings_cat_visible(2) {
                // 播放器过渡（gapless / 交叉淡化）
                ui.label(RichText::new(tr("播放器过渡")).size(13.0).strong().color(p.text));
                ui.add_space(6.0);
                setting_row(ui, &p, "曲目过渡", |ui| {
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.data.settings.player_crossfade_sec)
                                .range(0.0..=10.0)
                                .speed(0.1)
                                .suffix(" 秒"),
                        )
                        .changed()
                    {
                        self.mark_dirty();
                    }
                });
                ui.label(
                    RichText::new(tr("0 秒 = 无缝切换（gapless）；大于 0 = 相邻曲目淡入淡出重叠时长。仅播放器模式自动切歌时生效，项目模式不受影响。"))
                        .size(11.0)
                        .color(p.text_tertiary),
                );
                ui.add_space(12.0);
                hline(ui, &p);
                ui.add_space(10.0);

                }
                if self.settings_cat_visible(3) {
                // 手动闪避（Alt 功能）
                ui.label(RichText::new(tr("手动闪避")).size(13.0).strong().color(p.text));
                ui.add_space(6.0);
                setting_row(ui, &p, "触发方式", |ui| {
                    let cur = self.data.settings.duck_mode;
                    egui::ComboBox::from_id_salt("settings_duck_mode")
                        .selected_text(
                            RichText::new(match cur {
                                DuckMode::Hold => "长按生效（按住时闪避）",
                                DuckMode::Toggle => "短按切换（点击 / 按 Alt 开关）",
                            })
                            .size(12.0),
                        )
                        .width(230.0)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(
                                    cur == DuckMode::Hold,
                                    "长按生效：按住按钮或左/右 Alt 时压低音乐，松开恢复",
                                )
                                .clicked()
                            {
                                self.data.settings.duck_mode = DuckMode::Hold;
                                self.manual_duck = false;
                                self.duck_button_held = false;
                                duck_mode_changed = true;
                                ui.close_menu();
                            }
                            if ui
                                .selectable_label(
                                    cur == DuckMode::Toggle,
                                    "短按切换：点击按钮或按一次左/右 Alt 切换开/关",
                                )
                                .clicked()
                            {
                                self.data.settings.duck_mode = DuckMode::Toggle;
                                duck_mode_changed = true;
                                ui.close_menu();
                            }
                        });
                });
                ui.label(
                    RichText::new(tr("作用于底栏「闪避」按钮与左 / 右 Alt 快捷键；闪避幅度与音效压低音乐共用（项目属性 → 总控）。"))
                        .size(11.5)
                        .color(p.text_tertiary),
                );
                ui.add_space(12.0);
                hline(ui, &p);
                ui.add_space(10.0);

                }
                if self.settings_cat_visible(3) {
                // 闪避参数化（P1-M7）
                ui.label(RichText::new(tr("闪避参数")).size(13.0).strong().color(p.text));
                ui.add_space(6.0);
                setting_row(ui, &p, "侧链源", |ui| {
                    let cur = self.data.settings.duck_sidechain;
                    egui::ComboBox::from_id_salt("settings_duck_sidechain")
                        .selected_text(RichText::new(cur.label()).size(12.0))
                        .width(180.0)
                        .show_ui(ui, |ui| {
                            for sc in DuckSidechain::ALL {
                                if ui.selectable_label(cur == sc, sc.label()).clicked() {
                                    self.data.settings.duck_sidechain = sc;
                                    duck_shape_changed = true;
                                    ui.close_menu();
                                }
                            }
                        });
                });
                ui.label(
                    RichText::new(tr("侧链源决定谁触发闪避：音效电平超过阈值自动压低，或手动按钮 / Alt 触发，或两者都可用。"))
                        .size(11.0)
                        .color(p.text_tertiary),
                );
                setting_row(ui, &p, "侧链阈值", |ui| {
                    if h_slider(
                        ui,
                        &mut self.data.settings.duck_threshold_db,
                        -60.0,
                        0.0,
                        150.0,
                        &p,
                        p.accent,
                    )
                    .changed()
                    {
                        self.data.settings.duck_threshold_db =
                            (self.data.settings.duck_threshold_db * 2.0).round() / 2.0;
                        duck_shape_changed = true;
                    }
                    ui.add(
                        egui::DragValue::new(&mut self.data.settings.duck_threshold_db)
                            .range(-60.0..=0.0)
                            .speed(0.5)
                            .suffix(" dB")
                            .fixed_decimals(1),
                    )
                    .on_hover_text(&tr("音效通道峰值超过该阈值才触发自动闪避（-60 dB 近似任何可闻音效）"));
                });
                setting_row(ui, &p, "启动 / 释放", |ui| {
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.data.settings.duck_attack_ms)
                                .range(5.0..=1000.0)
                                .speed(2.0)
                                .suffix(" ms")
                                .fixed_decimals(0),
                        )
                        .on_hover_text(&tr("进入闪避的过渡时间（越短越果断，越长越柔和）"))
                        .changed()
                    {
                        duck_shape_changed = true;
                    }
                    ui.label(RichText::new("/").size(11.0).color(p.text_tertiary));
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.data.settings.duck_release_ms)
                                .range(20.0..=3000.0)
                                .speed(5.0)
                                .suffix(" ms")
                                .fixed_decimals(0),
                        )
                        .on_hover_text(&tr("音乐恢复音量的过渡时间"))
                        .changed()
                    {
                        duck_shape_changed = true;
                    }
                });
                setting_row(ui, &p, "保持时间", |ui| {
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.data.settings.duck_hold_ms)
                                .range(0.0..=2000.0)
                                .speed(5.0)
                                .suffix(" ms")
                                .fixed_decimals(0),
                        )
                        .on_hover_text(&tr("触发消失后继续保持压低的时长（0 = 立即进入恢复）"))
                        .changed()
                    {
                        duck_shape_changed = true;
                    }
                    if btn_small(ui, &tr("试听闪避 1.2s"), &p)
                        .on_hover_text(&tr("播放音乐时点击，立即压低音乐 1.2 秒以试听深度与启动/恢复时间"))
                        .clicked()
                    {
                        preview_duck = true;
                    }
                });
                ui.add_space(10.0);
                hline(ui, &p);
                ui.add_space(10.0);

                }
                if self.settings_cat_visible(1) {
                // 限幅器与电平表参数（P1-M7）
                ui.label(RichText::new(tr("限幅器 / 电平表")).size(13.0).strong().color(p.text));
                ui.add_space(6.0);
                setting_row(ui, &p, "限幅阈值", |ui| {
                    if h_slider(
                        ui,
                        &mut self.data.settings.limit_threshold_db,
                        -12.0,
                        0.0,
                        150.0,
                        &p,
                        p.accent,
                    )
                    .changed()
                    {
                        self.data.settings.limit_threshold_db =
                            (self.data.settings.limit_threshold_db * 2.0).round() / 2.0;
                        limiter_param_changed = true;
                    }
                    ui.add(
                        egui::DragValue::new(&mut self.data.settings.limit_threshold_db)
                            .range(-12.0..=0.0)
                            .speed(0.5)
                            .suffix(" dB")
                            .fixed_decimals(1),
                    );
                });
                setting_row(ui, &p, "启动 / 释放", |ui| {
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.data.settings.limiter_attack_ms)
                                .range(0.0..=100.0)
                                .speed(0.5)
                                .suffix(" ms")
                                .fixed_decimals(1),
                        )
                        .on_hover_text(&tr("超阈值后压到阈值的时间；0 ms 为瞬时压制（推荐，可完全避免削波）"))
                        .changed()
                    {
                        limiter_param_changed = true;
                    }
                    ui.label(RichText::new("/").size(11.0).color(p.text_tertiary));
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.data.settings.limiter_release_ms)
                                .range(10.0..=1000.0)
                                .speed(5.0)
                                .suffix(" ms")
                                .fixed_decimals(0),
                        )
                        .on_hover_text(&tr("峰值回落后增益恢复到 1.0 的时间"))
                        .changed()
                    {
                        limiter_param_changed = true;
                    }
                });
                setting_row(ui, &p, "峰值保持", |ui| {
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.data.settings.meter_peak_hold_ms)
                                .range(200.0..=5000.0)
                                .speed(50.0)
                                .suffix(" ms")
                                .fixed_decimals(0),
                        )
                        .on_hover_text(&tr("电平表峰值线保持时间，之后回落"))
                        .changed()
                    {
                        limiter_param_changed = true;
                    }
                    let gr = self.limiter_gr;
                    let (txt, col) = if gr > 0.05 {
                        (format!("限幅器工作中 · GR -{gr:.1} dB"), p.warning)
                    } else if self.data.settings.auto_limit {
                        ("限幅器待命（无衰减）".to_string(), p.text_tertiary)
                    } else {
                        ("限幅器已关闭".to_string(), p.text_tertiary)
                    };
                    ui.label(RichText::new(txt).size(11.5).color(col));
                });
                ui.label(
                    RichText::new(tr("削波指示按限幅之后的输出判定：限幅器正常工作时不会误亮；实际削波事件仍会点亮底栏红点。"))
                        .size(11.0)
                        .color(p.text_tertiary),
                );
                ui.add_space(8.0);
                setting_row(ui, &p, "ReplayGain", |ui| {
                    if toggle(
                        ui,
                        &mut self.data.settings.replay_gain_enabled,
                        "启用 ReplayGain（播放器模式）",
                        &p,
                    )
                    .on_hover_text(&tr("读取曲目 ReplayGain 标签增益并按峰值保护应用到播放器队列；项目模式不受影响"))
                    .changed()
                    {
                        replay_gain_changed = true;
                    }
                });
                ui.label(
                    RichText::new(tr("添加/扫描曲目时解析 ReplayGain 标签；开启后播放器队列按标签响度播放（项目模式保持原始增益）。"))
                        .size(11.0)
                        .color(p.text_tertiary),
                );
                ui.add_space(12.0);
                hline(ui, &p);
                ui.add_space(10.0);

                }
                if self.settings_cat_visible(4) {
                // 远程控制（OSC / MIDI）
                ui.add_space(10.0);
                ui.label(RichText::new(tr("远程控制")).size(13.0).strong().color(p.text));
                ui.add_space(4.0);
                setting_row(ui, &p, "OSC 接收", |ui| {
                    if toggle(
                        ui,
                        &mut self.data.settings.osc_enabled,
                        "启用 OSC 监听",
                        &p,
                    )
                    .on_hover_text(&tr("监听 UDP 端口接收 /musiclist/* 命令（cue/play/stop/duck/go 等）"))
                    .changed()
                    {
                        osc_changed = true;
                    }
                });
                setting_row(ui, &p, "监听端口", |ui| {
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.data.settings.osc_port)
                                .range(1..=65535),
                        )
                        .changed()
                    {
                        osc_changed = true;
                    }
                });
                ui.label(
                    RichText::new(tr("命令地址：/musiclist/cue [槽位]、/play、/pause、/stop、/next、/prev、/duck [0|1]、/go、/stop_all。例：/musiclist/cue 3 触发音效板第 3 格。"))
                        .size(11.0)
                        .color(p.text_tertiary),
                );
                setting_row(ui, &p, "OSC 输出", |ui| {
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.data.settings.osc_send_host)
                                .hint_text(&tr("目标主机（留空关闭）"))
                                .desired_width(150.0),
                        )
                        .changed()
                    {
                        osc_changed = true;
                    }
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.data.settings.osc_send_port)
                                .range(1..=65535),
                        )
                        .changed()
                    {
                        osc_changed = true;
                    }
                });
                ui.label(
                    RichText::new(tr("cue 触发/停止时向目标发送 /musiclist/cue 消息（事件类型/项目/节目/曲目/槽位）；更换目标主机需重启软件生效。"))
                        .size(11.0)
                        .color(p.text_tertiary),
                );
                setting_row(ui, &p, "MIDI 输入", |ui| {
                    if toggle(
                        ui,
                        &mut self.data.settings.midi_enabled,
                        "启用 MIDI 监听",
                        &p,
                    )
                    .on_hover_text(&tr("监听 MIDI 输入：Note 0-8 触发音效板 1-9 格，36-44 播放队列 1-9 首，60 播放/暂停，61 停止，62 闪避，63/64 上下首，65 全部停止"))
                    .changed()
                    {
                        midi_changed = true;
                    }
                });
                setting_row(ui, &p, "MIDI 设备", |ui| {
                    let devices = crate::app::remote::list_midi_inputs();
                    let current = self.data.settings.midi_device.clone();
                    let label = if current.trim().is_empty() {
                        "第一个可用设备".to_string()
                    } else {
                        current.clone()
                    };
                    egui::ComboBox::from_id_salt("midi_device")
                        .selected_text(label)
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(current.trim().is_empty(), "第一个可用设备").clicked() {
                                self.data.settings.midi_device.clear();
                                midi_changed = true;
                            }
                            for d in &devices {
                                if ui.selectable_label(current == *d, d).clicked() {
                                    self.data.settings.midi_device = d.clone();
                                    midi_changed = true;
                                }
                            }
                        });
                    if devices.is_empty() {
                        ui.label(RichText::new(tr("（未检测到设备）")).size(11.0).color(p.text_tertiary));
                    }
                });
                ui.add_space(6.0);

                }
                if self.settings_cat_visible(4) {
                // vMix GT 字幕推送（P3-M10）
                ui.label(RichText::new(tr("vMix GT 字幕")).size(13.0).strong().color(p.text));
                ui.add_space(6.0);
                setting_row(ui, &p, "启用推送", |ui| {
                    if toggle(ui, &mut self.data.settings.vmix.enabled, &tr("播放时推送字幕到 vMix GT"), &p).changed() {
                        // 指纹变化会在下一帧自动重建推送器
                    }
                });
                setting_row(ui, &p, "主机", |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.data.settings.vmix.host)
                            .desired_width(160.0)
                            .font(egui::TextStyle::Body),
                    );
                    let mut port = self.data.settings.vmix.port as i32;
                    if ui.add(egui::DragValue::new(&mut port).range(1..=65535).prefix(":")).changed() {
                        self.data.settings.vmix.port = port as u16;
                    }
                });
                setting_row(ui, &p, "GT Title Input", |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.data.settings.vmix.input)
                            .desired_width(200.0)
                            .font(egui::TextStyle::Body),
                    );
                });
                setting_row(ui, &p, "播放字段", |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.data.settings.vmix.now_field)
                            .desired_width(120.0)
                            .font(egui::TextStyle::Body),
                    );
                });
                setting_row(ui, &p, "歌名字段", |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.data.settings.vmix.lyric_field)
                            .desired_width(120.0)
                            .font(egui::TextStyle::Body),
                    );
                });
                setting_row(ui, &p, "使用 TCP", |ui| {
                    toggle(ui, &mut self.data.settings.vmix.use_tcp, &tr("用 TCP API 替代 HTTP（默认 8089）"), &p);
                });
                setting_row(ui, &p, "停止时清空", |ui| {
                    toggle(ui, &mut self.data.settings.vmix.clear_on_stop, &tr("停止播放时清空两个字幕字段"), &p);
                });
                setting_row(ui, &p, "最近推送", |ui| {
                    let st = self.vmix_sender.status();
                    if st.sent_count == 0 && st.last_message.is_empty() {
                        ui.label(RichText::new(tr("尚未推送")).size(11.0).color(p.text_tertiary));
                    } else {
                        let color = if st.last_ok { p.success } else { p.danger };
                        ui.label(
                            RichText::new(trf("{} 次 · {}", &[&st.sent_count, &st.last_message]))
                                .size(11.0)
                                .color(color),
                        );
                    }
                });
                setting_row(ui, &p, "连接测试", |ui| {
                    if btn(ui, &tr("测试连接"), &p).clicked() {
                        let cfg = self.data.settings.vmix.clone();
                        let cell = self.vmix_test_result.clone();
                        if let Ok(mut g) = cell.lock() { *g = None; }
                        std::thread::spawn(move || {
                            let result = crate::app::vmix::test_connection(&cfg)
                                .map(|_| "连接成功，已发送测试文本".to_string());
                            if let Ok(mut g) = cell.lock() { *g = Some(result); }
                        });
                    }
                    if let Ok(cell) = self.vmix_test_result.lock() {
                        if let Some(result) = cell.as_ref() {
                            match result {
                                Ok(msg) => {
                                    ui.label(RichText::new(msg.clone()).size(11.0).color(p.success));
                                }
                                Err(e) => {
                                    ui.label(RichText::new(format!("失败：{e}")).size(11.0).color(p.danger));
                                }
                            }
                        }
                    }
                });
                ui.add_space(6.0);

                }
                if self.settings_cat_visible(5) {
                // 数据
                ui.label(RichText::new(tr("数据")).size(13.0).strong().color(p.text));
                ui.add_space(6.0);
                setting_row(ui, &p, "配置文件", |ui| {
                    let path = persist::data_file();
                    ui.add(
                        egui::Label::new(
                            RichText::new(path.to_string_lossy().to_string())
                                .size(12.0)
                                .color(p.text_secondary),
                        )
                        .truncate(),
                    );
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_space(84.0);
                    if btn(ui, &tr("立即保存"), &p).clicked() {
                        save_clicked = true;
                    }
                    if btn(ui, &tr("打开配置目录"), &p).clicked() {
                        open_dir = true;
                    }
                });
                ui.add_space(6.0);
                // 备份：保存时自动轮转（5 分钟内不重复），也可手动立即备份
                {
                    let backups = persist::list_backups().len();
                    setting_row(ui, &p, "诊断报告", |ui| {
                    if btn_small(ui, &tr("导出文本报告…"), &p).clicked() {
                        self.export_diagnostics(false);
                    }
                    if btn_small(ui, &tr("导出 JSON…"), &p).clicked() {
                        self.export_diagnostics(true);
                    }
                    ui.label(RichText::new(tr("包含系统/音频设备/引擎参数/播放状态/日志"))
                        .size(10.5).color(p.text_tertiary));
                });
                setting_row(ui, &p, "备份", |ui| {
                        ui.label(
                            RichText::new(format!("已有 {backups} 份自动备份"))
                                .size(12.0)
                                .color(p.text_secondary),
                        );
                        if btn_small(ui, &tr("立即备份"), &p).clicked() {
                            backup_clicked = true;
                        }
                    });
                    ui.label(
                        RichText::new(tr("保存时自动备份到配置目录的 backups 文件夹（保留最近 20 份）；异常退出后启动时可选择恢复备份。"))
                            .size(11.5)
                            .color(p.text_tertiary),
                    );
                }
                ui.add_space(6.0);
                setting_row(ui, &p, "自动保存", |ui| {
                    if toggle(ui, &mut self.data.settings.auto_save, &tr("修改后自动保存"), &p).changed() {
                        self.mark_dirty();
                    }
                });
                ui.label(
                    RichText::new(tr("关闭后修改不会自动写入，需要按 Ctrl+S 或点击底栏「未保存」手动保存。"))
                        .size(11.5)
                        .color(p.text_tertiary),
                );
                ui.add_space(6.0);
                {
                    let portable = persist::is_portable_enabled();
                    setting_row(ui, &p, "便携模式", |ui| {
                        let status = if portable {
                            "已开启（数据保存在程序目录的 data 文件夹）"
                        } else {
                            "未开启（数据保存在用户配置目录）"
                        };
                        ui.label(
                            RichText::new(status)
                                .size(12.0)
                                .color(if portable { p.accent } else { p.text_secondary }),
                        );
                        if btn_small(
                            ui,
                            if portable { "关闭便携模式" } else { "开启便携模式" },
                            &p,
                        )
                        .clicked()
                        {
                            toggle_portable = true;
                        }
                    });
                    ui.label(
                        RichText::new(tr("程序所在目录存在 portable.txt 时启用便携模式，数据保存在 exe 同目录的 data 文件夹；切换后需重启软件生效。"))
                            .size(11.5)
                            .color(p.text_tertiary),
                    );
                }
                ui.add_space(6.0);
                {
                    let assoc = self.assoc_status;
                    setting_row(ui, &p, "文件关联", |ui| {
                        let status = if assoc.linked > 0 {
                            trf("已关联 {}/{} 种音频格式", &[&assoc.linked, &assoc.total])
                        } else {
                            "未关联".to_string()
                        };
                        ui.label(
                            RichText::new(status)
                                .size(12.0)
                                .color(if assoc.linked > 0 { p.accent } else { p.text_secondary }),
                        );
                        if btn_small(ui, &tr("关联音频格式"), &p).clicked() {
                            register_assoc = true;
                        }
                        if assoc.linked > 0 && btn_small(ui, &tr("取消关联"), &p).clicked() {
                            unregister_assoc = true;
                        }
                    });
                    ui.label(
                        RichText::new(tr("关联后双击音频文件会用 MusicList 打开；不会覆盖你已有的其他默认关联。"))
                            .size(11.5)
                            .color(p.text_tertiary),
                    );
                }
                ui.add_space(12.0);
                hline(ui, &p);
                ui.add_space(10.0);

                }
                if self.settings_cat_visible(6) {
                // 快捷键
                ui.label(RichText::new(tr("快捷键绑定")).size(13.0).strong().color(p.text));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(tr("点击按钮后按下新按键即可绑定；Backspace 清除绑定，Esc 取消。"))
                        .size(11.0)
                        .color(p.text_tertiary),
                );
                ui.add_space(4.0);
                {
                    let hk = &self.data.settings.hotkeys;
                    let items: [(&str, &str, HotkeyTarget); 9] = [
                        ("播放 / 暂停", &hk.play_pause, HotkeyTarget::PlayPause),
                        ("停止", &hk.stop, HotkeyTarget::Stop),
                        ("上一首", &hk.prev_track, HotkeyTarget::PrevTrack),
                        ("下一首", &hk.next_track, HotkeyTarget::NextTrack),
                        ("添加音频文件", &hk.add_files, HotkeyTarget::AddFiles),
                        ("音效板上一页", &hk.sfx_page_prev, HotkeyTarget::SfxPagePrev),
                        ("音效板下一页", &hk.sfx_page_next, HotkeyTarget::SfxPageNext),
                        (
                            "起点选择器 → 播放指示器",
                            &hk.region_start_to_playhead,
                            HotkeyTarget::RegionStart,
                        ),
                        (
                            "终点选择器 → 播放指示器",
                            &hk.region_end_to_playhead,
                            HotkeyTarget::RegionEnd,
                        ),
                    ];
                    for (label, binding, target) in items {
                        ui.horizontal(|ui| {
                            name_label(ui, &p, label);
                            let is_rec = recording.as_ref() == Some(&target);
                            if hotkeys::recorder_button(ui, &p, binding, is_rec) {
                                new_recording = Some(target);
                            }
                        });
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        name_label(ui, &p, "数字键 1-9 触发音效");
                        if toggle(
                            ui,
                            &mut self.data.settings.sfx_keys_enabled,
                            "启用（小键盘或主键盘数字键）",
                            &p,
                        )
                        .changed()
                        {
                            self.mark_dirty();
                        }
                    });
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(tr("节目快捷键（按下后切换到对应节目）"))
                            .size(12.0)
                            .strong()
                            .color(p.text_secondary),
                    );
                    ui.add_space(4.0);
                    let programs: Vec<(u64, String, u64, String, Option<String>)> = self
                        .data
                        .projects
                        .iter()
                        .flat_map(|pr| {
                            pr.programs.iter().map(move |g| {
                                (pr.id, pr.name.clone(), g.id, g.name.clone(), g.hotkey.clone())
                            })
                        })
                        .collect();
                    if programs.is_empty() {
                        ui.label(RichText::new(tr("还没有节目")).size(11.5).color(p.text_tertiary));
                    }
                    for (pid, pname, gid, gname, hk) in programs {
                        ui.horizontal(|ui| {
                            name_label(ui, &p, &format!("{pname} / {gname}"));
                            let target = HotkeyTarget::Program {
                                project_id: pid,
                                program_id: gid,
                            };
                            let is_rec = recording.as_ref() == Some(&target);
                            if hotkeys::recorder_button(ui, &p, hk.as_deref().unwrap_or(""), is_rec)
                            {
                                new_recording = Some(target);
                            }
                        });
                    }
                }
                scroll_bottom_pad(ui);
                } // 快捷键段

                // 每页底部：重置本页（二次确认）+ 版本信息
                ui.add_space(12.0);
                hline(ui, &p);
                ui.add_space(8.0);
                let cat = self.data.settings.settings_last_category;
                let cat_name = SETTINGS_CATEGORIES[cat as usize].0;
                ui.horizontal(|ui| {
                    if !reset_confirm {
                        if btn_small(ui, &trf("重置「{cat_name}」本页设置", &[&cat_name]), &p).clicked() {
                            reset_confirm = true;
                        }
                    } else {
                        ui.label(RichText::new(tr("确定恢复本页默认？")).size(11.5).color(p.warning));
                        if btn_small(ui, &tr("确认重置"), &p).clicked() {
                            self.reset_settings_category(cat);
                            reset_confirm = false;
                        }
                        if btn_small(ui, &tr("取消"), &p).clicked() {
                            reset_confirm = false;
                        }
                    }
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(tr("MusicList v0.5.0 · 音乐节目排歌软件 · Rust + egui"))
                        .size(11.5)
                        .color(p.text_tertiary),
                );
                scroll_bottom_pad(ui);
                    }); // scroll.show
                    }); // 右侧内容区 vertical
                }); // horizontal_top
            });

        self.show_settings = open;
        if let Some(dev) = pick_device {
            self.switch_audio_device(dev);
        }
        if let Some(t) = new_recording {
            self.recording = Some(t);
        }
        if let Some(theme) = new_theme {
            self.data.settings.theme = theme;
            self.mark_dirty();
        }
        if let Some(lang) = new_language {
            self.data.settings.language = lang;
            self.mark_dirty();
        }
        if volume_changed {
            self.sync_volumes();
            self.mark_dirty();
        }
        if duck_mode_changed {
            self.mark_dirty();
        }
        if duck_shape_changed {
            self.sync_duck();
            self.mark_dirty();
        }
        if limiter_param_changed {
            self.sync_limiter();
            self.mark_dirty();
        }
        if replay_gain_changed {
            self.controller
                .refresh_params(self.engine.as_ref(), &self.data);
            self.mark_dirty();
        }
        if osc_changed {
            self.sync_osc();
            self.mark_dirty();
        }
        if midi_changed {
            self.sync_midi();
            self.mark_dirty();
        }
        if preview_duck {
            self.trigger_duck_preview();
        }
        if save_clicked {
            self.save_now();
            self.show_toast(ToastKind::Success, tr("已保存配置"));
        }
        if backup_clicked {
            // 先落盘当前数据，再生成备份，避免备份落后于最新修改
            self.save_now();
            match persist::backup_now() {
                Ok(path) => self.show_toast(
                    ToastKind::Success,
                    trf("已备份到 {}", &[&path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()]),
                ),
                Err(e) => self.show_toast(ToastKind::Error, e),
            }
        }
        if toggle_portable {
            let enable = !persist::is_portable_enabled();
            match persist::set_portable_enabled(enable) {
                Ok(()) => {
                    self.mark_dirty();
                    self.show_toast(
                        ToastKind::Success,
                        if enable {
                            "已开启便携模式，重启软件后生效（数据目录：程序目录\\data）"
                        } else {
                            "已关闭便携模式，重启软件后生效"
                        },
                    );
                }
                Err(e) => self.show_toast(ToastKind::Error, e),
            }
        }
        if register_assoc {
            match integration::register_audio_associations() {
                Ok(res) => {
                    self.assoc_status = integration::association_status();
                    self.show_toast(
                        ToastKind::Success,
                        format!(
                            "已关联 {} 种音频格式{}",
                            res.linked,
                            if res.skipped > 0 {
                                trf("（跳过 {} 种已有默认关联的格式）", &[&res.skipped])
                            } else {
                                String::new()
                            }
                        ),
                    );
                }
                Err(e) => self.show_toast(ToastKind::Error, format!("关联音频格式失败：{e}")),
            }
        }
        if unregister_assoc {
            match integration::unregister_audio_associations() {
                Ok(n) => {
                    self.assoc_status = integration::association_status();
                    self.show_toast(ToastKind::Success, format!("已取消关联 {n} 种音频格式"));
                }
                Err(e) => self.show_toast(ToastKind::Error, format!("取消关联失败：{e}")),
            }
        }
        if open_dir {
            let dir = persist::data_dir();
            let _ = std::fs::create_dir_all(&dir);
            #[cfg(target_os = "windows")]
            {
                let _ = std::process::Command::new("explorer").arg(&dir).spawn();
            }
            #[cfg(target_os = "macos")]
            {
                let _ = std::process::Command::new("open").arg(&dir).spawn();
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
            }
        }
    }
}
