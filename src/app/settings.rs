//! 设置窗口：外观、音频输出、音量、数据与快捷键

use crate::app::hotkeys;
use crate::app::theme::Palette;
use crate::app::widgets::*;
use crate::app::{HotkeyTarget, MusicListApp, ToastKind};
use crate::model::ThemeMode;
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
        let mut pick_device: Option<Option<String>> = None;
        let mut new_recording: Option<HotkeyTarget> = None;
        let recording = self.recording.clone();
        let devices = self.audio_devices.clone();
        let cur_device = self.data.settings.audio_device.clone();

        egui::Window::new("设置")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(470.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(460.0);
                egui::ScrollArea::vertical()
                    .id_salt("settings_scroll")
                    .max_height(600.0)
                    .auto_shrink([false, true])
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
                    if h_slider(ui, &mut self.data.settings.master_volume, 0.0, 1.0, 220.0, &p, p.accent)
                        .changed()
                    {
                        volume_changed = true;
                    }
                    ui.label(
                        RichText::new(format!(
                            "{:>3.0}%",
                            self.data.settings.master_volume * 100.0
                        ))
                        .size(12.5)
                        .color(p.text)
                        .monospace(),
                    );
                });
                setting_row(ui, &p, "音乐音量", |ui| {
                    if h_slider(ui, &mut self.data.settings.music_volume, 0.0, 1.0, 220.0, &p, p.accent)
                        .changed()
                    {
                        volume_changed = true;
                    }
                    ui.label(
                        RichText::new(format!(
                            "{:>3.0}%",
                            self.data.settings.music_volume * 100.0
                        ))
                        .size(12.5)
                        .color(p.text)
                        .monospace(),
                    );
                });
                setting_row(ui, &p, "音效音量", |ui| {
                    if h_slider(ui, &mut self.data.settings.sfx_volume, 0.0, 1.0, 220.0, &p, p.accent)
                        .changed()
                    {
                        volume_changed = true;
                    }
                    ui.label(
                        RichText::new(format!(
                            "{:>3.0}%",
                            self.data.settings.sfx_volume * 100.0
                        ))
                        .size(12.5)
                        .color(p.text)
                        .monospace(),
                    );
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new("总音量作用于全部声音；音乐与音效音量分别控制音乐通道与音效板。")
                        .size(11.5)
                        .color(p.text_tertiary),
                );
                ui.add_space(12.0);
                hline(ui, &p);
                ui.add_space(10.0);

                // 数据
                ui.label(RichText::new("数据").size(13.0).strong().color(p.text));
                ui.add_space(6.0);
                setting_row(ui, &p, "配置文件", |ui| {
                    let path = persist::data_file();
                    ui.label(
                        RichText::new(path.to_string_lossy().to_string())
                            .size(12.0)
                            .color(p.text_secondary),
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
                ui.add_space(4.0);
                ui.label(
                    RichText::new("所有项目、节目、播放列表与音效板属性都会自动保存到该 JSON 文件。")
                        .size(11.5)
                        .color(p.text_tertiary),
                );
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
                        if ui
                            .checkbox(
                                &mut self.data.settings.sfx_keys_enabled,
                                RichText::new("启用（小键盘或主键盘数字键）")
                                    .size(12.0)
                                    .color(p.text),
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
                    RichText::new("MusicList v0.1.0 · 音乐节目排歌软件 · Rust + egui")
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
        if save_clicked {
            self.save_now();
            self.show_toast(ToastKind::Success, "已保存配置");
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
