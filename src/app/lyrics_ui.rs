//! 歌词编辑器与歌词条 UI（P3-M9）
//!
//! - `LyricEditorState`：独立歌词编辑窗口的会话状态（编辑哪首曲目、当前行/字、校验提示）。
//! - 绘制方法由 App 调用，回调式拿播放位置与执行打点，避免持有 App 借用。

use crate::app::i18n::trf;
use crate::app::lyrics;
use crate::app::widgets::{btn, btn_primary, btn_small, fmt_time, hline};
use crate::app::theme::Palette;
use crate::app::i18n::tr;
use crate::model::LyricLine;
use egui::{Align, Align2, Color32, CornerRadius, FontId, Layout, RichText, Ui};

/// 编辑器阶段（酷狗式：先编写歌词，再打节奏）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LyricPhase {
    /// ① 编写歌词：整首歌词文本编辑，不涉及打点
    Write,
    /// ② 打节奏：歌词只读，逐字敲空格打点
    Rhythm,
}

/// 歌词编辑器会话状态
#[derive(Clone, Debug)]
pub struct LyricEditorState {
    /// 正在编辑的曲目 id
    pub track_id: u64,
    /// 曲目标题（打开时快照）
    pub title: String,
    /// 当前阶段
    pub phase: LyricPhase,
    /// 编写阶段的整首歌词文本（每行一句）
    pub text_all: String,
    /// 编辑中的歌词行（打节奏阶段使用）
    pub lines: Vec<LyricLine>,
    /// 当前选中行
    pub selected: usize,
    /// 当前打点字符指针（行内索引）
    pub char_cursor: usize,
    /// 是否正在按住键打点（当前字正在唱）
    pub stamping: bool,
    /// 多行文本编辑缓冲（与 lines 同步；每行一个字符串）
    pub text_buf: Vec<String>,
    /// 上次校验错误（阻断保存）
    pub validation: Vec<String>,
    /// 未打点行提示（不阻断保存）
    pub unpainted: Vec<usize>,
    /// 曲目时长（校验行时间上限用）
    pub duration: Option<f64>,
    /// 来源路径（导入时记录）
    pub source_path: String,
}

impl LyricEditorState {
    pub fn new(track_id: u64, title: String, lines: Vec<LyricLine>, source_path: String) -> Self {
        let text_buf = lines.iter().map(|l| l.text.clone()).collect();
        let text_all = lines.iter().map(|l| l.text.clone()).collect::<Vec<_>>().join("\n");
        Self {
            track_id,
            title,
            phase: LyricPhase::Write,
            text_all,
            lines,
            selected: 0,
            char_cursor: 0,
            stamping: false,
            text_buf,
            validation: Vec::new(),
            unpainted: Vec::new(),
            duration: None,
            source_path,
        }
    }

    /// 一次性设置歌词（导入/自动查找时调用，同步两阶段数据）
    pub fn set_lines(&mut self, lines: Vec<LyricLine>) {
        self.text_all = lines.iter().map(|l| l.text.clone()).collect::<Vec<_>>().join("\n");
        self.text_buf = lines.iter().map(|l| l.text.clone()).collect();
        self.lines = lines;
        self.selected = 0;
        self.char_cursor = 0;
        self.stamping = false;
        self.validation.clear();
        self.unpainted.clear();
    }

    /// ① 编写 → ② 打节奏：按 text_all 重建行，尽量保留每行时间与打点。
    /// 文本未变的行完整保留；文本变了的行保留行时间但清空逐字打点；新增行估算时间。
    pub fn to_rhythm(&mut self) {
        let raw = self.text_all.clone();
        let new_texts: Vec<String> = raw
            .lines()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let old = self.lines.clone();
        let mut prev_time = 0.0;
        let mut built: Vec<LyricLine> = Vec::with_capacity(new_texts.len());
        for (i, text) in new_texts.iter().enumerate() {
            let line = if let Some(o) = old.get(i) {
                if o.text == *text {
                    o.clone()
                } else {
                    LyricLine { time: o.time, text: text.clone(), char_times: Vec::new(), char_ends: Vec::new() }
                }
            } else {
                let t = if i == 0 { 0.0 } else { prev_time + 2.0 };
                LyricLine::new(t, text.clone())
            };
            prev_time = line.time;
            built.push(line);
        }
        self.lines = built;
        self.text_buf = self.lines.iter().map(|l| l.text.clone()).collect();
        self.selected = 0;
        self.char_cursor = 0;
        self.stamping = false;
        self.validation.clear();
        self.unpainted.clear();
        self.phase = LyricPhase::Rhythm;
    }

