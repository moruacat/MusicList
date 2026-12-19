//! 自定义控件与图标绘制（Win11 / rustyfiles 风格）

use crate::app::theme::Palette;
use crate::model::EQ_MAX_DB;
use egui::epaint::PathShape;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui,
};

/// 滚动列表统一内边距（四边相同）：避免内容贴边、滚到底最后一项紧贴边框
pub const SCROLL_PAD: f32 = 10.0;

/// 在滚动列表内容顶部/底部追加统一留白；左右边距由各列表的行内 add_space(SCROLL_PAD) 保持
pub fn scroll_pad_top(ui: &mut Ui) {
    ui.add_space(SCROLL_PAD);
}

/// 在滚动列表内容末尾追加留白，避免滚到底最后一项紧贴边框
pub fn scroll_bottom_pad(ui: &mut Ui) {
    ui.add_space(SCROLL_PAD);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Play,
    Pause,
    Stop,
    Prev,
    Next,
    Plus,
    Close,
    ChevronUp,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    Grip,
    Folder,
    Music,
    Settings,
    Speaker,
    Sfx,
    Search,
    Check,
}

fn fill_poly(painter: &egui::Painter, pts: &[Pos2], color: Color32) {
    painter.add(PathShape::convex_polygon(
        pts.to_vec(),
        color,
        Stroke::NONE,
    ));
}

