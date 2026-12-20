//! 歌词编辑器与歌词条 UI（P3-M9）
//!
//! - `LyricEditorState`：独立歌词编辑窗口的会话状态（编辑哪首曲目、当前行/字、校验提示）。
//! - 绘制方法由 App 调用，回调式拿播放位置与执行打点，避免持有 App 借用。

use crate::app::lyrics;
use crate::app::widgets::{btn, btn_primary, btn_small, hline};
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
                    LyricLine { time: o.time, text: text.clone(), char_times: Vec::new() }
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
        self.phase = LyricPhase::Write;
    }

    /// 把文本缓冲同步回行文本（保留时间/逐字数组，字符数变化时调整打点数组）
    pub fn sync_text(&mut self) {
        for (line, buf) in self.lines.iter_mut().zip(self.text_buf.iter()) {
            if line.text != *buf {
                line.text = buf.clone();
                let n = line.char_count();
                line.char_times.truncate(n);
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
    pub fn stamp(&mut self, pos_sec: f64) -> bool {
        self.sync_text();
        let Some(line) = self.lines.get_mut(self.selected) else {
            return false;
        };
        if line.text.is_empty() {
            return false;
        }
        let n = line.char_count();
        if self.char_cursor >= n {
            // 本句已打完，跳到下一句首字
            if self.selected + 1 < self.lines.len() {
                self.selected += 1;
                self.char_cursor = 0;
            }
            return false;
        }
        if line.char_times.len() < n {
            line.char_times.resize(n, line.time);
        }
        line.char_times[self.char_cursor] = pos_sec.max(0.0);
        self.char_cursor += 1;
        if self.char_cursor >= n && self.selected + 1 < self.lines.len() {
            self.selected += 1;
            self.char_cursor = 0;
        }
        true
    }

    /// 撤销上一字打点（退格）：把指针回退一格并清掉该字时间，光标停在刚清掉的字上
    pub fn undo_stamp(&mut self) {
        self.sync_text();
        if self.char_cursor > 0 {
            self.char_cursor -= 1;
            if let Some(line) = self.lines.get_mut(self.selected) {
                if self.char_cursor < line.char_times.len() {
                    line.char_times.truncate(self.char_cursor);
                }
            }
        }
    }

    /// 整句按字数均分预填
    pub fn even_split_current(&mut self) {
        self.sync_text();
        let next = self.lines.get(self.selected + 1).map(|l| l.time);
        if let Some(line) = self.lines.get_mut(self.selected) {
            line.even_split(next);
        }
    }
}

/// 歌词条状态：当前行 / 下一行索引（由 App 每帧计算后传入绘制）
#[derive(Clone, Copy, Debug, Default)]
pub struct LyricBarState {
    pub line: Option<usize>,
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
                    let passed = line
                        .char_times
                        .get(ci)
                        .map(|t| effective >= *t)
                        .unwrap_or(false);
                    job.append(
                        &ch.to_string(),
                        0.0,
                        egui::TextFormat {
                            font_id: font_id.clone(),
                            color: if passed { p.accent } else { p.text_secondary },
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
            if btn_small(ui, if visible { "隐藏" } else { "显示" }, p).clicked() {
                toggle_clicked = true;
            }
            if btn_small(ui, "编辑歌词…", p).clicked() {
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
        if ui.add(egui::Label::new(RichText::new("① 编写歌词").size(12.0).strong().color(w1))
            .sense(egui::Sense::click())).clicked()
        {
            st.to_write();
        }
        ui.label(RichText::new("→").size(11.0).color(p.text_tertiary));
        if ui.add(egui::Label::new(RichText::new("② 打节奏").size(12.0).strong().color(w2))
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
            RichText::new("每行一句歌词，可直接粘贴整首歌词。写完后点「下一步：打节奏」。")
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
                        .hint_text("在这里输入或粘贴歌词，每行一句…"),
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
                .on_hover_text("查找同目录同名 .mlrc.json / .lrc")
                .clicked()
            {
                action = EditorAction::AutoFind;
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if btn_primary(ui, "下一步：打节奏 →", p).clicked() {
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
                RichText::new(format!("校验：{}", st.validation.join("；")))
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
            .on_hover_text("查找同目录同名 .mlrc.json / .lrc")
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
        if btn_small(ui, "⟲ 行首", p)
            .on_hover_text("播放头跳到选中行的时间")
            .clicked()
        {
            action = EditorAction::JumpLineStart;
        }
        if btn_small(ui, "◎ 字时间", p)
            .on_hover_text("播放头跳到当前字的打点时间（未打点则跳行首）")
            .clicked()
        {
            action = EditorAction::JumpCharTime;
        }
        ui.label(
            RichText::new(format!("{pos_sec:.2}s"))
                .size(12.0)
                .monospace()
                .color(p.accent),
        );
        if btn_small(ui, "整句均分", p)
            .on_hover_text("按字数把本行时间均分到每个字，便于再微调")
            .clicked()
        {
            st.even_split_current();
        }
    });
    ui.add_space(3.0);
    ui.label(
        RichText::new("先播放歌曲，点字选目标 → 跟着唱逐字敲空格 · 绿色=已打点，灰色=未打点 · ←→ 移字 · 退格撤销 · ↑↓ 切句")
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
            for i in 0..st.lines.len() {
                let selected = i == st.selected;
                let line = &st.lines[i];
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    // 行时间（点击跳到行首）
                    let time_resp = ui.add(
                        egui::Label::new(
                            RichText::new(format!("{:05.2}", line.time))
                                .size(10.5)
                                .monospace()
                                .color(if selected { p.accent } else { p.text_tertiary }),
                        )
                        .sense(egui::Sense::click()),
                    );
                    if time_resp.clicked() {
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
                        let (rect, resp) = ui.allocate_exact_size(
                            egui::vec2(char_w, row_h),
                            egui::Sense::click(),
                        );
                        if is_cursor {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(3),
                                p.selection,
                            );
                        } else if resp.hovered() {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(3),
                                p.hover,
                            );
                        }
                        let color = if is_cursor {
                            p.accent
                        } else if painted {
                            p.success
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
                });
            }
        });

    if !st.validation.is_empty() {
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!("校验：{}", st.validation.join("；")))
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
        if btn(ui, "← 上一步：改歌词", p).clicked() {
            st.to_write();
        }
        if btn_primary(ui, "保存并关闭", p).clicked() {
            action = EditorAction::Save;
        }
        if btn(ui, "校验", p).clicked() {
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
}