    /// ② 打节奏 → ① 编写：把行文本拼回整首文本
    pub fn to_write(&mut self) {
        self.sync_text();
        self.text_all = self.lines.iter().map(|l| l.text.clone()).collect::<Vec<_>>().join("\n");
        self.selected = 0;
        self.char_cursor = 0;
        self.stamping = false;
        self.phase = LyricPhase::Write;
    }

    /// 把文本缓冲同步回行文本（保留时间/逐字数组，字符数变化时调整打点数组）
    pub fn sync_text(&mut self) {
        for (line, buf) in self.lines.iter_mut().zip(self.text_buf.iter()) {
            if line.text != *buf {
                line.text = buf.clone();
                let n = line.char_count();
                line.char_times.truncate(n);
                line.char_ends.truncate(n);
                if line.char_times.len() < n {
                    let base = *line.char_times.last().unwrap_or(&line.time);
                    let step = 0.2;
                    let len = line.char_times.len();
                    for i in len..n {
                        line.char_times.push(base + step * (i - len + 1) as f64);
                    }
                }
            }
        }
        // 缓冲行数可能与 lines 不同（用户增删行）
        if self.text_buf.len() != self.lines.len() {
            let len = self.text_buf.len().min(self.lines.len());
            self.text_buf.truncate(len);
            self.lines.truncate(len);
        }
    }

    pub fn validate(&mut self) {
        self.sync_text();
        self.validation = lyrics::validate_with_duration(&self.lines, self.duration);
        self.unpainted = lyrics::unpainted_lines(&self.lines);
    }

    /// 用当前播放位置给「当前字」打点，并推进指针；句末自动跳到下一句。
    /// 返回是否发生了打点。
    /// 光标向前跳过空白字符：空白字继承前一个字的时间（无需用户单独敲键）
    fn skip_blanks_forward(&mut self, fallback_pos: f64) {
        let Some(line) = self.lines.get_mut(self.selected) else { return };
        let n = line.char_count();
        while self.char_cursor < n && line.char_is_blank(self.char_cursor) {
            let prev = if self.char_cursor > 0 {
                line.char_times.get(self.char_cursor - 1).copied()
            } else {
                None
            };
            let t = prev.unwrap_or(fallback_pos.max(line.time));
            if line.char_times.len() <= self.char_cursor {
                line.char_times.resize(self.char_cursor + 1, t);
            }
            if line.char_ends.len() <= self.char_cursor {
                line.char_ends.resize(self.char_cursor + 1, t);
            }
            line.char_times[self.char_cursor] = t;
            line.char_ends[self.char_cursor] = t;
            self.char_cursor += 1;
        }
    }

    /// 句末自动进下一句（含跳空白）
    fn advance_line_if_done(&mut self, fallback_pos: f64) {
        if self.selected >= self.lines.len() {
            return;
        }
        let n = self.lines[self.selected].char_count();
        if self.char_cursor >= n && self.selected + 1 < self.lines.len() {
            self.selected += 1;
            self.char_cursor = 0;
            self.skip_blanks_forward(fallback_pos);
        }
    }

    /// 按下键：当前字开始唱 → 记录起始时间（卡拉OK打点第一步；自动跳过空白字）
    pub fn stamp_start(&mut self, pos_sec: f64) -> bool {
        self.sync_text();
        if self.selected >= self.lines.len() {
            return false;
        }
        self.advance_line_if_done(pos_sec.max(0.0));
        if self.selected >= self.lines.len() {
            return false;
        }
        self.skip_blanks_forward(pos_sec.max(0.0));
        let n = self.lines[self.selected].char_count();
        if self.char_cursor >= n {
            return false;
        }
        let ci = self.char_cursor;
        let line = &mut self.lines[self.selected];
        if line.char_times.len() < n {
            line.char_times.resize(n, line.time);
        }
        if line.char_ends.len() < n {
            line.char_ends.resize(n, line.time);
        }
        line.char_times[ci] = pos_sec.max(0.0);
        if ci == 0 {
            line.time = pos_sec.max(0.0);
        }
        self.stamping = true;
        true
    }