/// 在 rect 内绘制图标
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let stroke = Stroke::new((s * 0.085).clamp(1.4, 2.2), color);
    match icon {
        Icon::Play => {
            fill_poly(
                painter,
                &[
                    pos2(c.x - s * 0.28, c.y - s * 0.36),
                    pos2(c.x - s * 0.28, c.y + s * 0.36),
                    pos2(c.x + s * 0.38, c.y),
                ],
                color,
            );
        }
        Icon::Pause => {
            let w = s * 0.2;
            let h = s * 0.68;
            for dx in [-s * 0.2, s * 0.2] {
                let r = Rect::from_center_size(pos2(c.x + dx, c.y), vec2(w, h));
                painter.rect_filled(r, CornerRadius::same(1), color);
            }
        }
        Icon::Stop => {
            let r = Rect::from_center_size(c, vec2(s * 0.54, s * 0.54));
            painter.rect_filled(r, CornerRadius::same(2), color);
        }
        Icon::Prev => {
            let bar = Rect::from_center_size(pos2(c.x - s * 0.32, c.y), vec2(s * 0.12, s * 0.62));
            painter.rect_filled(bar, CornerRadius::same(1), color);
            fill_poly(
                painter,
                &[
                    pos2(c.x + s * 0.32, c.y - s * 0.34),
                    pos2(c.x + s * 0.32, c.y + s * 0.34),
                    pos2(c.x - s * 0.22, c.y),
                ],
                color,
            );
        }
        Icon::Next => {
            let bar = Rect::from_center_size(pos2(c.x + s * 0.32, c.y), vec2(s * 0.12, s * 0.62));
            painter.rect_filled(bar, CornerRadius::same(1), color);
            fill_poly(
                painter,
                &[
                    pos2(c.x - s * 0.32, c.y - s * 0.34),
                    pos2(c.x - s * 0.32, c.y + s * 0.34),
                    pos2(c.x + s * 0.22, c.y),
                ],
                color,
            );
        }
        Icon::Plus => {
            let h = s * 0.56;
            painter.line_segment([pos2(c.x - h / 2.0, c.y), pos2(c.x + h / 2.0, c.y)], stroke);
            painter.line_segment([pos2(c.x, c.y - h / 2.0), pos2(c.x, c.y + h / 2.0)], stroke);
        }
        Icon::Close => {
            let h = s * 0.3;
            painter.line_segment([pos2(c.x - h, c.y - h), pos2(c.x + h, c.y + h)], stroke);
            painter.line_segment([pos2(c.x - h, c.y + h), pos2(c.x + h, c.y - h)], stroke);
        }
        Icon::ChevronDown => {
            let h = s * 0.26;
            painter.line_segment([pos2(c.x - h, c.y - h * 0.5), pos2(c.x, c.y + h * 0.5)], stroke);
            painter.line_segment([pos2(c.x, c.y + h * 0.5), pos2(c.x + h, c.y - h * 0.5)], stroke);
        }
        Icon::ChevronUp => {
            let h = s * 0.26;
            painter.line_segment([pos2(c.x - h, c.y + h * 0.5), pos2(c.x, c.y - h * 0.5)], stroke);
            painter.line_segment([pos2(c.x, c.y - h * 0.5), pos2(c.x + h, c.y + h * 0.5)], stroke);
        }
        Icon::Grip => {
            for row in 0..3 {
                for col in 0..2 {
                    painter.circle_filled(
                        pos2(
                            c.x - s * 0.1 + col as f32 * s * 0.2,
                            c.y - s * 0.2 + row as f32 * s * 0.2,
                        ),
                        (s * 0.065).max(1.0),
                        color,
                    );
                }
            }
        }
        Icon::ChevronRight => {
            let h = s * 0.26;
            painter.line_segment([pos2(c.x - h * 0.5, c.y - h), pos2(c.x + h * 0.5, c.y)], stroke);
            painter.line_segment([pos2(c.x + h * 0.5, c.y), pos2(c.x - h * 0.5, c.y + h)], stroke);
        }
        Icon::ChevronLeft => {
            let h = s * 0.26;
            painter.line_segment([pos2(c.x + h * 0.5, c.y - h), pos2(c.x - h * 0.5, c.y)], stroke);
            painter.line_segment([pos2(c.x - h * 0.5, c.y), pos2(c.x + h * 0.5, c.y + h)], stroke);
        }
        Icon::Folder => {
            let tab = Rect::from_min_max(
                pos2(c.x - s * 0.42, c.y - s * 0.34),
                pos2(c.x - s * 0.04, c.y - s * 0.16),
            );
            painter.rect_filled(tab, CornerRadius::same(1), color);
            let body = Rect::from_min_max(
                pos2(c.x - s * 0.42, c.y - s * 0.24),
                pos2(c.x + s * 0.42, c.y + s * 0.32),
            );
            painter.rect_filled(body, CornerRadius::same(2), color);
        }
        Icon::Music => {
            let head = pos2(c.x - s * 0.2, c.y + s * 0.26);
            painter.circle_filled(head, s * 0.17, color);
            painter.line_segment(
                [pos2(c.x - s * 0.04, c.y + s * 0.26), pos2(c.x - s * 0.04, c.y - s * 0.36)],
                Stroke::new(s * 0.1, color),
            );
            painter.line_segment(
                [pos2(c.x - s * 0.04, c.y - s * 0.36), pos2(c.x + s * 0.28, c.y - s * 0.24)],
                Stroke::new(s * 0.1, color),
            );
        }
        Icon::Settings => {
            for (i, dy) in [-0.26f32, 0.0, 0.26].iter().enumerate() {
                let y = c.y + s * dy;
                painter.line_segment(
                    [pos2(c.x - s * 0.36, y), pos2(c.x + s * 0.36, y)],
                    Stroke::new(s * 0.075, color),
                );
                let kx = c.x + s * [0.14, -0.2, 0.06][i];
                painter.circle_filled(pos2(kx, y), s * 0.11, color);
            }
        }
        Icon::Speaker => {
            fill_poly(
                painter,
                &[
                    pos2(c.x - s * 0.38, c.y - s * 0.14),
                    pos2(c.x - s * 0.2, c.y - s * 0.14),
                    pos2(c.x + s * 0.02, c.y - s * 0.34),
                    pos2(c.x + s * 0.02, c.y + s * 0.34),
                    pos2(c.x - s * 0.2, c.y + s * 0.14),
                    pos2(c.x - s * 0.38, c.y + s * 0.14),
                ],
                color,
            );
            for r in [s * 0.16, s * 0.3] {
                painter.line_segment(
                    [pos2(c.x + s * 0.12, c.y - r), pos2(c.x + s * 0.3, c.y - r * 0.5)],
                    Stroke::new(s * 0.07, color),
                );
                painter.line_segment(
                    [pos2(c.x + s * 0.3, c.y - r * 0.5), pos2(c.x + s * 0.3, c.y + r * 0.5)],
                    Stroke::new(s * 0.07, color),
                );
                painter.line_segment(
                    [pos2(c.x + s * 0.3, c.y + r * 0.5), pos2(c.x + s * 0.12, c.y + r)],
                    Stroke::new(s * 0.07, color),
                );
            }
        }
        Icon::Sfx => {
            fill_poly(
                painter,
                &[
                    pos2(c.x + s * 0.12, c.y - s * 0.4),
                    pos2(c.x - s * 0.3, c.y + s * 0.06),
                    pos2(c.x - s * 0.02, c.y + s * 0.06),
                    pos2(c.x - s * 0.12, c.y + s * 0.4),
                    pos2(c.x + s * 0.3, c.y - s * 0.06),
                    pos2(c.x + s * 0.02, c.y - s * 0.06),
                ],
                color,
            );
        }
        Icon::Search => {
            let center = pos2(c.x - s * 0.08, c.y - s * 0.08);
            painter.circle_stroke(center, s * 0.24, stroke);
            painter.line_segment(
                [pos2(c.x + s * 0.1, c.y + s * 0.1), pos2(c.x + s * 0.34, c.y + s * 0.34)],
                stroke,
            );
        }
        Icon::Check => {
            painter.line_segment(
                [pos2(c.x - s * 0.3, c.y + s * 0.02), pos2(c.x - s * 0.06, c.y + s * 0.26)],
                Stroke::new(s * 0.11, color),
            );
            painter.line_segment(
                [pos2(c.x - s * 0.06, c.y + s * 0.26), pos2(c.x + s * 0.32, c.y - s * 0.24)],
                Stroke::new(s * 0.11, color),
            );
        }
    }
}

