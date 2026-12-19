//! 精确区段选取器：波形图 + 起点/终点两个可拖动选择器 + 播放指示器

use crate::app::hotkeys;
use crate::app::widgets::*;
use crate::app::{MusicListApp, ToastKind};
use crate::audio::waveform::{cached_waveform, waveform_or_compute, Waveform, BUCKETS_PER_SEC};
use crate::model::TrackMarker;
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Layout, Rect, RichText, Sense,
    Stroke, StrokeKind,
};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WaveDrag {
    Start,
    End,
    Playhead,
}

pub struct WaveEditor {
    pub item_id: u64,
    pub title: String,
    pub duration: f64,
    pub start: f64,
    pub end: f64,
    pub waveform: Option<Arc<Waveform>>,
    pub rx: Option<Receiver<Result<Arc<Waveform>, String>>>,
    pub error: Option<String>,
    pub dragging: Option<WaveDrag>,
    pub markers: Vec<TrackMarker>,
    /// 当前波形视图范围（秒），支持 Ctrl+滚轮缩放与滚轮平移
    pub view_start: f64,
    pub view_end: f64,
}

fn fmt_precise(sec: f64) -> String {
    let s = sec.max(0.0);
    let m = (s / 60.0).floor() as u64;
    let rem = s - m as f64 * 60.0;
    format!("{m}:{rem:05.2}")
}

fn nice_step(dur: f64) -> f64 {
    let target = dur / 10.0;
    let steps = [
        0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0,
    ];
    for s in steps {
        if s >= target {
            return s;
        }
    }
    600.0
}

impl MusicListApp {
    /// 打开精确区段选取器（若该曲目未在播放则自动开始播放以便试听）
    pub fn open_wave_editor(&mut self, item_id: u64) {
        let Some(item) = self.data.find_track(item_id).cloned() else {
            return;
        };
        let duration = item
            .duration
            .or_else(|| {
                crate::audio::decode::probe_meta(&item.path)
                    .ok()
                    .and_then(|m| m.duration)
            })
            .unwrap_or(0.0);
        if duration <= 0.0 {
            self.show_toast(ToastKind::Info, "无法获取该音频的时长");
            return;
        }
        let end = item.end_time.unwrap_or(duration).min(duration);
        let start = item.start_time.max(0.0).min((end - 0.05).max(0.0));
        // 命中缓存（含刚在内嵌面板算好的同一曲目）时立即显示，无需再等解码
        let path: PathBuf = item.path.clone();
        let (waveform, rx) = match cached_waveform(&path, BUCKETS_PER_SEC) {
            Some(w) => (Some(w), None),
            None => {
                let (tx, rx) = channel();
                let path = path.clone();
                std::thread::spawn(move || {
                    let res = waveform_or_compute(&path, BUCKETS_PER_SEC);
                    let _ = tx.send(res);
                });
                (None, Some(rx))
            }
        };
        self.wave_editor = Some(WaveEditor {
            item_id,
            title: item.title.clone(),
            duration,
            start,
            end,
            waveform,
            rx,
            error: None,
            dragging: None,
            markers: item.markers.clone(),
            view_start: 0.0,
            view_end: duration,
        });
        let playing_this =
            self.controller.now.as_ref().map(|n| n.item_id) == Some(item_id) && self.music_status.is_some();
        if !playing_this {
            self.play_track_by_id(item_id);
        }
        self.select_single(item_id);
    }