    /// 松开键：当前字唱完 → 记录结束时间，光标推进到下一字（自动跳过空白字）
    pub fn stamp_end(&mut self, pos_sec: f64) -> bool {
        self.sync_text();
        if !self.stamping {
            return false;
        }
        self.stamping = false;
        if self.selected >= self.lines.len() {
            return false;
        }
        let ci = self.char_cursor;
        let line = &mut self.lines[self.selected];
        if line.char_ends.len() <= ci {
            line.char_ends.resize(ci + 1, line.time);
        }
        let start = line.char_times.get(ci).copied().unwrap_or(line.time);
        line.char_ends[ci] = pos_sec.max(start);
        self.char_cursor = ci + 1;
        // 跳过空白字（继承刚打完这个字的时间），再判断句末
        self.skip_blanks_forward(pos_sec.max(start));
        self.advance_line_if_done(pos_sec.max(start));
        true
    }

    /// 撤销上一字打点（退格）：回退到上一个可打点字并清掉其时间
    pub fn undo_stamp(&mut self) {
        self.sync_text();
        self.stamping = false;
        // 回退，跳过空白字
        loop {
            if self.char_cursor == 0 {
                break;
            }
            self.char_cursor -= 1;
            let blank = self.lines.get(self.selected)
                .map(|l| l.char_is_blank(self.char_cursor)).unwrap_or(false);
            if !blank {
                break;
            }
        }
        if let Some(line) = self.lines.get_mut(self.selected) {
            line.char_times.truncate(self.char_cursor);
            line.char_ends.truncate(self.char_cursor);
        }
    }
}

/// 歌词条状态：当前行 / 下一行索引（由 App 每帧计算后传入绘制）
#[derive(Clone, Copy, Debug, Default)]
pub struct LyricBarState {
    pub line: Option<usize>,
}

/// 某字在播放位置下的卡拉OK进度 0..1（0=未唱，1=唱完）。
/// 用字的起止时间线性插值，得到字内渐变填充效果。
pub fn char_progress(line: &LyricLine, ci: usize, effective: f64) -> f32 {
    let start = line.char_times.get(ci).copied().unwrap_or(line.time);
    let end = line.char_end(ci);
    if effective <= start {
        return 0.0;
    }
    if effective >= end {
        return 1.0;
    }
    let span = (end - start).max(1e-3);
    ((effective - start) / span).clamp(0.0, 1.0) as f32
}

/// 卡拉OK字色：未唱=次级色，唱完=强调色，唱中=两者插值
fn karaoke_color(p: &Palette, progress: f32) -> Color32 {
    let a = p.text_secondary;
    let b = p.accent;
    Color32::from_rgba_unmultiplied(
        lerp_u8(a.r(), b.r(), progress),
        lerp_u8(a.g(), b.g(), progress),
        lerp_u8(a.b(), b.b(), progress),
        255,
    )
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8
}

/// 绘制底部歌词条。返回 (是否点击了显示开关, 是否点击了编辑器入口)。
#[allow(clippy::too_many_arguments)]
pub fn ui_lyrics_bar(
    ui: &mut Ui,
    p: &Palette,
    lines: &[LyricLine],
    state: LyricBarState,
    pos_sec: f64,
    offset_ms: i32,
    karaoke: bool,
    visible: bool,
) -> (bool, bool) {
    let mut toggle_clicked = false;
    let mut editor_clicked = false;
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(RichText::new("♪").size(14.0).color(p.accent));
        if !visible {
            ui.label(
                RichText::new(tr("歌词已隐藏"))
                    .size(12.0)
                    .color(p.text_tertiary),
            );
        } else if let Some(idx) = state.line {
            let line = &lines[idx];
            let shift = offset_ms as f64 / 1000.0;
            let effective = pos_sec + shift;
            // 当前句：逐字高亮（已唱字强调色、未唱字次级色），用 LayoutJob 单控件多色
            if karaoke && !line.char_times.is_empty() {
                let mut job = egui::text::LayoutJob::default();
                let font_id = FontId::proportional(14.0);
                for (ci, ch) in line.text.chars().enumerate() {
                    let progress = char_progress(line, ci, effective);
                    job.append(
                        &ch.to_string(),
                        0.0,
                        egui::TextFormat {
                            font_id: font_id.clone(),
                            color: karaoke_color(p, progress),
                            ..Default::default()
                        },
                    );
                }
                ui.label(job);
            } else {
                ui.label(RichText::new(&line.text).size(14.0).strong().color(p.text));
            }
            if let Some(next) = lines.get(idx + 1) {
                ui.label(
                    RichText::new(format!("  {}", next.text))
                        .size(11.0)
                        .color(p.text_tertiary),
                );
            }
        } else {
            ui.label(
                RichText::new(tr("无歌词"))
                    .size(12.0)
                    .color(p.text_tertiary),
            );
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let toggle_label = if visible { tr("隐藏") } else { tr("显示") };
            if btn_small(ui, &toggle_label, p).clicked() {
                toggle_clicked = true;
            }
            if btn_small(ui, &tr("编辑歌词…"), p).clicked() {
                editor_clicked = true;
            }
        });
    });
    (toggle_clicked, editor_clicked)
}