/// 图标按钮（圆角悬停背景）
pub fn icon_button(
    ui: &mut Ui,
    icon: Icon,
    size: f32,
    p: &Palette,
    active: bool,
    tip: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let bg = if active {
        p.selection
    } else if pressed {
        p.pressed
    } else if hovered {
        p.hover
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, CornerRadius::same((size * 0.24).clamp(4.0, 10.0) as u8), bg);
    }
    let color = if active {
        p.accent
    } else if !ui.is_enabled() {
        p.text_tertiary
    } else {
        p.text
    };
    let icon_rect = Rect::from_center_size(rect.center(), vec2(size * 0.62, size * 0.62));
    paint_icon(painter, icon_rect, icon, color);
    if tip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tip)
    }
}

fn text_button_impl(
    ui: &mut Ui,
    text: &str,
    p: &Palette,
    style: BtnStyle,
    height: f32,
) -> Response {
    let font_size = match style {
        BtnStyle::Small => 12.0,
        _ => 13.0,
    };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(font_size), p.text);
    let pad_x = match style {
        BtnStyle::Small => 8.0,
        _ => 12.0,
    };
    let w = galley.size().x + pad_x * 2.0;
    let h = height.max(galley.size().y + 8.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let enabled = ui.is_enabled();
    let painter = ui.painter();
    let radius = CornerRadius::same(6);
    let (bg, border, fg) = match style {
        BtnStyle::Primary => {
            let bg = if !enabled {
                p.accent.gamma_multiply(0.4)
            } else if pressed {
                p.accent_hover
            } else if hovered {
                p.accent_hover
            } else {
                p.accent
            };
            (bg, Stroke::NONE, p.accent_text)
        }
        BtnStyle::Secondary => {
            let bg = if pressed {
                p.pressed
            } else if hovered {
                p.tile_hover
            } else {
                p.tile_bg
            };
            (bg, Stroke::new(1.0_f32, p.border), if enabled { p.text } else { p.text_tertiary })
        }
        BtnStyle::Danger => {
            let bg = if pressed {
                p.pressed
            } else if hovered {
                p.hover
            } else {
                Color32::TRANSPARENT
            };
            (bg, Stroke::NONE, p.danger)
        }
        BtnStyle::Small => {
            let bg = if pressed {
                p.pressed
            } else if hovered {
                p.tile_hover
            } else {
                p.tile_bg
            };
            (bg, Stroke::new(1.0_f32, p.border), if enabled { p.text } else { p.text_tertiary })
        }
    };
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, radius, bg);
    }
    if border != Stroke::NONE {
        painter.rect_stroke(rect, radius, border, StrokeKind::Inside);
    }
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(font_size),
        fg,
    );
    resp
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnStyle {
    Primary,
    Secondary,
    Danger,
    Small,
}