    /// 波形窗口快捷键：空格播放/暂停、[ 起点到播放头、] 终点到播放头、Enter 应用、Esc 取消
    pub fn handle_wave_editor_keys(&mut self, ctx: &egui::Context) {
        if self.wave_editor.is_none() {
            return;
        }
        if self.dialog.is_some()
            || self.confirm.is_some()
            || self.new_project.is_some()
            || self.open_project.is_some()
            || self.recording.is_some()
            || self.show_settings
            || !self.data.settings.onboarded
        {
            return;
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        let hk = self.data.settings.hotkeys.clone();
        if hotkeys::is_pressed(ctx, &hk.play_pause) {
            self.play_or_pause();
        }
        if hotkeys::is_pressed(ctx, &hk.region_start_to_playhead) {
            self.wave_region_to_playhead(true);
        }
        if hotkeys::is_pressed(ctx, &hk.region_end_to_playhead) {
            self.wave_region_to_playhead(false);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.apply_wave_editor();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.wave_editor = None;
        }
    }

    fn wave_playhead(&self) -> Option<f64> {
        let ed = self.wave_editor.as_ref()?;
        let status = self.music_status.as_ref()?;
        let playing_this = self.controller.now.as_ref().map(|n| n.item_id) == Some(ed.item_id);
        if playing_this {
            Some(status.pos_sec.clamp(0.0, ed.duration))
        } else {
            None
        }
    }

    fn wave_region_to_playhead(&mut self, is_start: bool) {
        let Some(ph) = self.wave_playhead() else {
            self.show_toast(ToastKind::Info, "当前曲目未在播放，无法获取播放指示器位置");
            return;
        };
        if let Some(ed) = &mut self.wave_editor {
            if is_start {
                ed.start = ph.clamp(0.0, (ed.end - 0.05).max(0.0));
            } else {
                ed.end = ph.clamp(ed.start + 0.05, ed.duration);
            }
        }
    }

    fn apply_wave_editor(&mut self) {
        let Some(ed) = self.wave_editor.take() else {
            return;
        };
        let item_id = ed.item_id;
        let start = ed.start.max(0.0);
        let end = ed.end.min(ed.duration);
        let end_opt = if end >= ed.duration - 0.02 {
            None
        } else {
            Some(end)
        };
        if let Some(item) = self.data.find_track_mut(item_id) {
            item.start_time = (start * 1000.0).round() / 1000.0;
            item.end_time = end_opt.map(|e| (e * 1000.0).round() / 1000.0);
            // 选取器内添加的标记随选区一起应用
            item.markers = ed.markers.clone();
        }
        self.mark_dirty();
        let item = self.data.find_track(item_id).cloned();
        if let Some(item) = item {
            self.controller
                .on_item_edited(self.engine.as_ref(), &self.data, &item, true);
        }
    }

    pub fn ui_wave_editor(&mut self, ctx: &egui::Context) {
        let p = self.p;
        // 轮询波形结果
        if let Some(ed) = &mut self.wave_editor {
            if let Some(rx) = &ed.rx {
                match rx.try_recv() {
                    Ok(Ok(w)) => {
                        ed.waveform = Some(w);
                        ed.rx = None;
                    }
                    Ok(Err(e)) => {
                        ed.error = Some(e);
                        ed.rx = None;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        ed.rx = None;
                    }
                }
            }
        }
        let playhead = self.wave_playhead();
        let playing = self.controller.now.is_some()
            && self.music_status.is_some()
            && !self.controller.paused;
        let Some(ed) = &mut self.wave_editor else {
            return;
        };
        let mut close = false;
        let mut apply = false;
        let mut toggle_play = false;
        let mut move_start = false;
        let mut move_end = false;
        let mut reset_region = false;
        let mut add_marker = false;
        let mut seek_to: Option<f64> = None;

        egui::Window::new("精确区段选取器")
            .collapsible(false)
            .resizable(true)
            .default_size([940.0, 420.0])
            .min_width(560.0)
            .min_height(320.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let avail = ui.available_size();
                let canvas_w = if avail.x > 100.0 { avail.x } else { 900.0 };
                // 预留标题行、按钮行与提示文字的高度，避免内容把窗口不断撑大
                let canvas_h = (avail.y - 130.0).clamp(180.0, 1600.0);
                ui.set_min_width(canvas_w.min(520.0));
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&ed.title).size(14.0).strong().color(p.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("选区 {}", fmt_precise(ed.end - ed.start)))
                                .size(12.0)
                                .color(p.text_secondary)
                                .monospace(),
                        );
                        let mut end_v = ed.end;
                        if drag_f64(ui, &mut end_v, 0.0..=ed.duration, 0.1, " s", 2, 68.0)
                            .on_hover_text("结束时间（可直接输入秒数）")
                            .changed()
                        {
                            ed.end = end_v.clamp(ed.start + 0.05, ed.duration);
                        }
                        ui.label(RichText::new("止").size(11.5).color(p.text_secondary));
                        let mut start_v = ed.start;
                        if drag_f64(ui, &mut start_v, 0.0..=ed.duration, 0.1, " s", 2, 68.0)
                            .on_hover_text("起始时间（可直接输入秒数）")
                            .changed()
                        {
                            ed.start = start_v.clamp(0.0, (ed.end - 0.05).max(0.0));
                        }
                        ui.label(RichText::new("起").size(11.5).color(p.text_secondary));
                    });
                });
                ui.add_space(6.0);

                // 波形画布（随窗口尺寸自适应）
                let (rect, resp) =
                    ui.allocate_exact_size(vec2(canvas_w, canvas_h), Sense::click_and_drag());
                let painter = ui.painter();
                painter.rect_filled(rect, CornerRadius::same(8), p.input_bg);
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(8),
                    Stroke::new(1.0_f32, p.border),
                    StrokeKind::Inside,
                );
                let dur = ed.duration.max(0.001);
                // Ctrl+滚轮缩放视图范围（以鼠标位置为锚点），普通滚轮 / 横向滚轮平移
                if ui.rect_contains_pointer(rect) {
                    let (scroll_x, scroll_y, ctrl, pointer) = ui.input(|i| {
                        (
                            i.raw_scroll_delta.x,
                            i.raw_scroll_delta.y,
                            i.modifiers.ctrl || i.modifiers.command,
                            i.pointer.latest_pos(),
                        )
                    });
                    if scroll_y.abs() > 0.01 || scroll_x.abs() > 0.01 {
                        let old_start = ed.view_start.clamp(0.0, (dur - 0.05).max(0.0));
                        let old_end = ed.view_end.clamp(old_start + 0.05, dur);
                        let old_range = (old_end - old_start).max(0.001);
                        if ctrl {
                            if let Some(pos) = pointer {
                                let rel_x = ((pos.x - rect.left()) / rect.width())
                                    .clamp(0.0, 1.0) as f64;
                                let anchor = old_start + rel_x * old_range;
                                let factor = if scroll_y > 0.0 { 0.8 } else { 1.25 };
                                let new_range = (old_range * factor).clamp(0.2, dur);
                                let mut ns = anchor - rel_x * new_range;
                                if ns < 0.0 {
                                    ns = 0.0;
                                }
                                let max_ns = (dur - new_range).max(0.0);
                                if ns > max_ns {
                                    ns = max_ns;
                                }
                                ed.view_start = ns;
                                ed.view_end = (ns + new_range).min(dur);
                            }
                        } else {
                            let delta = if scroll_x.abs() > 0.01 {
                                scroll_x
                            } else {
                                -scroll_y
                            };
                            let pan = delta as f64 * old_range / 400.0;
                            let ns = (old_start + pan).clamp(0.0, (dur - old_range).max(0.0));
                            ed.view_start = ns;
                            ed.view_end = (ns + old_range).min(dur);
                        }
                    }
                }
                let view_start = ed.view_start.clamp(0.0, (dur - 0.05).max(0.0));
                let view_end = ed.view_end.clamp(view_start + 0.05, dur);
                ed.view_start = view_start;
                ed.view_end = view_end;
                let view_range = (view_end - view_start).max(0.001);
                let x_of = |t: f64| -> f32 {
                    rect.left()
                        + ((t - view_start) / view_range).clamp(0.0, 1.0) as f32 * rect.width()
                };
                let t_of = |x: f32| -> f64 {
                    view_start
                        + (((x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64) * view_range
                };

                // 交互：拖动选择器 / 点击移动播放头
                let start_visible = ed.start >= view_start - 1e-6 && ed.start <= view_end + 1e-6;
                let end_visible = ed.end >= view_start - 1e-6 && ed.end <= view_end + 1e-6;
                let start_x_drag = if start_visible { x_of(ed.start) } else { -1.0e9 };
                let end_x_drag = if end_visible { x_of(ed.end) } else { -1.0e9 };
                if resp.drag_started() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        let near = 9.0;
                        let ds = (pos.x - start_x_drag).abs();
                        let de = (pos.x - end_x_drag).abs();
                        ed.dragging = if ds <= near && ds <= de {
                            Some(WaveDrag::Start)
                        } else if de <= near {
                            Some(WaveDrag::End)
                        } else {
                            Some(WaveDrag::Playhead)
                        };
                    }
                }
                if resp.is_pointer_button_down_on() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        let t = t_of(pos.x);
                        match ed.dragging {
                            Some(WaveDrag::Start) => {
                                ed.start = t.clamp(0.0, (ed.end - 0.05).max(0.0));
                            }
                            Some(WaveDrag::End) => {
                                ed.end = t.clamp(ed.start + 0.05, dur);
                            }
                            Some(WaveDrag::Playhead) => {
                                seek_to = Some(t);
                            }
                            None => {}
                        }
                    }
                }
                if resp.drag_stopped() || !resp.is_pointer_button_down_on() {
                    ed.dragging = None;
                }
                if resp.clicked() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        seek_to = Some(t_of(pos.x));
                    }
                }

                let start_x = x_of(ed.start);
                let end_x = x_of(ed.end);

                // 选区外变暗（仅对当前视图范围内可见的部分）
                let dim = Color32::from_black_alpha(if p.dark { 70 } else { 26 });
                if ed.start > view_start && start_x > rect.left() + 0.5 {
                    painter.rect_filled(
                        Rect::from_min_max(rect.min, pos2(start_x, rect.bottom())),
                        0,
                        dim,
                    );
                }
                if ed.end < view_end && end_x < rect.right() - 0.5 {
                    painter.rect_filled(
                        Rect::from_min_max(pos2(end_x, rect.top()), rect.max),
                        0,
                        dim,
                    );
                }

                // 波形
                let half_h = rect.height() / 2.0 - 14.0;
                let cy = rect.center().y;
                painter.line_segment(
                    [pos2(rect.left() + 2.0, cy), pos2(rect.right() - 2.0, cy)],
                    Stroke::new(1.0_f32, p.divider),
                );
                if let Some(wave) = &ed.waveform {
                    let n = wave.len();
                    if n > 0 {
                        let mut x = 0.0f32;
                        while x < rect.width() {
                            let t0 = view_start + (x / rect.width()) as f64 * view_range;
                            let t1 = view_start + ((x + 1.0) / rect.width()) as f64 * view_range;
                            let b0 = ((t0 * BUCKETS_PER_SEC as f64) as usize).min(n - 1);
                            let b1 = (((t1 * BUCKETS_PER_SEC as f64).ceil() as usize).max(b0 + 1)).min(n);
                            let mut lo = 0.0f32;
                            let mut hi = 0.0f32;
                            for b in b0..b1 {
                                lo = lo.min(wave[b].0);
                                hi = hi.max(wave[b].1);
                            }
                            let xa = rect.left() + x;
                            let in_region = xa >= start_x && xa <= end_x;
                            let color = if in_region { p.accent } else { p.text_tertiary };
                            painter.line_segment(
                                [pos2(xa, cy - hi * half_h), pos2(xa, cy - lo * half_h)],
                                Stroke::new(1.0_f32, color),
                            );
                            x += 1.0;
                        }
                    }
                } else if let Some(err) = &ed.error {
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        format!("波形生成失败：{err}"),
                        FontId::proportional(13.0),
                        p.danger,
                    );
                } else {
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "正在生成波形…",
                        FontId::proportional(13.0),
                        p.text_tertiary,
                    );
                }

                // 时间刻度（按当前视图范围计算）
                let step = nice_step(view_range);
                let mut t = (view_start / step).floor() * step;
                while t <= view_end + 1e-9 {
                    if t >= view_start - 1e-9 {
                        let x = x_of(t);
                        painter.line_segment(
                            [pos2(x, rect.bottom() - 6.0), pos2(x, rect.bottom())],
                            Stroke::new(1.0_f32, p.border),
                        );
                        painter.text(
                            pos2(x + 3.0, rect.bottom() - 4.0),
                            Align2::LEFT_BOTTOM,
                            if t < 60.0 { format!("{t:.1}s") } else { fmt_time(t) },
                            FontId::proportional(9.5),
                            p.text_tertiary,
                        );
                    }
                    t += step;
                }

                // 起点 / 终点选择器
                let draw_selector = |x: f32, color: Color32, label: &str, painter: &egui::Painter| {
                    painter.line_segment(
                        [pos2(x, rect.top() + 4.0), pos2(x, rect.bottom() - 4.0)],
                        Stroke::new(2.0_f32, color),
                    );
                    // 顶部手柄
                    let handle = Rect::from_center_size(pos2(x, rect.top() + 12.0), vec2(26.0, 16.0));
                    painter.rect_filled(handle, CornerRadius::same(4), color);
                    painter.text(
                        handle.center(),
                        Align2::CENTER_CENTER,
                        label,
                        FontId::proportional(10.5),
                        p.accent_text,
                    );
                    let tri = [
                        pos2(x - 6.0, rect.top() + 20.0),
                        pos2(x + 6.0, rect.top() + 20.0),
                        pos2(x, rect.top() + 28.0),
                    ];
                    painter.add(egui::Shape::convex_polygon(
                        tri.to_vec(),
                        color,
                        Stroke::NONE,
                    ));
                };
                if start_visible {
                    draw_selector(start_x, p.success, "起", painter);
                }
                if end_visible {
                    draw_selector(end_x, p.danger, "止", painter);
                }

                // 音乐标记（快速跳转点）
                for m in &ed.markers {
                    if m.time < view_start || m.time > view_end {
                        continue;
                    }
                    let mx = x_of(m.time);
                    painter.line_segment(
                        [pos2(mx, rect.top() + 30.0), pos2(mx, rect.bottom() - 8.0)],
                        Stroke::new(1.2_f32, p.warning),
                    );
                    painter.circle_filled(pos2(mx, rect.top() + 32.0), 3.5, p.warning);
                    let label = if m.name.is_empty() {
                        fmt_precise(m.time)
                    } else {
                        m.name.clone()
                    };
                    let label_clip = Rect::from_min_max(
                        pos2(mx + 4.0, rect.top() + 26.0),
                        pos2((mx + 84.0).min(rect.right() - 4.0), rect.top() + 42.0),
                    );
                    let lp = painter.with_clip_rect(label_clip);
                    let lg = lp.layout_no_wrap(label, FontId::proportional(9.5), p.warning);
                    lp.galley(pos2(mx + 4.0, rect.top() + 27.0), lg, p.warning);
                }

                // 播放指示器
                if let Some(ph) = playhead.filter(|p| *p >= view_start && *p <= view_end) {
                    let px = x_of(ph);
                    painter.line_segment(
                        [pos2(px, rect.top() + 4.0), pos2(px, rect.bottom() - 4.0)],
                        Stroke::new(1.5_f32, p.text),
                    );
                    let tri = [
                        pos2(px - 5.0, rect.top() + 4.0),
                        pos2(px + 5.0, rect.top() + 4.0),
                        pos2(px, rect.top() + 11.0),
                    ];
                    painter.add(egui::Shape::convex_polygon(
                        tri.to_vec(),
                        p.text,
                        Stroke::NONE,
                    ));
                }
                let _ = resp.hover_pos();

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if btn_primary(ui, if playing { "暂停" } else { "播放" }, &p).clicked() {
                        toggle_play = true;
                    }
                    if btn(ui, "起点 → 播放头  [", &p).clicked() {
                        move_start = true;
                    }
                    if btn(ui, "终点 → 播放头  ]", &p).clicked() {
                        move_end = true;
                    }
                    if btn(ui, "重置选区", &p).clicked() {
                        reset_region = true;
                    }
                    if btn(ui, "＋ 添加标记", &p)
                        .on_hover_text("在播放指示器位置添加标记（未在播放时加到选区起点）")
                        .clicked()
                    {
                        add_marker = true;
                    }
                    if btn(ui, "适应窗口", &p)
                        .on_hover_text("恢复完整波形视图（Ctrl+滚轮可缩放范围，滚轮可平移）")
                        .clicked()
                    {
                        ed.view_start = 0.0;
                        ed.view_end = dur;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if btn_primary(ui, "应用选区", &p).clicked() {
                            apply = true;
                        }
                        if btn(ui, "取消", &p).clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Ctrl+滚轮缩放范围，滚轮平移；拖动绿色「起」/ 红色「止」选择器，或点击波形移动播放指示器；快捷键：[ 起点到播放头，] 终点到播放头，空格 播放/暂停，Enter 应用，Esc 取消")
                        .size(11.0)
                        .color(p.text_tertiary),
                );
            });

        if let Some(t) = seek_to {
            self.controller.seek(self.engine.as_ref(), t);
        }
        if toggle_play {
            self.play_or_pause();
        }
        if move_start {
            self.wave_region_to_playhead(true);
        }
        if move_end {
            self.wave_region_to_playhead(false);
        }
        if reset_region {
            if let Some(ed) = &mut self.wave_editor {
                ed.start = 0.0;
                ed.end = ed.duration;
            }
        }
        if add_marker {
            if let Some(ed) = &mut self.wave_editor {
                let time = playhead
                    .unwrap_or(ed.start)
                    .clamp(0.0, ed.duration)
                    .max(0.0);
                let time = (time * 1000.0).round() / 1000.0;
                if ed.markers.iter().any(|m| (m.time - time).abs() < 0.02) {
                    self.show_toast(ToastKind::Info, "该位置已有标记");
                } else {
                    let n = ed.markers.len() + 1;
                    ed.markers.push(TrackMarker {
                        time,
                        name: format!("标记 {n}"),
                    });
                    ed.markers.sort_by(|a, b| {
                        a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal)
                    });
                    self.show_toast(ToastKind::Success, format!("已在 {} 添加标记（点「应用选区」保存）", fmt_precise(time)));
                }
            }
        }
        if apply {
            self.apply_wave_editor();
        } else if close {
            self.wave_editor = None;
        }
    }
}