/// 歌词编辑器弹窗绘制。返回动作枚举。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EditorAction {
    None,
    Close,
    Save,
    ImportLrc,
    ImportMlrc,
    ExportLrc,
    ExportMlrc,
    AutoFind,
    /// 播放/暂停切换
    PlayPause,
    /// 跳到选中行首时间
    JumpLineStart,
    /// 跳到当前字的已打点时间（未打点则跳行首）
    JumpCharTime,
}

#[allow(clippy::too_many_arguments)]
pub fn ui_lyrics_editor(
    ui: &mut Ui,
    p: &Palette,
    st: &mut LyricEditorState,
    pos_sec: f64,
    playing: bool,
) -> EditorAction {
    let mut action = EditorAction::None;
    ui.horizontal(|ui| {
        ui.label(RichText::new(&st.title).size(14.0).strong().color(p.text));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if btn_small(ui, "✕", p).clicked() {
                action = EditorAction::Close;
            }
        });
    });
    ui.add_space(2.0);

    // 阶段指示条（酷狗式：① 编写歌词 → ② 打节奏）
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let w1 = if st.phase == LyricPhase::Write { p.accent } else { p.text_tertiary };
        let w2 = if st.phase == LyricPhase::Rhythm { p.accent } else { p.text_tertiary };
        if ui.add(egui::Label::new(RichText::new(tr("① 编写歌词")).size(12.0).strong().color(w1))
            .sense(egui::Sense::click())).clicked()
        {
            st.to_write();
        }
        ui.label(RichText::new("→").size(11.0).color(p.text_tertiary));
        if ui.add(egui::Label::new(RichText::new(tr("② 打节奏")).size(12.0).strong().color(w2))
            .sense(egui::Sense::click())).clicked()
        {
            st.to_rhythm();
        }
    });
    ui.add_space(4.0);
    hline(ui, p);

    if st.phase == LyricPhase::Write {
        // ===== ① 编写歌词：整首歌词文本编辑 =====
        ui.add_space(2.0);
        ui.label(
            RichText::new(tr("每行一句歌词，可直接粘贴整首歌词。写完后点「下一步：打节奏」。"))
                .size(11.0)
                .color(p.text_secondary),
        );
        ui.add_space(6.0);
        let lines_count = st.text_all.lines().filter(|s| !s.trim().is_empty()).count();
        egui::ScrollArea::vertical()
            .id_salt("lyric_write_text")
            .max_height(300.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut st.text_all)
                        .desired_width(f32::INFINITY)
                        .desired_rows(12)
                        .font(egui::TextStyle::Body)
                        .hint_text(&tr("在这里输入或粘贴歌词，每行一句…")),
                );
            });
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!("{lines_count} 行 · 空行将被忽略"))
                .size(10.5)
                .color(p.text_tertiary),
        );
        ui.add_space(8.0);
        hline(ui, p);
        ui.horizontal(|ui| {
            if btn(ui, &tr("导入 LRC"), p).clicked() {
                action = EditorAction::ImportLrc;
            }
            if btn(ui, &tr("导入私有格式"), p).clicked() {
                action = EditorAction::ImportMlrc;
            }
            if btn(ui, &tr("自动查找"), p)
                .on_hover_text(&tr("查找同目录同名 .mlrc.json / .lrc"))
                .clicked()
            {
                action = EditorAction::AutoFind;
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if btn_primary(ui, &tr("下一步：打节奏 →"), p).clicked() {
                st.to_rhythm();
            }
            if btn(ui, &tr("导出 LRC"), p).clicked() {
                action = EditorAction::ExportLrc;
            }
            if btn(ui, &tr("导出私有格式"), p).clicked() {
                action = EditorAction::ExportMlrc;
            }
        });
        if !st.validation.is_empty() {
            ui.add_space(4.0);
            ui.label(
                RichText::new(trf("校验：{}", &[&st.validation.join("；")]))
                    .size(10.5)
                    .color(p.warning),
            );
        }
        return action;
    }

    // ===== ② 打节奏：歌词只读，逐字敲空格 =====
    ui.add_space(2.0);
    // 工具条（导入/导出/自动查找）
    ui.horizontal(|ui| {
        if btn(ui, &tr("导入 LRC"), p).clicked() {
            action = EditorAction::ImportLrc;
        }
        if btn(ui, &tr("导入私有格式"), p).clicked() {
            action = EditorAction::ImportMlrc;
        }
        if btn(ui, &tr("导出 LRC"), p).clicked() {
            action = EditorAction::ExportLrc;
        }
        if btn(ui, &tr("导出私有格式"), p).clicked() {
            action = EditorAction::ExportMlrc;
        }
        if btn(ui, &tr("自动查找"), p)
            .on_hover_text(&tr("查找同目录同名 .mlrc.json / .lrc"))
            .clicked()
        {
            action = EditorAction::AutoFind;
        }
    });
    // 播放控制条（打点不用再切底栏）
    ui.horizontal(|ui| {
        let play_label = if playing { "⏸ 暂停" } else { "▶ 播放" };
        if btn_small(ui, play_label, p).clicked() {
            action = EditorAction::PlayPause;
        }
        if btn_small(ui, &tr("↺ 重打本句"), p)
            .on_hover_text(&tr("回到本句开头，重新打这一句的节奏"))
            .clicked()
        {
            action = EditorAction::JumpLineStart;
        }
        ui.label(
            RichText::new(format!("{} / {}", fmt_time(pos_sec),
                st.duration.map(fmt_time).unwrap_or_else(|| "--:--".into())))
                .size(12.0)
                .monospace()
                .color(p.accent),
        );
    });
    ui.add_space(3.0);
    ui.label(
        RichText::new(tr("播放歌曲，点字选目标 → 按住空格唱这个字、松开结束（按住多久=唱多久）· 绿色=已打点 · 退格撤销"))
            .size(10.5)
            .color(p.text_tertiary),
    );
    ui.add_space(6.0);
    hline(ui, p);

    // 歌词画布（酷狗式）：每行直接显示歌词，字按打点状态着色，点字选中
    egui::ScrollArea::vertical()
        .id_salt("lyric_editor_lines")
        .max_height(300.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let font = FontId::proportional(15.0);
            let char_w = 16.0;
            let row_h = 25.0;
            let mut selected_rect: Option<egui::Rect> = None;
            for i in 0..st.lines.len() {
                let selected = i == st.selected;
                let line = &st.lines[i];
                let row_resp = ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    // 行号（点击整行选中，跳到该行开头方便重打）
                    let idx_resp = ui.add(
                        egui::Label::new(
                            RichText::new(format!("{:02}", i + 1))
                                .size(10.5)
                                .monospace()
                                .color(if selected { p.accent } else { p.text_tertiary }),
                        )
                        .sense(egui::Sense::click()),
                    );
                    if idx_resp.clicked() {
                        st.selected = i;
                        st.char_cursor = 0;
                        action = EditorAction::JumpLineStart;
                    }
                    ui.add_space(6.0);
                    // 逐字：已打点 accent，未打点灰，当前字带底框
                    for ci in 0..line.char_count() {
                        let ch = line.text.chars().nth(ci).unwrap_or(' ');
                        let painted = ci < line.char_times.len();
                        let is_cursor = selected && ci == st.char_cursor;
                        let is_singing = is_cursor && st.stamping;
                        let (rect, resp) = ui.allocate_exact_size(
                            egui::vec2(char_w, row_h),
                            egui::Sense::click(),
                        );
                        if is_singing {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(3),
                                p.selection,
                            );
                        } else if is_cursor || resp.hovered() {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(3),
                                p.hover,
                            );
                        }
                        let color = if is_singing {
                            p.accent
                        } else if painted {
                            p.success
                        } else if is_cursor {
                            p.text
                        } else {
                            p.text_tertiary
                        };
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            ch.to_string(),
                            font.clone(),
                            color,
                        );
                        if resp.clicked() {
                            // 选中该字，并把播放头跳到它的打点时间便于重打
                            st.selected = i;
                            st.char_cursor = ci;
                            action = EditorAction::JumpCharTime;
                        }
                    }
                    // 行尾进度
                    let painted_n = line.char_times.len().min(line.char_count());
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("{painted_n}/{}", line.char_count()))
                            .size(10.0)
                            .color(if painted_n == line.char_count() && line.char_count() > 0 {
                                p.success
                            } else {
                                p.text_tertiary
                            }),
                    );
                }).response;
                if selected {
                    selected_rect = Some(row_resp.rect);
                }
            }
            // 跟随选中行滚动：打点推进到下一句时自动滚到视野内，不会看不见
            if let Some(r) = selected_rect {
                let clip = ui.clip_rect();
                if r.top() < clip.top() || r.bottom() > clip.bottom() {
                    ui.scroll_to_rect(r, Some(Align::Center));
                }
            }
        });

    if !st.validation.is_empty() {
        ui.add_space(4.0);
        ui.label(
            RichText::new(trf("校验：{}", &[&st.validation.join("；")]))
                .size(10.5)
                .color(p.warning),
        );
    }
    if !st.unpainted.is_empty() {
        ui.add_space(2.0);
        ui.label(
            RichText::new(format!(
                "未打点：{}（空格可逐字打点）",
                st.unpainted.iter().map(|n| n.to_string()).collect::<Vec<_>>().join("、")
            ))
            .size(10.5)
            .color(p.text_tertiary),
        );
    }

    ui.add_space(8.0);
    hline(ui, p);
    ui.horizontal(|ui| {
        if btn(ui, &tr("← 上一步：改歌词"), p).clicked() {
            st.to_write();
        }
        if btn_primary(ui, &tr("保存并关闭"), p).clicked() {
            action = EditorAction::Save;
        }
        if btn(ui, &tr("校验"), p).clicked() {
            st.validate();
        }
    });
    action
}