pub fn btn(ui: &mut Ui, text: &str, p: &Palette) -> Response {
    text_button_impl(ui, text, p, BtnStyle::Secondary, 30.0)
}

pub fn btn_primary(ui: &mut Ui, text: &str, p: &Palette) -> Response {
    text_button_impl(ui, text, p, BtnStyle::Primary, 30.0)
}

pub fn btn_primary_small(ui: &mut Ui, text: &str, p: &Palette) -> Response {
    text_button_impl(ui, text, p, BtnStyle::Primary, 24.0)
}

pub fn btn_danger(ui: &mut Ui, text: &str, p: &Palette) -> Response {
    text_button_impl(ui, text, p, BtnStyle::Danger, 28.0)
}

pub fn btn_small(ui: &mut Ui, text: &str, p: &Palette) -> Response {
    text_button_impl(ui, text, p, BtnStyle::Small, 24.0)
}

/// 水平滑块（音量、进度等），返回 Response，拖动时 changed() 为 true
pub fn h_slider(
    ui: &mut Ui,
    value: &mut f32,
    min: f32,
    max: f32,
    width: f32,
    p: &Palette,
    accent: Color32,
) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(width, 18.0), Sense::click_and_drag());
    let track_rect = Rect::from_min_max(
        pos2(rect.left() + 5.0, rect.center().y - 2.0),
        pos2(rect.right() - 5.0, rect.center().y + 2.0),
    );
    if resp.is_pointer_button_down_on() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((pos.x - track_rect.left()) / track_rect.width()).clamp(0.0, 1.0);
            let nv = min + t * (max - min);
            if (nv - *value).abs() > 1e-6 {
                *value = nv;
                resp.mark_changed();
            }
        }
    }
    let t = ((*value - min) / (max - min)).clamp(0.0, 1.0);
    let knob_x = track_rect.left() + t * track_rect.width();
    let hovered = resp.hovered() || resp.dragged();
    let painter = ui.painter();
    let radius = CornerRadius::same(2);
    painter.rect_filled(track_rect, radius, p.pressed);
    if knob_x > track_rect.left() + 0.5 {
        let fill = Rect::from_min_max(track_rect.min, pos2(knob_x, track_rect.max.y));
        painter.rect_filled(fill, radius, accent);
    }
    let center = pos2(knob_x, rect.center().y);
    let r = if hovered { 6.5 } else { 5.5 };
    painter.circle_filled(center, r, if hovered { p.text } else { p.text_secondary });
    if hovered {
        painter.circle_stroke(center, r + 2.0, Stroke::new(1.2_f32, accent));
    }
    resp
}

/// 时间轴标记点击 / 悬停结果
pub enum MarkerClick {
    None,
    /// 单个标记：跳转到该时间
    Jump(f64),
    /// 过近的多个标记：簇内标记（时间、名称）与点击位置
    Cluster(Vec<(f64, String)>, Pos2),
    /// 悬停在过近标记簇上：直接列出该处标记（与 Cluster 共用同一弹窗）
    HoverCluster(Vec<(f64, String)>, Pos2),
}

