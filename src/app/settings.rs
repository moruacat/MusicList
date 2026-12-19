//! 设置窗口：外观、音频输出、音量、数据与快捷键

use crate::app::hotkeys;
use crate::app::integration;
use crate::app::theme::Palette;
use crate::app::widgets::*;
use crate::app::{HotkeyTarget, MusicListApp, ToastKind};
use crate::model::{ThemeMode, EQ_LABELS, EQ_PRESETS};
use crate::persist;
use egui::{vec2, Align2, CornerRadius, RichText, Sense, Stroke, StrokeKind, Ui};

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

impl MusicListApp {
    pub fn ui_settings(&mut self, ctx: &egui::Context) {
        let p = self.p;
        let mut open = self.show_settings;
        let mut new_theme: Option<ThemeMode> = None;
        let mut volume_changed = false;
        let mut open_dir = false;
        let mut save_clicked = false;
        let mut toggle_portable = false;
        let mut register_assoc = false;
        let mut unregister_assoc = false;
        let mut master_eq_changed = false;
        let mut duck_changed = false;
        let mut pick_device: Option<Option<String>> = None;
        let mut new_recording: Option<HotkeyTarget> = None;
        let recording = self.recording.clone();
        let devices = self.audio_devices.clone();
        let cur_device = self.data.settings.audio_device.clone();

        egui::Window::new("设置")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([470.0, 660.0])
            .min_size([430.0, 360.0])
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(460.0);
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt("settings_scroll")
                    .max_height(600.0)
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible);
                if let Ok(v) = std::env::var("MUSICLIST_SETTINGS_SCROLL") {
                    if let Ok(offset) = v.parse::<f32>() {
                        scroll = scroll.vertical_scroll_offset(offset);
                    }
                }
                scroll
                    .show(ui, |ui| {
                ui.set_width(460.0);

                // 外观
                ui.label(RichText::new("外观").size(13.0).strong().color(p.text));
                ui.add_space(6.0);
                setting_row(ui, &p, "主题", |ui| {
                    for (mode, label) in [(ThemeMode::Dark, "深色"), (ThemeMode::Light, "浅色")] {
                        let active = self.data.settings.theme == mode;
                        if choice_button(ui, &p, label, active).clicked() && !active {
                            new_theme = Some(mode);
                        }
                    }
                });
                ui.add_space(12.0);
                hline(ui, &p);
                ui.add_space(10.0);

                // 音频输出
                ui.label(RichText::new("音频输出").size(13.0).strong().color(p.text));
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
                                RichText::new("Symphonia 解码 + 10 段参数均衡器 + CPAL 输出")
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
                            RichText::new("请检查系统是否有可用的音频输出设备，然后重启软件。")
                                .size(11.5)
                                .color(p.text_tertiary),
                        );
                    }
                }
                ui.add_space(12.0);
                hline(ui, &p);
                ui.add_space(10.0);

                // 音量
                ui.label(RichText::new("音量").size(13.0).strong().color(p.text));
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
                    RichText::new("总音量作用于全部声音；音乐与音效音量分别控制音乐通道与音效板。")
                        .size(11.5)
                        .color(p.text_tertiary),
                );
                ui.add_space(8.0);
                setting_row(ui, &p, "自动压制", |ui| {
                    if toggle(
                        ui,
                        &mut self.data.settings.auto_duck,
                        "音效播放时自动压低音乐",
                        &p,
                    )
                    .changed()
                    {
                        duck_changed = true;
                    }
                });
                if self.data.settings.auto_duck {
                    setting_row(ui, &p, "压制幅度", |ui| {
                        if h_slider(
                            ui,
                            &mut self.data.settings.duck_amount,
                            0.0,
                            1.0,
                            180.0,
                            &p,
                            p.accent,
                        )
                        .changed()
                        {
                            duck_changed = true;
                        }
                        let mut pct = (self.data.settings.duck_amount * 100.0).round() as i32;
                        if ui
                            .add_sized(
                                vec2(54.0, 18.0),
                                egui::DragValue::new(&mut pct)
                                    .range(0..=100)
                                    .speed(1.0)
                                    .suffix("%"),
                            )
                            .changed()
                        {
                            self.data.settings.duck_amount = pct.clamp(0, 100) as f32 / 100.0;
                            duck_changed = true;
                        }
                    });
                }
                ui.label(
                    RichText::new("自动压制：音效响起时音乐通道自动降低指定比例，音效结束后平滑恢复。")
                        .size(11.5)
                        .color(p.text_tertiary),
                );
                ui.add_space(12.0);
                hline(ui, &p);
                ui.add_space(10.0);

                // 总均衡器
                ui.label(RichText::new("总均衡器").size(13.0).strong().color(p.text));
                ui.add_space(4.0);
                ui.label(
                    RichText::new("作用于最终混音输出（音乐 + 音效），每个频段均可直接输入数值。")
                        .size(11.0)
                        .color(p.text_tertiary),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if toggle(ui, &mut self.data.settings.master_eq.enabled, "启用", &p).changed() {
                        master_eq_changed = true;
                    }
                    egui::ComboBox::from_id_salt("master_eq_preset")
                        .selected_text(RichText::new("预设").size(12.0))
                        .width(110.0)
                        .show_ui(ui, |ui| {
                            for preset in EQ_PRESETS {
                                if ui.selectable_label(false, preset.name).clicked() {
                                    self.data.settings.master_eq.set_preset(preset);
                                    self.data.settings.master_eq.enabled = true;
                                    master_eq_changed = true;
                                }
                            }
                        });
                    if btn_small(ui, "重置", &p).clicked() {
                        self.data.settings.master_eq.reset();
                        master_eq_changed = true;
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("前级").size(12.0).color(p.text_secondary));
                    let mut pre = self.data.settings.master_eq.preamp_db;
                    if h_slider(ui, &mut pre, -12.0, 12.0, 160.0, &p, p.accent).changed() {
                        self.data.settings.master_eq.preamp_db = (pre * 2.0).round() / 2.0;
                        master_eq_changed = true;
                    }
                    let mut pre_in = self.data.settings.master_eq.preamp_db;
                    if drag_f32(ui, &mut pre_in, -12.0..=12.0, 0.5, " dB", 1, 68.0).changed() {
                        self.data.settings.master_eq.preamp_db = (pre_in * 2.0).round() / 2.0;
                        master_eq_changed = true;
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for i in 0..10 {
                        ui.allocate_ui_with_layout(
                            vec2(34.0, 112.0),
                            egui::Layout::top_down(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.y = 3.0;
                                ui.set_width(34.0);
                                let mut v = self.data.settings.master_eq.bands_db[i];
                                let dresp = band_drag(ui, &mut v, 32.0);
                                let fresp = eq_fader(ui, &mut v, &p, 80.0);
                                if dresp.changed() || fresp.changed() {
                                    self.data.settings.master_eq.bands_db[i] = v;
                                    if !self.data.settings.master_eq.enabled {
                                        self.data.settings.master_eq.enabled = true;
                                    }
                                    master_eq_changed = true;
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
                ui.add_space(12.0);
                hline(ui, &p);
                ui.add_space(10.0);

                // 数据
                ui.label(RichText::new("数据").size(13.0).strong().color(p.text));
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
                    if btn(ui, "立即保存", &p).clicked() {
                        save_clicked = true;
                    }
                    if btn(ui, "打开配置目录", &p).clicked() {
                        open_dir = true;
                    }
                });
                ui.add_space(6.0);
                setting_row(ui, &p, "自动保存", |ui| {
                    if toggle(ui, &mut self.data.settings.auto_save, "修改后自动保存", &p).changed() {
                        self.mark_dirty();
                    }
                });
                ui.label(
                    RichText::new("关闭后修改不会自动写入，需要按 Ctrl+S 或点击底栏「未保存」手动保存。")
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
                        RichText::new("程序所在目录存在 portable.txt 时启用便携模式，数据保存在 exe 同目录的 data 文件夹；切换后需重启软件生效。")
                            .size(11.5)
                            .color(p.text_tertiary),
                    );
                }
                ui.add_space(6.0);
                {
                    let assoc = self.assoc_status;
                    setting_row(ui, &p, "文件关联", |ui| {
                        let status = if assoc.linked > 0 {
                            format!("已关联 {}/{} 种音频格式", assoc.linked, assoc.total)
                        } else {
                            "未关联".to_string()
                        };
                        ui.label(
                            RichText::new(status)
                                .size(12.0)
                                .color(if assoc.linked > 0 { p.accent } else { p.text_secondary }),
                        );
                        if btn_small(ui, "关联音频格式", &p).clicked() {
                            register_assoc = true;
                        }
                        if assoc.linked > 0 && btn_small(ui, "取消关联", &p).clicked() {
                            unregister_assoc = true;
                        }
                    });
                    ui.label(
                        RichText::new("关联后双击音频文件会用 MusicList 打开；不会覆盖你已有的其他默认关联。")
                            .size(11.5)
                            .color(p.text_tertiary),
                    );
                }
                ui.add_space(12.0);
                hline(ui, &p);
                ui.add_space(10.0);

                // 快捷键
                ui.label(RichText::new("快捷键绑定").size(13.0).strong().color(p.text));
                ui.add_space(4.0);
                ui.label(
                    RichText::new("点击按钮后按下新按键即可绑定；Backspace 清除绑定，Esc 取消。")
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
                        RichText::new("节目快捷键（按下后切换到对应节目）")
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
                        ui.label(RichText::new("还没有节目").size(11.5).color(p.text_tertiary));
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
                ui.add_space(12.0);
                hline(ui, &p);
                ui.add_space(8.0);
                ui.label(
                    RichText::new("MusicList v0.4.0 · 音乐节目排歌软件 · Rust + egui")
                        .size(11.5)
                        .color(p.text_tertiary),
                );
                    });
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
        if volume_changed {
            self.sync_volumes();
            self.mark_dirty();
        }
        if master_eq_changed {
            self.sync_master_eq();
            self.mark_dirty();
        }
        if duck_changed {
            self.sync_duck();
            self.mark_dirty();
        }
        if save_clicked {
            self.save_now();
            self.show_toast(ToastKind::Success, "已保存配置");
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
                                format!("（跳过 {} 种已有默认关联的格式）", res.skipped)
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