///  Canvas 调色板辅助（避免未使用导入告警）
#[allow(dead_code)]
fn _accent_weak(p: &Palette) -> Color32 {
    p.accent
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st_with(lines: Vec<LyricLine>) -> LyricEditorState {
        LyricEditorState::new(1, "测试".into(), lines, String::new())
    }

    #[test]
    fn write_to_rhythm_keeps_equal_text_and_resets_changed() {
        let mut a = LyricLine::new(1.0, "相同".into());
        a.char_times = vec![1.0, 1.5];
        let mut st = st_with(vec![a, LyricLine::new(3.0, "旧文本".into())]);
        assert_eq!(st.phase, LyricPhase::Write);

        // 改第二行文本，删空行
        st.text_all = "相同\n新文本".into();
        st.to_rhythm();
        assert_eq!(st.phase, LyricPhase::Rhythm);
        assert_eq!(st.lines.len(), 2);
        // 文本未变：时间/打点保留
        assert_eq!(st.lines[0].time, 1.0);
        assert_eq!(st.lines[0].char_times, vec![1.0, 1.5]);
        // 文本变了：保留行时间、清空打点
        assert_eq!(st.lines[1].time, 3.0);
        assert!(st.lines[1].char_times.is_empty());
    }

    #[test]
    fn rhythm_to_write_roundtrip() {
        let mut line = LyricLine::new(1.0, "第一行".into());
        line.char_times = vec![1.0, 1.2, 1.4];
        let mut st = st_with(vec![line, LyricLine::new(4.0, "第二行".into())]);
        st.to_rhythm();
        st.to_write();
        assert_eq!(st.phase, LyricPhase::Write);
        assert_eq!(st.text_all, "第一行\n第二行");
    }

    #[test]
    fn set_lines_syncs_both_phases() {
        let mut st = st_with(vec![]);
        st.set_lines(vec![LyricLine::new(2.0, "新歌词".into())]);
        assert_eq!(st.text_all, "新歌词");
        assert_eq!(st.lines.len(), 1);
    }

    #[test]
    fn hold_to_stamp_start_and_end() {
        let mut st = st_with(vec![LyricLine::new(0.0, "abc".into())]);
        // 按下：第 0 字开始于 1.0s
        assert!(st.stamp_start(1.0));
        assert!(st.stamping);
        assert_eq!(st.lines[0].char_times[0], 1.0);
        assert_eq!(st.char_cursor, 0);
        // 松开：第 0 字结束于 1.4s，光标进到一字
        assert!(st.stamp_end(1.4));
        assert!(!st.stamping);
        assert_eq!(st.lines[0].char_ends[0], 1.4);
        assert_eq!(st.char_cursor, 1);
        // 再按下/松开第 1 字
        st.stamp_start(1.6);
        st.stamp_end(2.1);
        assert_eq!(st.lines[0].char_times[1], 1.6);
        assert_eq!(st.lines[0].char_ends[1], 2.1);
        assert_eq!(st.char_cursor, 2);
    }

    #[test]
    fn stamp_skips_whitespace() {
        // "A B"：索引 0=A, 1=空格, 2=B —— 空格无需单独敲键，自动继承相邻字时间
        let mut st = st_with(vec![LyricLine::new(0.0, "A B".into())]);
        st.stamp_start(1.0);
        assert_eq!(st.char_cursor, 0); // A
        st.stamp_end(1.4);
        assert_eq!(st.char_cursor, 2); // 跳过空格，直接到 B
        assert_eq!(st.lines[0].char_times[1], 1.0); // 空格继承 A 的起始时间（随 A 一起点亮）
        assert_eq!(st.lines[0].char_ends[1], 1.0);

        st.stamp_start(1.6);
        assert_eq!(st.char_cursor, 2); // B
        st.stamp_end(2.0);
        assert_eq!(st.lines[0].char_times[2], 1.6);
        assert_eq!(st.lines[0].char_ends[2], 2.0);
    }

    #[test]
    fn stamp_skips_leading_and_trailing_whitespace() {
        let mut st = st_with(vec![LyricLine::new(0.0, "  hi  ".into())]);
        st.stamp_start(1.0);
        // 开头两个空格被跳过，光标到 'h'（索引 2）
        assert_eq!(st.char_cursor, 2);
        assert_eq!(st.lines[0].char_times[0], 1.0);
        assert_eq!(st.lines[0].char_times[1], 1.0);
        st.stamp_end(1.3);
        assert_eq!(st.char_cursor, 3); // 'i'
        st.stamp_start(1.4);
        st.stamp_end(1.7);
        // 结尾空格继承 'i' 的起始时间
        assert_eq!(st.lines[0].char_times[4], 1.4);
        assert_eq!(st.lines[0].char_times[5], 1.4);
    }

    #[test]
    fn char_end_falls_back_to_next_start() {
        let mut line = LyricLine::new(0.0, "abc".into());
        line.char_times = vec![1.0, 1.5, 2.0];
        // 无 char_ends：结束时间回退到下一字起始
        assert_eq!(line.char_end(0), 1.5);
        assert_eq!(line.char_end(1), 2.0);
        // 最后一字无下一字：估算 +0.3
        assert_eq!(line.char_end(2), 2.3);
        // 有显式结束时间则优先
        line.char_ends = vec![1.4, 0.0, 0.0];
        assert_eq!(line.char_end(0), 1.4);
    }

    #[test]
    fn karaoke_progress_interpolates() {
        let mut line = LyricLine::new(0.0, "ab".into());
        line.char_times = vec![1.0, 2.0];
        line.char_ends = vec![1.5, 2.5];
        assert_eq!(char_progress(&line, 0, 0.9), 0.0);
        assert_eq!(char_progress(&line, 0, 1.0), 0.0);
        assert_eq!(char_progress(&line, 0, 1.25), 0.5);
        assert_eq!(char_progress(&line, 0, 1.5), 1.0);
        assert_eq!(char_progress(&line, 0, 3.0), 1.0);
    }
}