/// 进度条（f64 秒）+ 时间轴标记：支持拖动跳转、点击跳转；过近标记各自正常显示，悬停直接列出列表
pub fn progress_slider(
    ui: &mut Ui,
    value: &mut f64,
    min: f64,
    max: f64,
    width: f32,
    p: &Palette,
    accent: Color32,
    markers: &[(f64, String)],
) -> (Response, MarkerClick) {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(width, 20.0), Sense::click_and_drag());
    let track_rect = Rect::from_min_max(
        pos2(rect.left() + 5.0, rect.center().y - 2.0),
        pos2(rect.right() - 5.0, rect.center().y + 2.0),
    );

    // 标记聚类：像素距离过近的标记合并为一个簇
    struct Cluster {
        cx: f32,
        last_x: f32,
        idxs: Vec<usize>,
    }
    let mut clusters: Vec<Cluster> = Vec::new();
    if max > min && !markers.is_empty() {
        let mut ms: Vec<(f32, usize)> = markers
            .iter()
            .enumerate()
            .filter(|(_, (t, _))| *t >= min - 0.001 && *t <= max + 0.001)
            .map(|(i, (t, _))| {
                let f = ((*t - min) / (max - min)).clamp(0.0, 1.0) as f32;
                (track_rect.left() + f * track_rect.width(), i)
            })
            .collect();
        ms.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        for (x, i) in ms {
            if let Some(last) = clusters.last_mut() {
                if (x - last.last_x).abs() < 12.0 {
                    last.idxs.push(i);
                    last.last_x = x;
                    // 簇中心取成员均值
                    let n = last.idxs.len() as f32;
                    last.cx = last.cx + (x - last.cx) / n;
                    continue;
                }
            }
            clusters.push(Cluster {
                cx: x,
                last_x: x,
                idxs: vec![i],
            });
        }
    }

    // 鼠标靠近标记带（进度条上方）时命中最近簇
    let pointer = ui.input(|i| i.pointer.hover_pos());
    let hover_idx: Option<usize> = pointer.and_then(|pos| {
        if pos.y < rect.top() - 6.0 || pos.y > rect.top() + 9.0 {
            return None;
        }
        clusters
            .iter()
            .enumerate()
            .filter(|(_, c)| (pos.x - c.cx).abs() <= 9.0)
            .min_by(|a, b| {
                (pos.x - a.1.cx)
                    .abs()
                    .partial_cmp(&(pos.x - b.1.cx).abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(i, _)| i)
    });

    // 按在标记上时不触发进度拖动，等待点击判定
    let pressing_marker = resp.is_pointer_button_down_on() && hover_idx.is_some();
    if max > min && resp.is_pointer_button_down_on() && !pressing_marker {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((pos.x - track_rect.left()) / track_rect.width()).clamp(0.0, 1.0) as f64;
            let nv = min + t * (max - min);
            if (nv - *value).abs() > 1e-6 {
                *value = nv;
                resp.mark_changed();
            }
        }
    }

    // 标记点击 / 悬停：单标记点击跳转；过近标记簇在悬停时直接列出（点击同样可列出）
    let cluster_entries = |ci: usize| -> Vec<(f64, String)> {
        clusters[ci].idxs.iter().map(|i| markers[*i].clone()).collect()
    };
    let marker_click = if resp.clicked() {
        match hover_idx {
            Some(ci) if clusters[ci].idxs.len() == 1 => {
                MarkerClick::Jump(markers[clusters[ci].idxs[0]].0)
            }
            Some(ci) => MarkerClick::Cluster(cluster_entries(ci), pos2(clusters[ci].cx, rect.top())),
            None => MarkerClick::None,
        }
    } else if let Some(ci) = hover_idx {
        if clusters[ci].idxs.len() > 1 {
            MarkerClick::HoverCluster(cluster_entries(ci), pos2(clusters[ci].cx, rect.top()))
        } else {
            MarkerClick::None
        }
    } else {
        MarkerClick::None
    };

    // 悬停提示
    let tip: Option<String> = hover_idx.map(|ci| {
        let c = &clusters[ci];
        if c.idxs.len() == 1 {
            let (t, name) = &markers[c.idxs[0]];
            let label = if name.trim().is_empty() {
                "未命名标记"
            } else {
                name.trim()
            };
            format!("{} · {}（点击跳转）", label, fmt_time(*t))
        } else {
            format!("{} 个标记（悬停列出）", c.idxs.len())
        }
    });
    let resp = if let Some(t) = tip {
        resp.on_hover_text(t)
    } else {
        resp
    };

    let t = if max > min {
        ((*value - min) / (max - min)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let knob_x = track_rect.left() + (t as f32) * track_rect.width();
    let hovered = resp.hovered() || resp.dragged();
    let painter = ui.painter();
    let radius = CornerRadius::same(2);
    painter.rect_filled(track_rect, radius, p.pressed);
    if knob_x > track_rect.left() + 0.5 {
        let fill = Rect::from_min_max(track_rect.min, pos2(knob_x, track_rect.max.y));
        painter.rect_filled(fill, radius, accent);
    }
    let center = pos2(knob_x, rect.center().y);
    let r = if hovered { 6.5 } else { 5.0 };
    painter.circle_filled(center, r, if hovered { p.text } else { p.text_secondary });
    if hovered {
        painter.circle_stroke(center, r + 2.0, Stroke::new(1.2_f32, accent));
    }

    // 绘制时间轴标记（顶部标记带）：每个标记独立正常显示，不再压缩成簇；仅悬停时高亮命中簇
    let my = rect.top() + 4.5;
    for (i, (t, _name)) in markers.iter().enumerate() {
        if *t < min - 0.001 || *t > max + 0.001 {
            continue;
        }
        let f = ((*t - min) / (max - min)).clamp(0.0, 1.0) as f32;
        let mx = track_rect.left() + f * track_rect.width();
        let hov = hover_idx
            .map(|ci| clusters[ci].idxs.contains(&i))
            .unwrap_or(false);
        let mr = if hov { 4.2 } else { 2.8 };
        painter.line_segment(
            [pos2(mx, my + mr), pos2(mx, track_rect.top() - 0.5)],
            Stroke::new(1.2_f32, p.warning),
        );
        painter.circle_filled(pos2(mx, my), mr, if hov { p.text } else { p.warning });
        if hov {
            painter.circle_stroke(
                pos2(mx, my),
                mr + 2.0,
                Stroke::new(1.2_f32, p.warning),
            );
        }
    }

    (resp, marker_click)
}

/// 垂直均衡器推子
pub fn eq_fader(ui: &mut Ui, value: &mut f32, p: &Palette, height: f32) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(24.0, height), Sense::click_and_drag());
    let top = rect.top() + 6.0;
    let bottom = rect.bottom() - 6.0;
    let cx = rect.center().x;
    if resp.is_pointer_button_down_on() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((bottom - pos.y) / (bottom - top)).clamp(0.0, 1.0);
            let nv = -EQ_MAX_DB + t * 2.0 * EQ_MAX_DB;
            let nv = (nv * 2.0).round() / 2.0;
            if (nv - *value).abs() > 0.001 {
                *value = nv.clamp(-EQ_MAX_DB, EQ_MAX_DB);
                resp.mark_changed();
            }
        }
    }
    let painter = ui.painter();
    let track_w = 4.0;
    let track_rect = Rect::from_min_max(
        pos2(cx - track_w / 2.0, top),
        pos2(cx + track_w / 2.0, bottom),
    );
    painter.rect_filled(track_rect, CornerRadius::same(2), p.pressed);
    let zero_y = (top + bottom) / 2.0;
    let val_y = bottom - ((*value + EQ_MAX_DB) / (2.0 * EQ_MAX_DB)).clamp(0.0, 1.0) * (bottom - top);
    let fill_rect = Rect::from_min_max(
        pos2(cx - track_w / 2.0, val_y.min(zero_y)),
        pos2(cx + track_w / 2.0, val_y.max(zero_y)),
    );
    if fill_rect.height() > 0.5 {
        painter.rect_filled(fill_rect, CornerRadius::same(2), p.accent);
    }
    painter.line_segment(
        [pos2(cx - 5.0, zero_y), pos2(cx + 5.0, zero_y)],
        Stroke::new(1.0_f32, p.divider),
    );
    let hovered = resp.hovered() || resp.dragged();
    let handle = Rect::from_center_size(pos2(cx, val_y), vec2(15.0, 8.0));
    painter.rect_filled(
        handle,
        CornerRadius::same(3),
        if hovered { p.text } else { p.text_secondary },
    );
    painter.rect_stroke(
        handle,
        CornerRadius::same(3),
        Stroke::new(1.0_f32, if hovered { p.accent } else { p.border }),
        StrokeKind::Inside,
    );
    resp
}

