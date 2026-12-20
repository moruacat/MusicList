//! 右侧属性面板：单曲音量、起始段、淡入淡出、10 段均衡器、循环

use crate::app::i18n::trf;
use crate::app::i18n::tr;
use crate::app::theme::Palette;
use crate::app::widgets::*;
use crate::app::{hotkeys, HotkeyTarget, MusicListApp};
use crate::audio::waveform::{waveform_or_compute, Waveform, BUCKETS_PER_SEC};
use crate::model::*;
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Layout, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui,
};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

/// 内嵌波形图缓存（标记与选区选项卡右侧）
pub struct InlineWave {
    pub item_id: u64,
    pub waveform: Option<Arc<Waveform>>,
    pub rx: Option<Receiver<Result<Arc<Waveform>, String>>>,
    pub error: Option<String>,
}

fn section_title(ui: &mut Ui, p: &Palette, title: &str) {
    ui.label(RichText::new(title).size(12.0).strong().color(p.text_secondary));
    ui.add_space(2.0);
}

/// 歌词行列表（P3-M9 第二批）：显示行时间/文本/逐字进度，点击行返回其时间供跳转。
/// `current` 为当前播放行索引（高亮）。
fn ui_lyric_list(
    ui: &mut Ui,
    p: &Palette,
    item: &TrackItem,
    current: Option<usize>,
    active_pos: f64,
) -> Option<f64> {
    let mut jump: Option<f64> = None;
    if item.lyrics.is_empty() {
        ui.label(
            RichText::new(tr("尚无歌词，点「歌词…」导入或编辑"))
                .size(11.0)
                .color(p.text_tertiary),
        );
        return None;
    }
    let max_h = 150.0;
    let mut current_rect: Option<Rect> = None;
    egui::ScrollArea::vertical()
        .id_salt("props_lyric_list")
        .max_height(max_h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (i, line) in item.lyrics.iter().enumerate() {
                let is_cur = current == Some(i);
                let (rect, resp) = ui.allocate_exact_size(
                    vec2(ui.available_width(), 24.0),
                    Sense::click(),
                );
                if is_cur {
                    current_rect = Some(rect);
                }
                if is_cur {
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(4), p.selection);
                } else if resp.hovered() {
                    ui.painter().rect_filled(rect, CornerRadius::same(4), p.hover);
                }
                // 行时间
                ui.painter().text(
                    rect.left_center() + vec2(6.0, 0.0),
                    Align2::LEFT_CENTER,
                    super::widgets::fmt_time(line.time),
                    FontId::monospace(11.0),
                    if is_cur { p.accent } else { p.text_tertiary },
                );
                // 逐字进度点：已唱 ● / 未唱 ○
                let painted = !line.char_times.is_empty();
                let sung = line
                    .char_times
                    .iter()
                    .filter(|t| active_pos >= **t)
                    .count();
                let marker = if painted {
                    format!(" {sung}/{}", line.char_count())
                } else {
                    " ·".to_string()
                };
                ui.painter().text(
                    rect.right_center() - vec2(6.0, 0.0),
                    Align2::RIGHT_CENTER,
                    marker,
                    FontId::proportional(10.5),
                    if painted { p.success } else { p.text_tertiary },
                );
                // 文本（截断显示）
                let text_rect = Rect::from_min_max(
                    pos2(rect.left() + 48.0, rect.top()),
                    pos2(rect.right() - 48.0, rect.bottom()),
                );
                if text_rect.width() > 20.0 {
                    let label = egui::Label::new(RichText::new(&line.text).size(11.5)
                        .color(if is_cur { p.text } else { p.text_secondary }))
                        .truncate();
                    ui.put(text_rect, label);
                }
                if resp.clicked() {
                    jump = Some(line.time);
                }
            }
            // 当前行滚出可视区时自动跟随（P3-M12 打磨）：播放进度推进后当前行不会看不见
            if let Some(r) = current_rect {
                let clip = ui.clip_rect();
                if r.top() < clip.top() || r.bottom() > clip.bottom() {
                    ui.scroll_to_rect(r, Some(Align::Center));
                }
            }
        });
    jump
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
    /// 单曲按钮绑定控件：录制按钮 + 清除（主键盘 1-9 与设置快捷键由校验拦截）
    fn ui_binding_control(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        item_id: u64,
        binding: &mut Option<String>,
        dirty: &mut bool,
    ) {
        let target = HotkeyTarget::Track(item_id);
        let is_rec = self.recording.as_ref() == Some(&target);
        let cur = binding.clone().unwrap_or_default();
        if hotkeys::recorder_button(ui, p, &cur, is_rec) {
            self.recording = if is_rec { None } else { Some(target) };
        }
        if binding.is_some() && btn_small(ui, &tr("清除"), p).clicked() {
            *binding = None;
            *dirty = true;
            if is_rec {
                self.recording = None;
            }
        }
    }

    /// 自动下一首 UI 信息：当前三态模式、生效值与来源标签（继承自组 / 继承自列表 / 手动覆盖）
    fn auto_next_badge(&self, item_id: u64) -> (AutoNextMode, bool, &'static str) {
        let Some(item) = self.data.find_track(item_id) else {
            return (AutoNextMode::Inherit, true, "继承自列表");
        };
        let mode = item.auto_next_mode_effective();
        for project in &self.data.projects {
            for program in &project.programs {
                if let Some(idx) = program.playlist.iter().position(|t| t.id == item_id) {
                    if let Some((val, src)) = program.resolve_auto_next(idx) {
                        return (mode, val, src.label());
                    }
                }
            }
        }
        let val = match mode {
            AutoNextMode::ManualOn => true,
            AutoNextMode::ManualOff => false,
            AutoNextMode::Inherit => item.auto_next,
        };
        let src = match mode {
            AutoNextMode::Inherit => "继承自列表",
            _ => "手动覆盖",
        };
        (mode, val, src)
    }

    /// 确保内嵌波形缓存对应选中曲目（后台线程计算峰值包络）
    fn ensure_inline_wave(&mut self, id: u64, path: &std::path::Path) {
        let need = match &self.inline_wave {
            Some(w) => w.item_id != id,
            None => true,
        };
        if need {
            let (tx, rx) = channel();
            let path = path.to_path_buf();
            std::thread::spawn(move || {
                let res = waveform_or_compute(&path, BUCKETS_PER_SEC);
                let _ = tx.send(res);
            });
            self.inline_wave = Some(InlineWave {
                item_id: id,
                waveform: None,
                rx: Some(rx),
                error: None,
            });
        }
        if let Some(w) = &mut self.inline_wave {
            if let Some(rx) = &w.rx {
                match rx.try_recv() {
                    Ok(Ok(v)) => {
                        w.waveform = Some(v);
                        w.rx = None;
                    }
                    Ok(Err(e)) => {
                        w.error = Some(e);
                        w.rx = None;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    Err(_) => w.rx = None,
                }
            }
        }
    }

    /// 多选批量编辑面板（M3）：选中 2 首及以上时显示，返回 true 表示已渲染
    fn ui_batch_props(&mut self, ui: &mut Ui, p: &Palette) -> bool {
        let ids: Vec<u64> = self.selected_set.iter().copied().collect();
        if ids.len() < 2 {
            return false;
        }
        let items: Vec<TrackItem> = ids
            .iter()
            .filter_map(|id| self.data.find_track(*id).cloned())
            .collect();
        if items.len() < 2 {
            return false;
        }
        let mut dirty = false;
        let mut set_gain: Option<f32> = None;
        let mut set_fade_in: Option<f64> = None;
        let mut set_fade_out: Option<f64> = None;
        let mut set_loop: Option<bool> = None;
        let mut set_auto_mode: Option<AutoNextMode> = None;
        let mut apply_preset_idx: Option<usize> = None;
        let mut reset_all = false;

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(trf("已选 {} 首 · 批量编辑", &[&items.len()]))
                    .size(13.5)
                    .strong()
                    .color(p.text),
            );
            ui.label(
                RichText::new(tr("未修改项保持原值"))
                    .size(11.0)
                    .color(p.text_tertiary),
            );
        });
        ui.add_space(4.0);
        hline(ui, p);
        ui.add_space(8.0);

        // 音量
        section_title(ui, p, "音量（批量设置）");
        let gain_first = items[0].gain_db;
        let gain_same = items.iter().all(|t| (t.gain_db - gain_first).abs() < 0.05);
        ui.horizontal(|ui| {
            let mut g = if gain_same { gain_first } else { 0.0 };
            if h_slider(ui, &mut g, -24.0, 12.0, 150.0, p, p.accent).changed() {
                set_gain = Some((g * 10.0).round() / 10.0);
            }
            if drag_f32(ui, &mut g, -24.0..=12.0, 0.5, " dB", 1, 68.0).changed() {
                set_gain = Some((g * 10.0).round() / 10.0);
            }
            if !gain_same {
                ui.label(RichText::new(tr("混合值")).size(11.0).color(p.text_tertiary));
            }
        });
        ui.add_space(8.0);

        // 淡入 / 淡出
        section_title(ui, p, "淡入 / 淡出（批量设置）");
        let fi_first = items[0].fade_in;
        let fi_same = items.iter().all(|t| (t.fade_in - fi_first).abs() < 0.05);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("淡入")).size(11.5).color(p.text_secondary));
            let mut v = if fi_same { fi_first as f32 } else { 0.0 };
            if h_slider(ui, &mut v, 0.0, 15.0, 120.0, p, p.accent).changed() {
                set_fade_in = Some(((v as f64) * 10.0).round() / 10.0);
            }
            let mut fv = if fi_same { fi_first as f32 } else { 0.0 };
            if drag_f32(ui, &mut fv, 0.0..=15.0, 0.1, " s", 1, 60.0).changed() {
                set_fade_in = Some(((fv as f64) * 10.0).round() / 10.0);
            }
            if !fi_same {
                ui.label(RichText::new(tr("混合")).size(11.0).color(p.text_tertiary));
            }
        });
        let fo_first = items[0].fade_out;
        let fo_same = items.iter().all(|t| (t.fade_out - fo_first).abs() < 0.05);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("淡出")).size(11.5).color(p.text_secondary));
            let mut v = if fo_same { fo_first as f32 } else { 0.0 };
            if h_slider(ui, &mut v, 0.0, 15.0, 120.0, p, p.accent).changed() {
                set_fade_out = Some(((v as f64) * 10.0).round() / 10.0);
            }
            let mut fv = if fo_same { fo_first as f32 } else { 0.0 };
            if drag_f32(ui, &mut fv, 0.0..=15.0, 0.1, " s", 1, 60.0).changed() {
                set_fade_out = Some(((fv as f64) * 10.0).round() / 10.0);
            }
            if !fo_same {
                ui.label(RichText::new(tr("混合")).size(11.0).color(p.text_tertiary));
            }
        });
        ui.add_space(8.0);

        // 循环 / 自动下一首
        section_title(ui, p, "循环 / 自动下一首（批量设置）");
        let loop_all = items.iter().all(|t| t.loop_track);
        let loop_none = items.iter().all(|t| !t.loop_track);
        ui.horizontal(|ui| {
            let mut lv = loop_all;
            if toggle(ui, &mut lv, &tr("循环"), p).changed() {
                set_loop = Some(lv);
            }
            if !loop_all && !loop_none {
                ui.label(RichText::new(tr("混合值")).size(11.0).color(p.text_tertiary));
            }
        });
        let mode_first = items[0].auto_next_mode_effective();
        let mode_same = items
            .iter()
            .all(|t| t.auto_next_mode_effective() == mode_first);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "自动下一首：{}",
                    if mode_same { mode_first.label() } else { "混合值" }
                ))
                .size(11.5)
                .color(if mode_same { p.text_secondary } else { p.accent }),
            )
            .on_hover_text(&tr("多选曲目自动下一首三态；来源（继承自组 / 继承自列表 / 手动覆盖）可在单选属性中查看"));
        });
        ui.horizontal_wrapped(|ui| {
            for m in AutoNextMode::ALL {
                if btn_small(ui, &trf(&tr("全部{}"), &[&m.label()]), p)
                    .on_hover_text(m.hint())
                    .clicked()
                {
                    set_auto_mode = Some(m);
                }
            }
        });
        if !mode_same {
            ui.label(
                RichText::new(tr("混合值：选中曲目的自动下一首模式不一致，可用上方按钮一键覆盖"))
                    .size(11.0)
                    .color(p.accent),
            );
        }
        ui.add_space(8.0);

        // 均衡器预设 / 重置
        section_title(ui, p, "均衡器预设（批量应用）");
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("batch_eq_preset")
                .selected_text(RichText::new(tr("选择预设…")).size(12.0))
                .width(140.0)
                .show_ui(ui, |ui| {
                    for (pi, preset) in EQ_PRESETS.iter().enumerate() {
                        if ui.selectable_label(false, preset.name).clicked() {
                            apply_preset_idx = Some(pi);
                            ui.close_menu();
                        }
                    }
                });
            if btn_small(ui, &tr("重置属性"), p).clicked() {
                reset_all = true;
            }
        });

        // 应用修改
        if let Some(v) = set_gain {
            for id in &ids {
                if let Some(t) = self.data.find_track_mut(*id) {
                    t.gain_db = v;
                }
            }
            dirty = true;
        }
        if let Some(v) = set_fade_in {
            for id in &ids {
                if let Some(t) = self.data.find_track_mut(*id) {
                    t.fade_in = v;
                }
            }
            dirty = true;
        }
        if let Some(v) = set_fade_out {
            for id in &ids {
                if let Some(t) = self.data.find_track_mut(*id) {
                    t.fade_out = v;
                }
            }
            dirty = true;
        }
        if let Some(v) = set_loop {
            for id in &ids {
                if let Some(t) = self.data.find_track_mut(*id) {
                    t.loop_track = v;
                }
            }
            dirty = true;
        }
        if let Some(mode) = set_auto_mode {
            for id in &ids {
                if let Some(t) = self.data.find_track_mut(*id) {
                    t.set_auto_next_mode(mode);
                }
            }
            dirty = true;
        }
        if let Some(pi) = apply_preset_idx {
            let preset = &EQ_PRESETS[pi];
            for id in &ids {
                if let Some(t) = self.data.find_track_mut(*id) {
                    t.eq.set_preset(preset);
                    t.eq.enabled = true;
                }
            }
            dirty = true;
        }
        if reset_all {
            for id in &ids {
                if let Some(t) = self.data.find_track_mut(*id) {
                    t.gain_db = 0.0;
                    t.start_time = 0.0;
                    t.end_time = None;
                    t.fade_in = 0.0;
                    t.fade_out = 0.0;
                    t.eq = EqSettings::default();
                    t.loop_track = false;
                    t.repeat_count = 1;
                    t.set_auto_next_mode(AutoNextMode::Inherit);
                }
            }
            dirty = true;
        }
        if dirty {
            self.mark_dirty();
            self.controller
                .refresh_params(self.engine.as_ref(), &self.data);
        }
        ui.add_space(8.0);
        ui.label(
            RichText::new(tr("批量修改会应用到所有选中曲目，可用 Ctrl+Z 撤销。"))
                .size(11.0)
                .color(p.text_tertiary),
        );
        true
    }

    /// 演出锁定时的属性只读提示
    fn ui_locked_notice(&mut self, ui: &mut Ui, p: &Palette) {
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - 14.0).max(200.0));
                ui.add_space(6.0);
                ui.label(
                    RichText::new(tr("演出锁定中"))
                        .size(13.0)
                        .strong()
                        .color(p.warning),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "属性编辑已禁用；播放、下一首、音效触发与闪避仍可正常使用。点击顶栏「已锁定」按钮可解除锁定。",
                    )
                    .size(11.5)
                    .color(p.text_secondary),
                );
                if let Some(item) = self
                    .selected_item
                    .and_then(|id| self.data.find_track(id))
                    .cloned()
                {
                    ui.add_space(10.0);
                    let kind = if self.data.is_sfx(item.id) { "音效" } else { "音乐" };
                    ui.label(
                        RichText::new(format!("{}：{}", kind, item.title))
                            .size(12.0)
                            .color(p.text),
                    );
                    let range = if item.has_trim() {
                        format!(
                            "{} ‒ {}",
                            fmt_time(item.start_time),
                            fmt_time(item.effective_end().unwrap_or(item.start_time))
                        )
                    } else {
                        "完整".to_string()
                    };
                    ui.label(
                        RichText::new(format!(
                            "音量 {} · 区间 {}",
                            fmt_db(item.gain_db),
                            range
                        ))
                        .size(11.5)
                        .color(p.text_tertiary),
                    );
                }
            });
        });
    }

    pub fn ui_props_panel(&mut self, ui: &mut Ui) {
        let p = self.p;
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.label(RichText::new(tr("属性")).size(15.0).strong().color(p.text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(10.0);
                let collapsed_icon = match self.data.settings.props_dock {
                    PropsDock::Bottom => Icon::ChevronDown,
                    PropsDock::Right => Icon::ChevronRight,
                };
                if icon_button(ui, collapsed_icon, 22.0, &p, false, "折叠属性面板").clicked() {
                    self.data.settings.props_collapsed = true;
                    self.mark_dirty();
                }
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
        if self.selected_item.is_some() && self.selected_set.len() <= 1 {
            let mut tab = self.props_tab;
            props_tab_bar(ui, &p, &mut tab, 14.0);
            self.props_tab = tab;
        }
        if let Some(id) = self.selected_item {
            if let Some(path) = self.data.find_track(id).map(|t| t.path.clone()) {
                self.ensure_inline_wave(id, &path);
            }
        }
        if self.is_locked() {
            self.ui_locked_notice(ui, &p);
            return;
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

    /// 属性检查器折叠后的细条：右侧停靠为窄竖条，底部停靠为窄横条
    pub fn ui_props_collapsed(&mut self, ui: &mut Ui, vertical: bool) {
        let p = self.p;
        let mut expand = false;
        if vertical {
            ui.vertical_centered(|ui| {
                ui.add_space(10.0);
                if icon_button(ui, Icon::ChevronLeft, 24.0, &p, false, "展开属性面板").clicked() {
                    expand = true;
                }
                ui.add_space(6.0);
                ui.label(RichText::new(tr("属\n性")).size(11.0).color(p.text_tertiary));
            });
        } else {
            ui.add_space(6.0);
            ui.horizontal_centered(|ui| {
                if icon_button(ui, Icon::ChevronUp, 22.0, &p, false, "展开属性面板").clicked() {
                    expand = true;
                }
                ui.label(RichText::new(tr("属性（已折叠）")).size(12.0).color(p.text_tertiary));
            });
        }
        if expand {
            self.data.settings.props_collapsed = false;
            self.mark_dirty();
        }
    }

    fn ui_props_body(&mut self, ui: &mut Ui) {
        let p = self.p;
        // 多选批量编辑（M3）
        if self.ui_batch_props(ui, &p) {
            return;
        }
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
            let mut open_lyric = false;
            let mut jump_marker: Option<f64> = None;
            let mut jump_lyric: Option<f64> = None;
            let mut remove_marker_idx: Option<usize> = None;
            let tab = self.props_tab;

            // ===== 选项卡 0：属性（名称 / 音量 / 淡入淡出 / 循环 / 自动下一首） =====
            if tab == 0 {
            // 名称
            ui.label(RichText::new(tr("名称")).size(11.5).color(p.text_tertiary));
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
                    RichText::new(trf("艺术家 {}", &[&item.artist]))
                        .size(11.5)
                        .color(p.text_tertiary),
                );
            }
            if !item.album.is_empty() {
                ui.label(
                    RichText::new(trf("专辑 {}", &[&item.album]))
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
                    RichText::new(tr("范围 -24 ~ +12 dB，可直接输入"))
                        .size(11.0)
                        .color(p.text_tertiary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn_small(ui, &tr("归零"), &p).clicked() {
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
                    egui::Label::new(RichText::new(tr("起始")).size(12.0).color(p.text_secondary)),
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
            if toggle(ui, &mut has_end, &tr("在指定时间结束"), &p).changed() {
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
                        egui::Label::new(RichText::new(tr("结束")).size(12.0).color(p.text_secondary)),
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
                None => trf("从 {} 开始，到结尾", &[&fmt_time(item.start_time)]),
            };
            ui.label(RichText::new(clip_text).size(11.5).color(p.text_tertiary));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if item.has_trim() && btn_small(ui, &tr("重置区间"), &p).clicked() {
                    item.start_time = 0.0;
                    item.end_time = None;
                    dirty = true;
                    restart = true;
                }
            });
            ui.add_space(10.0);
            hline(ui, &p);
            ui.add_space(10.0);

            // ---------- 内嵌波形图 ----------
            if !is_sfx {
                let playhead = if self.controller.now.as_ref().map(|n| n.item_id) == Some(id) {
                    self.music_status.as_ref().map(|s| s.pos_sec)
                } else {
                    None
                };
                if let Some(wave) = self.inline_wave.as_ref() {
                    inline_waveform(
                        ui,
                        &p,
                        &mut item,
                        wave,
                        playhead,
                        130.0,
                        &mut dirty,
                        &mut restart,
                        &mut jump_marker,
                    );
                }
                if self
                    .inline_wave
                    .as_ref()
                    .map(|w| w.rx.is_some())
                    .unwrap_or(false)
                {
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                }
                ui.add_space(6.0);
            }

            // ---------- 标记 ----------
            if !is_sfx {
                section_title(ui, &p, "标记（快速跳转）");
                ui.horizontal(|ui| {
                    if btn_small(ui, &tr("＋ 添加标记"), &p)
                        .on_hover_text(&tr("正在播放本曲时添加到当前播放位置，否则添加到起始点"))
                        .clicked()
                    {
                        add_marker = true;
                    }
                    if btn_small(ui, &tr("精确选取…"), &p)
                        .on_hover_text(&tr("打开波形精确选取器，可同时调整区间与添加标记"))
                        .clicked()
                    {
                        open_wave = true;
                    }
                    if btn_small(ui, &tr("歌词…"), &p)
                        .on_hover_text(&tr("打开歌词编辑器，导入/导出歌词并逐字打点"))
                        .clicked()
                    {
                        open_lyric = true;
                    }
                    ui.label(
                        RichText::new(trf("{} 个标记 · {} 行歌词", &[&item.markers.len(), &item.lyrics.len()]))
                            .size(11.0)
                            .color(p.text_tertiary),
                    );
                });
                if item.markers.is_empty() {
                    ui.label(
                        RichText::new(tr("还没有标记；添加后点击左侧时间即可快速跳转"))
                            .size(11.0)
                            .color(p.text_tertiary),
                    );
                } else {
                    for (mi, m) in item.markers.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            if btn_small(ui, &format!("▶ {}", fmt_time(m.time)), &p)
                                .on_hover_text(&tr("点击跳转到该标记"))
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

                // 歌词列表（点击行跳转到行时间）
                section_title(ui, &p, "歌词（点击行跳转）");
                let lyric_current = self.controller.now.as_ref()
                    .filter(|n| n.item_id == id)
                    .and_then(|_| {
                        let pos = self.music_status.as_ref().map(|m| m.pos_sec).unwrap_or(0.0);
                        crate::app::lyrics::current_line(&item.lyrics, pos, item.lyrics_offset_ms)
                    });
                let lyric_pos = self.music_status.as_ref().map(|m| m.pos_sec).unwrap_or(0.0);
                if let Some(t) = ui_lyric_list(ui, &p, &item, lyric_current, lyric_pos) {
                    jump_lyric = Some(t);
                }
            }
            } // end tab 2 标记与选区

            // ---------- 淡入淡出 ----------
            if tab == 0 {
            section_title(ui, &p, "淡入 / 淡出");
            ui.horizontal(|ui| {
                ui.add_sized(
                    vec2(30.0, 18.0),
                    egui::Label::new(RichText::new(tr("淡入")).size(12.0).color(p.text_secondary)),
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
                    egui::Label::new(RichText::new(tr("淡出")).size(12.0).color(p.text_secondary)),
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
                if toggle(ui, &mut item.eq.enabled, &tr("启用"), &p).changed() {
                    dirty = true;
                }
                egui::ComboBox::from_id_salt("eq_preset")
                    .selected_text(RichText::new(tr("预设")).size(12.0))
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
                    if btn_small(ui, &tr("重置"), &p).clicked() {
                        item.eq.reset();
                        dirty = true;
                    }
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_sized(
                    vec2(30.0, 18.0),
                    egui::Label::new(RichText::new(tr("模式")).size(12.0).color(p.text_secondary)),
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
                    .on_hover_text(&tr("叠加：本曲均衡器与总均衡器共同作用；覆盖：本曲均衡器替代总均衡器"));
            });
            ui.horizontal(|ui| {
                ui.add_sized(
                    vec2(30.0, 18.0),
                    egui::Label::new(RichText::new(tr("前级")).size(12.0).color(p.text_secondary)),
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
            // 10 段均衡器：竖向推子（数值框在上、推子在中、频段标签在下）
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
                RichText::new(tr("拖动推子或输入数值微调各频段，范围 ±12 dB；可在上方选择预设"))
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
                    egui::Label::new(RichText::new(tr("重复")).size(12.0).color(p.text_secondary)),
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
                    RichText::new(tr("播完一遍后自动重播，播满次数后结束"))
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
            let cur_mode = item.auto_next_mode_effective();
            let mut mode = cur_mode;
            let (_, eff_now, src_now) = self.auto_next_badge(item.id);
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(("auto_next_mode_top", item.id))
                    .selected_text(RichText::new(cur_mode.label()).size(12.0))
                    .width(118.0)
                    .show_ui(ui, |ui| {
                        for m in AutoNextMode::ALL {
                            if ui
                                .selectable_label(cur_mode == m, m.label())
                                .on_hover_text(m.hint())
                                .clicked()
                            {
                                mode = m;
                            }
                        }
                    })
                    .response
                    .on_hover_text(tr("自动下一首三态：跟随上级 / 手动覆盖开 / 手动覆盖关"));
                let (eff, src) = match mode {
                    AutoNextMode::ManualOn => (true, "手动覆盖"),
                    AutoNextMode::ManualOff => (false, "手动覆盖"),
                    AutoNextMode::Inherit => (eff_now, src_now),
                };
                ui.label(
                    RichText::new(format!(
                        "{} · {}",
                        src,
                        if eff { "自动下一首" } else { "播完停止" }
                    ))
                    .size(11.0)
                    .color(if eff { p.success } else { p.text_tertiary }),
                )
                .on_hover_text(&tr("徽章：有效值来源（继承自组 / 继承自列表 / 手动覆盖）与生效结果"));
            });
            if mode != cur_mode {
                item.set_auto_next_mode(mode);
                dirty = true;
            }
            ui.label(
                RichText::new(tr("自动下一首：播完继续；自动下一组：组末进下一组；循环优先；重复次数播满后按此规则继续。"))
                    .size(10.5)
                    .color(p.text_tertiary),
            )
            .on_hover_text(&tr("自动下一首：本曲播完后是否进入下一首（组外曲目继承列表设置）；\n自动下一组：音乐组最后一首播完后是否进入下一组；\n循环：无限重播直到手动停止（优先级最高）；\n重复次数：连续播放 N 遍，播满后仍按自动下一首规则决定是否继续。"));
            ui.add_space(14.0);
            if !is_sfx {
                hline(ui, &p);
                ui.add_space(10.0);
                section_title(ui, &p, "按钮绑定");
                self.ui_binding_control(ui, &p, id, &mut item.hotkey, &mut dirty);
                ui.label(
                    RichText::new(tr("点击后按下按键绑定；Esc 取消、Backspace 清除。主键盘 1-9、Shift+数字与设置中的快捷键不可绑定。"))
                        .size(10.5)
                        .color(p.text_tertiary),
                );
                ui.add_space(14.0);
            }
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
                if btn(ui, &tr("重置属性"), &p).clicked() {
                    item.gain_db = 0.0;
                    item.start_time = 0.0;
                    item.end_time = None;
                    item.fade_in = 0.0;
                    item.fade_out = 0.0;
                    item.eq = EqSettings::default();
                    item.loop_track = false;
                    item.repeat_count = 1;
                    item.set_auto_next_mode(AutoNextMode::Inherit);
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
            if open_lyric {
                self.open_lyric_editor(id);
            }
            if add_marker {
                self.add_marker_at_playhead(id);
            }
            if let Some(t) = jump_marker {
                self.jump_to_marker(id, t);
            }
            if let Some(t) = jump_lyric {
                self.jump_to_lyric_line(id, t);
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
                ui.label(RichText::new(tr("音乐库曲目")).size(11.5).color(p.text_tertiary));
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
                    RichText::new(tr("加入播放队列后，可在队列中选中它并单独设置音量、起始段、淡入淡出与均衡器。"))
                        .size(11.5)
                        .color(p.text_tertiary),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if btn_primary(ui, &tr("立即播放"), &p).clicked() {
                        play_clicked = true;
                    }
                    if btn(ui, &tr("添加到队列"), &p).clicked() {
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
                            trf("节目：{}", &[&program.name]),
                            trf("播放列表：{} 首 · {}", &[&program.playlist.len(), &fmt_time(total)]),
                            trf("音效板：{} 个音效", &[&program.soundboard.len()]),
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
                    &tr("播放队列概览"),
                    vec![
                        trf("队列：{} 首 · {}", &[&self.data.player.queue.len(), &fmt_time(total)]),
                        trf("音乐库：{} 首", &[&self.data.player.library.len()]),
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
            RichText::new(tr("在列表中点击一首曲目，即可在这里单独设置："))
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
            RichText::new(tr("播放中修改属性会立即生效；修改起始段 / 结束点会在松开时从新起点重新播放。"))
                .size(11.0)
                .color(p.text_tertiary),
        );
    }

    /// 项目模式下方属性面板（横向多列布局）
    pub fn ui_props_bottom(&mut self, ui: &mut Ui, _width: f32, height: f32) {
        let p = self.p;
        let panel_top = ui.cursor().top();
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.label(RichText::new(tr("属性")).size(14.0).strong().color(p.text));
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
        if self.selected_item.is_some() && self.selected_set.len() <= 1 {
            let mut tab = self.props_tab;
            props_tab_bar(ui, &p, &mut tab, 12.0);
            self.props_tab = tab;
        }
        hline(ui, &p);
        ui.add_space(6.0);
        if self.is_locked() {
            self.ui_locked_notice(ui, &p);
            return;
        }

        // 多选批量编辑（M3）
        if self.selected_set.len() > 1 {
            // 用实际面板高度减去已排布的 header，避免 ScrollArea 超出 Frame 被裁剪
            let used = (ui.cursor().top() - panel_top).max(0.0);
            let scroll_h = (height - used - 2.0).max(40.0);
            egui::ScrollArea::vertical()
                .id_salt("props_batch_scroll")
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    scroll_pad_top(ui);
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() - 12.0).max(300.0));
                            self.ui_batch_props(ui, &p);
                        });
                    });
                });
            return;
        }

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
        let wave_path = item.path.clone();
        self.ensure_inline_wave(id, &wave_path);
        let is_sfx = self.data.is_sfx(id);
        let mut dirty = false;
        let mut restart = false;
        let mut play_clicked = false;
        let mut open_wave = false;
        let mut add_marker = false;
        let mut open_lyric = false;
        let mut jump_marker: Option<f64> = None;
        let mut jump_lyric: Option<f64> = None;
        let mut remove_marker_idx: Option<usize> = None;
        let tab = self.props_tab;

        // 用实际面板高度减去已排布的 header，避免 ScrollArea 超出 Frame 被裁剪
        let used = (ui.cursor().top() - panel_top).max(0.0);
        let scroll_h = (height - used - 2.0).max(40.0);
        egui::ScrollArea::both()
            .id_salt("props_bottom_scroll")
            .max_height(scroll_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                scroll_pad_top(ui);
                if !is_sfx && tab == 0 {
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(tr("按钮绑定"))
                                .size(11.5)
                                .strong()
                                .color(p.text_secondary),
                        );
                        self.ui_binding_control(ui, &p, id, &mut item.hotkey, &mut dirty);
                        ui.label(
                            RichText::new(tr("主键盘 1-9 / Shift+数字 / 设置快捷键不可用"))
                                .size(10.5)
                                .color(p.text_tertiary),
                        );
                    });
                    ui.add_space(4.0);
                    hline(ui, &p);
                    ui.add_space(4.0);
                }
                if is_sfx && tab == 0 {
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() - 12.0).max(300.0));
                            self.ui_cue_controls(ui, &p, &mut item, &mut dirty);
                            ui.add_space(2.0);
                        });
                    });
                    ui.add_space(4.0);
                    hline(ui, &p);
                    ui.add_space(4.0);
                }
                ui.horizontal_top(|ui| {
                    ui.add_space(10.0);
                    match tab {
                    0 => {
                    // 列1：名称与操作
                    ui.vertical(|ui| {
                        ui.set_width(124.0);
                        ui.label(RichText::new(tr("名称")).size(11.0).color(p.text_tertiary));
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
                        if btn_small(ui, &tr("重置属性"), &p).clicked() {
                            item.gain_db = 0.0;
                            item.start_time = 0.0;
                            item.end_time = None;
                            item.fade_in = 0.0;
                            item.fade_out = 0.0;
                            item.eq = EqSettings::default();
                            item.set_sfx_trigger(SfxTriggerMode::Toggle);
                            item.repeat_count = 1;
                            item.set_auto_next_mode(AutoNextMode::Inherit);
                            if is_sfx {
                                item.sfx_route = SfxRoute::Sfx;
                            }
                            dirty = true;
                            restart = true;
                        }
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(tr("自动下一首"))
                                .size(11.5)
                                .strong()
                                .color(p.text_secondary),
                        );
                        let cur_mode = item.auto_next_mode_effective();
                        let mut mode = cur_mode;
                        let (_, eff_now, src_now) = self.auto_next_badge(item.id);
                        egui::ComboBox::from_id_salt(("auto_next_mode_bottom", item.id))
                            .selected_text(RichText::new(cur_mode.label()).size(11.5))
                            .width(112.0)
                            .show_ui(ui, |ui| {
                                for m in AutoNextMode::ALL {
                                    if ui
                                        .selectable_label(cur_mode == m, m.label())
                                        .on_hover_text(m.hint())
                                        .clicked()
                                    {
                                        mode = m;
                                    }
                                }
                            })
                            .response
                            .on_hover_text(tr("自动下一首三态：跟随上级 / 手动覆盖开 / 手动覆盖关"));
                        if mode != cur_mode {
                            item.set_auto_next_mode(mode);
                            dirty = true;
                        }
                        let (eff, src) = match mode {
                            AutoNextMode::ManualOn => (true, "手动覆盖"),
                            AutoNextMode::ManualOff => (false, "手动覆盖"),
                            AutoNextMode::Inherit => (eff_now, src_now),
                        };
                        ui.label(
                            RichText::new(format!(
                                "{} · {}",
                                src,
                                if eff { "自动" } else { "停止" }
                            ))
                            .size(10.5)
                            .color(if eff { p.success } else { p.text_tertiary }),
                        )
                        .on_hover_text("徽章：有效值来源（继承自组 / 继承自列表 / 手动覆盖）与生效结果\n\
自动下一首：播完本曲是否继续；自动下一组：组末是否进下一组；循环优先；重复次数播满后按此规则继续");
                    });
                    vline_bottom(ui, &p, scroll_h - 6.0);
                    // 列2：音量 / 淡入淡出 / 重复 / 循环
                    ui.vertical(|ui| {
                        ui.set_width(160.0);
                        ui.label(RichText::new(tr("音量")).size(11.5).strong().color(p.text_secondary));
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
                            RichText::new(tr("淡入 / 淡出"))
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
                            ui.label(RichText::new(tr("重复")).size(11.5).color(p.text_secondary));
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
                            if toggle(ui, &mut item.loop_track, &tr("循环"), &p).changed() {
                                if is_sfx {
                                    // 音效板：旧「循环」开关与 cue 触发模式保持同步
                                    if item.loop_track {
                                        item.sfx_trigger = SfxTriggerMode::Loop;
                                    } else if item.sfx_trigger == SfxTriggerMode::Loop {
                                        item.sfx_trigger = SfxTriggerMode::Toggle;
                                    }
                                }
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
                            RichText::new(tr("起始段"))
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
                            ui.label(RichText::new(tr("起")).size(11.5).color(p.text_secondary));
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
                        if toggle(ui, &mut has_end, &tr("指定结束点"), &p).changed() {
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
                                ui.label(RichText::new(tr("止")).size(11.5).color(p.text_secondary));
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
                            if item.has_trim() && btn_small(ui, &tr("重置区间"), &p).clicked() {
                                item.start_time = 0.0;
                                item.end_time = None;
                                dirty = true;
                                restart = true;
                            }
                        });
                        });
                        vline_bottom(ui, &p, scroll_h - 6.0);
                        ui.vertical(|ui| {
                            let rw = (ui.available_width() - 4.0).max(300.0);
                            ui.set_width(rw);
                        if !is_sfx {
                            // 内嵌波形图：点击跳转，拖动「起」/「止」手柄调整选区
                            let playhead = if self.controller.now.as_ref().map(|n| n.item_id) == Some(id) {
                                self.music_status.as_ref().map(|s| s.pos_sec)
                            } else {
                                None
                            };
                            let wave_h = (scroll_h - 104.0).clamp(96.0, 180.0);
                            if let Some(wave) = self.inline_wave.as_ref() {
                                inline_waveform(
                                    ui,
                                    &p,
                                    &mut item,
                                    wave,
                                    playhead,
                                    wave_h,
                                    &mut dirty,
                                    &mut restart,
                                    &mut jump_marker,
                                );
                            }
                            if self
                                .inline_wave
                                .as_ref()
                                .map(|w| w.rx.is_some())
                                .unwrap_or(false)
                            {
                                ui.ctx().request_repaint_after(Duration::from_millis(100));
                            }
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(tr("标记（快速跳转，可重命名）"))
                                    .size(11.5)
                                    .strong()
                                    .color(p.text_secondary),
                            );
                            ui.horizontal(|ui| {
                                if btn_small(ui, &tr("＋ 添加标记"), &p)
                                    .on_hover_text(&tr("正在播放本曲时添加到当前播放位置，否则添加到起始点"))
                                    .clicked()
                                {
                                    add_marker = true;
                                }
                                if btn_small(ui, &tr("精确选取…"), &p)
                                    .on_hover_text(&tr("打开波形精确选取器，可同时调整区间与添加标记"))
                                    .clicked()
                                {
                                    open_wave = true;
                                }
                                if btn_small(ui, &tr("歌词…"), &p)
                                    .on_hover_text(&tr("打开歌词编辑器，导入/导出歌词并逐字打点"))
                                    .clicked()
                                {
                                    open_lyric = true;
                                }
                                ui.label(
                                    RichText::new(trf("{} 个标记 · {} 行歌词", &[&item.markers.len(), &item.lyrics.len()]))
                                        .size(11.0)
                                        .color(p.text_tertiary),
                                );
                            });
                            for (mi, m) in item.markers.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    if btn_small(ui, &format!("▶ {}", fmt_time(m.time)), &p)
                                        .on_hover_text(&tr("点击跳转到该标记"))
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
                                        .on_hover_text(&tr("标记名称（可重命名）"))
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
                            ui.add_space(8.0);
                            section_title(ui, &p, "歌词（点击行跳转）");
                            let lyric_current = self.controller.now.as_ref()
                                .filter(|n| n.item_id == id)
                                .and_then(|_| {
                                    let pos = self.music_status.as_ref().map(|m| m.pos_sec).unwrap_or(0.0);
                                    crate::app::lyrics::current_line(&item.lyrics, pos, item.lyrics_offset_ms)
                                });
                            let lyric_pos = self.music_status.as_ref().map(|m| m.pos_sec).unwrap_or(0.0);
                            if let Some(t) = ui_lyric_list(ui, &p, &item, lyric_current, lyric_pos) {
                                jump_lyric = Some(t);
                            }
                        }
                    });
                    });
                    }
                    _ => {
                    // 均衡器页：左侧控制项，右侧 10 段竖向推子（左右排列，避免竖向空间不足）
                    let eq_w = ui.available_width().max(320.0);
                    ui.vertical(|ui| {
                        ui.set_width(eq_w);
                        ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(228.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(tr("均衡器"))
                                    .size(11.5)
                                    .strong()
                                    .color(p.text_secondary),
                            );
                            if toggle(ui, &mut item.eq.enabled, &tr("启用"), &p).changed() {
                                dirty = true;
                            }
                            egui::ComboBox::from_id_salt("eq_preset_bottom")
                                .selected_text(RichText::new(tr("预设")).size(11.5))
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
                            if btn_small(ui, &tr("重置"), &p).clicked() {
                                item.eq.reset();
                                dirty = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr("模式")).size(11.5).color(p.text_secondary));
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
                                .on_hover_text(&tr("叠加：与总均衡器共同作用；覆盖：本曲均衡器替代总均衡器"));
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr("前级")).size(11.5).color(p.text_secondary));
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
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(tr("拖动推子微调各频段，范围 ±12 dB；可在上方选择预设"))
                                .size(11.0)
                                .color(p.text_tertiary),
                        );
                        });
                        ui.add_space(8.0);
                        vline_bottom(ui, &p, 136.0);
                        ui.add_space(8.0);
                        // 右列：10 段竖向推子
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                for i in 0..10 {
                                    ui.allocate_ui_with_layout(
                                        vec2(27.0, 150.0),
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
                        });
                    });
                    }
                    }
                });
                scroll_bottom_pad(ui);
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
        if open_lyric {
            self.open_lyric_editor(id);
        }
        if add_marker {
            self.add_marker_at_playhead(id);
        }
        if let Some(t) = jump_marker {
            self.jump_to_marker(id, t);
        }
        if let Some(t) = jump_lyric {
            self.jump_to_lyric_line(id, t);
        }
        if let Some(mi) = remove_marker_idx {
            self.remove_marker(id, mi);
        }
    }
}

