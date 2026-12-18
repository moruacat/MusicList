//! 设置窗口：外观、音频输出、音量、数据与快捷键

use crate::app::theme::Palette;
use crate::app::widgets::*;
use crate::app::{MusicListApp, ToastKind};
use crate::model::ThemeMode;
use crate::persist;
use egui::{vec2, Align2, CornerRadius, RichText, Sense, Stroke, StrokeKind, Ui};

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
                match &self.engine {
                    Some(engine) => {
                        setting_row(ui, &p, "输出设备", |ui| {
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
                ui.label(RichText::new("快捷键").size(13.0).strong().color(p.text));
                ui.add_space(6.0);
                for (key, desc) in [
                    ("空格", "播放 / 暂停"),
                    ("Ctrl + O", "添加音频文件"),
                    ("Esc", "关闭设置 / 取消选择"),
                    ("双击列表项", "播放该曲目"),
                    ("拖拽音频到窗口", "添加到当前播放列表 / 队列"),
                ] {
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            vec2(110.0, 18.0),
                            egui::Label::new(RichText::new(key).size(12.0).color(p.accent).monospace()),
                        );
                        ui.label(RichText::new(desc).size(12.0).color(p.text_secondary));
                    });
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