/// 水平分隔线
pub fn hline(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0, p.divider);
}

/// Win11 风格开关钮（自绘，替代复选框）。返回 Response，切换时 changed() 为 true。
/// 在 `add_enabled_ui(false, ..)` 中会显示为灰色且不可点击。
pub fn toggle(ui: &mut Ui, value: &mut bool, label: &str, p: &Palette) -> Response {
    let enabled = ui.is_enabled();
    let font = FontId::proportional(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, p.text_secondary);
    let switch_w = 34.0;
    let switch_h = 18.0;
    let gap = if label.is_empty() { 0.0 } else { 7.0 };
    let w = switch_w + gap + galley.size().x;
    let (rect, mut resp) = ui.allocate_exact_size(vec2(w, 20.0), Sense::click());
    if enabled && resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    let hovered = enabled && resp.hovered();
    let painter = ui.painter();
    let track = Rect::from_min_size(
        pos2(rect.left(), rect.center().y - switch_h / 2.0),
        vec2(switch_w, switch_h),
    );
    let radius = CornerRadius::same((switch_h / 2.0) as u8);
    let (track_bg, track_border, knob_color) = if !enabled {
        (
            p.pressed.gamma_multiply(0.5),
            p.border.gamma_multiply(0.5),
            p.text_tertiary.gamma_multiply(0.7),
        )
    } else if *value {
        let bg = if hovered { p.accent_hover } else { p.accent };
        (bg, bg, p.accent_text)
    } else {
        let bg = if hovered { p.tile_hover } else { p.pressed };
        (bg, p.border, p.text_secondary)
    };
    painter.rect_filled(track, radius, track_bg);
    if !(*value && enabled) {
        painter.rect_stroke(
            track,
            radius,
            Stroke::new(1.0_f32, track_border),
            StrokeKind::Inside,
        );
    }
    let knob_r = switch_h / 2.0 - 3.0;
    let knob_x = if *value {
        track.right() - switch_h / 2.0
    } else {
        track.left() + switch_h / 2.0
    };
    painter.circle_filled(pos2(knob_x, track.center().y), knob_r, knob_color);
    if !label.is_empty() {
        let color = if enabled { p.text } else { p.text_tertiary };
        let clipped = painter.with_clip_rect(rect);
        clipped.galley(
            pos2(
                rect.left() + switch_w + gap,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            color,
        );
    }
    resp
}

/// 可精确输入的数值框（f32），点击即可键入数字
pub fn drag_f32(
    ui: &mut Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    speed: f32,
    suffix: &str,
    decimals: usize,
    width: f32,
) -> Response {
    ui.add_sized(
        vec2(width, 18.0),
        egui::DragValue::new(value)
            .range(range)
            .speed(speed)
            .suffix(suffix)
            .fixed_decimals(decimals),
    )
}

/// 可精确输入的数值框（f64），点击即可键入数字
pub fn drag_f64(
    ui: &mut Ui,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    speed: f64,
    suffix: &str,
    decimals: usize,
    width: f32,
) -> Response {
    ui.add_sized(
        vec2(width, 18.0),
        egui::DragValue::new(value)
            .range(range)
            .speed(speed)
            .suffix(suffix)
            .fixed_decimals(decimals),
    )
}

/// 均衡器频段数值框（小字号，支持精确输入）
pub fn band_drag(ui: &mut Ui, value: &mut f32, width: f32) -> Response {
    ui.scope(|ui| {
        // DragValue 内部使用 Button（按文本宽度 + padding 自适应）且最小宽度为 interact_size，
        // 因此必须同时收窄 interact_size、按钮内边距与文字字号，避免相邻输入框重叠
        ui.spacing_mut().interact_size = vec2(width, 16.0);
        ui.spacing_mut().button_padding = vec2(1.0, 1.0);
        ui.style_mut().drag_value_text_style = egui::TextStyle::Small;
        ui.style_mut()
            .text_styles
            .insert(egui::TextStyle::Small, FontId::proportional(8.5));
        ui.add_sized(
            vec2(width, 16.0),
            egui::DragValue::new(value)
                .range(-EQ_MAX_DB..=EQ_MAX_DB)
                .speed(0.5)
                .fixed_decimals(1),
        )
    })
    .inner
}

/// 格式化时间 mm:ss 或 h:mm:ss
pub fn fmt_time(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return "0:00".to_string();
    }
    let total = secs.round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// 格式化 dB 值
pub fn fmt_db(db: f32) -> String {
    if db.abs() < 0.05 {
        "0.0 dB".to_string()
    } else if db > 0.0 {
        format!("+{db:.1} dB")
    } else {
        format!("{db:.1} dB")
    }
}

/// 空状态提示
pub fn empty_state(ui: &mut Ui, icon: Icon, title: &str, desc: &str, p: &Palette) {
    ui.vertical_centered(|ui| {
        ui.add_space(28.0);
        let (rect, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 28.0, p.hover);
        paint_icon(ui.painter(), rect, icon, p.text_tertiary);
        ui.add_space(10.0);
        ui.label(egui::RichText::new(title).size(15.0).color(p.text_secondary));
        ui.add_space(2.0);
        ui.label(egui::RichText::new(desc).size(12.0).color(p.text_tertiary));
        ui.add_space(20.0);
    });
}