/// 内嵌波形图：显示波形、起止选区、标记点与播放头；支持拖动「起」/「止」手柄与点击跳转
fn inline_waveform(
    ui: &mut Ui,
    p: &Palette,
    item: &mut TrackItem,
    wave: &InlineWave,
    playhead: Option<f64>,
    height: f32,
    dirty: &mut bool,
    restart: &mut bool,
    jump: &mut Option<f64>,
) {
    let width = ui.available_width().max(120.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(6), p.input_bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );
    let dur = item
        .duration
        .filter(|d| *d > 0.0)
        .or_else(|| {
            wave.waveform
                .as_ref()
                .map(|w| w.len() as f64 / BUCKETS_PER_SEC as f64)
        })
        .unwrap_or(0.0);
    if dur <= 0.0 {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "无法获取音频时长",
            FontId::proportional(11.5),
            p.text_tertiary,
        );
        return;
    }
    let plot = Rect::from_min_max(
        pos2(rect.left() + 6.0, rect.top() + 18.0),
        pos2(rect.right() - 6.0, rect.bottom() - 16.0),
    );
    let x_of = |t: f64| -> f32 { plot.left() + ((t / dur).clamp(0.0, 1.0) as f32) * plot.width() };
    let t_of =
        |x: f32| -> f64 { (((x - plot.left()) / plot.width()).clamp(0.0, 1.0) as f64) * dur };
    let end = item.end_time.unwrap_or(dur).clamp(0.0, dur);
    let start = item.start_time.clamp(0.0, (end - 0.02).max(0.0));
    let start_x = x_of(start);
    let end_x = x_of(end);
    let cy = plot.center().y;
    let half_h = (plot.height() / 2.0 - 2.0).max(6.0);

    // 选区外暗化
    let dim = Color32::from_black_alpha(if p.dark { 110 } else { 40 });
    if start_x > plot.left() {
        painter.rect_filled(
            Rect::from_min_max(plot.left_top(), pos2(start_x, plot.bottom())),
            0,
            dim,
        );
    }
    if end_x < plot.right() {
        painter.rect_filled(
            Rect::from_min_max(pos2(end_x, plot.top()), plot.right_bottom()),
            0,
            dim,
        );
    }
    painter.line_segment(
        [pos2(plot.left(), cy), pos2(plot.right(), cy)],
        Stroke::new(1.0_f32, p.divider),
    );

    // 波形
    if let Some(wv) = &wave.waveform {
        let n = wv.len();
        if n > 0 {
            let mut x = 0.0f32;
            while x < plot.width() {
                let t0 = (x / plot.width()) as f64 * dur;
                let t1 = ((x + 1.0) / plot.width()) as f64 * dur;
                let b0 = ((t0 * BUCKETS_PER_SEC as f64) as usize).min(n - 1);
                let b1 = (((t1 * BUCKETS_PER_SEC as f64).ceil() as usize).max(b0 + 1)).min(n);
                let mut lo = 0.0f32;
                let mut hi = 0.0f32;
                for b in b0..b1 {
                    lo = lo.min(wv[b].0);
                    hi = hi.max(wv[b].1);
                }
                let xa = plot.left() + x;
                let in_region = xa >= start_x && xa <= end_x;
                let color = if in_region { p.accent } else { p.text_tertiary };
                painter.line_segment(
                    [pos2(xa, cy - hi * half_h), pos2(xa, cy - lo * half_h)],
                    Stroke::new(1.0_f32, color),
                );
                x += 1.0;
            }
        }
    } else if let Some(err) = &wave.error {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            format!("波形生成失败：{err}"),
            FontId::proportional(11.0),
            p.danger,
        );
    } else {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "正在生成波形…",
            FontId::proportional(11.0),
            p.text_tertiary,
        );
    }

    // 时间刻度（起点 / 中点 / 终点）
    for (t, align) in [
        (0.0, Align2::LEFT_BOTTOM),
        (dur / 2.0, Align2::CENTER_BOTTOM),
        (dur, Align2::RIGHT_BOTTOM),
    ] {
        let tx = x_of(t);
        painter.line_segment(
            [pos2(tx, plot.bottom()), pos2(tx, plot.bottom() + 3.0)],
            Stroke::new(1.0_f32, p.border),
        );
        painter.text(
            pos2(tx, rect.bottom() - 3.0),
            align,
            fmt_time(t),
            FontId::proportional(9.0),
            p.text_tertiary,
        );
    }

    // 标记点（hover 放大并高亮）
    let hover_marker: Option<usize> = resp.hover_pos().and_then(|hp| {
        if !plot.expand2(vec2(0.0, 6.0)).contains(hp) {
            return None;
        }
        item.markers
            .iter()
            .enumerate()
            .filter(|(_, m)| (x_of(m.time) - hp.x).abs() <= 6.0)
            .min_by(|a, b| {
                (x_of(a.1.time) - hp.x)
                    .abs()
                    .partial_cmp(&(x_of(b.1.time) - hp.x).abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(i, _)| i)
    });
    for (i, m) in item.markers.iter().enumerate() {
        let mx = x_of(m.time);
        let hov = hover_marker == Some(i);
        painter.line_segment(
            [pos2(mx, plot.top()), pos2(mx, plot.bottom())],
            Stroke::new(if hov { 1.8_f32 } else { 1.2_f32 }, p.warning),
        );
        painter.circle_filled(
            pos2(mx, plot.top() + 2.0),
            if hov { 4.0 } else { 3.0 },
            p.warning,
        );
        let label = if m.name.trim().is_empty() {
            fmt_time(m.time)
        } else {
            m.name.trim().to_string()
        };
        let lx = (mx + 4.0).min(rect.right() - 60.0);
        let lp = painter.with_clip_rect(Rect::from_min_max(
            pos2(lx, rect.top() + 2.0),
            pos2((lx + 70.0).min(rect.right() - 4.0), rect.top() + 16.0),
        ));
        let lg = lp.layout_no_wrap(label, FontId::proportional(9.5), p.warning);
        lp.galley(pos2(lx, rect.top() + 3.0), lg, p.warning);
    }

    // 起 / 止手柄
    let draw_handle = |x: f32, color: Color32, label: &str| {
        painter.line_segment(
            [pos2(x, plot.top()), pos2(x, plot.bottom())],
            Stroke::new(1.6_f32, color),
        );
        let hx = x.clamp(plot.left() + 10.0, plot.right() - 10.0);
        let hr = Rect::from_center_size(pos2(hx, plot.top() - 2.0), vec2(18.0, 12.0));
        painter.rect_filled(hr, CornerRadius::same(3), color);
        painter.text(
            hr.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(9.0),
            p.accent_text,
        );
    };
    draw_handle(start_x, p.success, "起");
    draw_handle(end_x, p.danger, "止");

    // 播放头
    if let Some(ph) = playhead.filter(|t| *t >= 0.0 && *t <= dur) {
        let px = x_of(ph);
        painter.line_segment(
            [pos2(px, plot.top()), pos2(px, plot.bottom())],
            Stroke::new(1.5_f32, p.text),
        );
        painter.add(egui::Shape::convex_polygon(
            vec![
                pos2(px - 4.0, plot.bottom() - 6.0),
                pos2(px + 4.0, plot.bottom() - 6.0),
                pos2(px, plot.bottom()),
            ],
            p.text,
            Stroke::NONE,
        ));
    }

    // 悬停时间提示（右上角）
    if let Some(hp) = resp.hover_pos() {
        if rect.contains(hp) {
            painter.text(
                pos2(rect.right() - 6.0, rect.top() + 2.0),
                Align2::RIGHT_TOP,
                fmt_time(t_of(hp.x)),
                FontId::proportional(9.5),
                p.text_secondary,
            );
        }
    }

    // 交互：拖动起/止手柄
    let drag_id = ui.id().with("inline_wave_drag");
    if resp.drag_started() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let which = if (pos.x - start_x).abs() <= 7.0 && pos.x <= end_x + 2.0 {
                1u8
            } else if (pos.x - end_x).abs() <= 7.0 {
                2u8
            } else {
                0u8
            };
            ui.data_mut(|d| d.insert_temp(drag_id, which));
        }
    }
    let drag_which = ui.data(|d| d.get_temp::<u8>(drag_id)).unwrap_or(0);
    if resp.dragged() && drag_which != 0 {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((t_of(pos.x) * 100.0).round() / 100.0).clamp(0.0, dur);
            if drag_which == 1 {
                let max_start = (end - 0.05).max(0.0);
                let ns = t.min(max_start);
                if (ns - item.start_time).abs() > 1e-4 {
                    item.start_time = ns;
                    *dirty = true;
                }
            } else {
                let min_end = (start + 0.05).min(dur);
                let ne = t.max(min_end);
                if (ne - end).abs() > 1e-4 {
                    item.end_time = Some(ne);
                    *dirty = true;
                }
            }
        }
    }
    if resp.drag_stopped() && drag_which != 0 {
        ui.data_mut(|d| d.remove::<u8>(drag_id));
        if *dirty {
            *restart = true;
        }
    }
    if resp.clicked() {
        if let Some(mi) = hover_marker {
            *jump = Some(item.markers[mi].time);
        } else if let Some(pos) = resp.interact_pointer_pos() {
            *jump = Some(t_of(pos.x));
        }
    }
    let tip = if let Some(mi) = hover_marker {
        let m = &item.markers[mi];
        let label = if m.name.trim().is_empty() {
            "未命名标记"
        } else {
            m.name.trim()
        };
        trf("{} · {}（点击跳转）", &[&label, &fmt_time(m.time)])
    } else {
        "点击波形跳转；拖动「起」/「止」手柄调整选区".to_string()
    };
    let _ = resp.on_hover_text(tip);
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
