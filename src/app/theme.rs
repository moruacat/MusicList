//! 主题配色：参考 rustyfiles 的 Ink 蓝黑主题（深色）/ 纸白（浅色）

use crate::model::ThemeMode;
use egui::{Color32, Context, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Visuals};

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub window_bg: Color32,
    pub sidebar_bg: Color32,
    pub content_bg: Color32,
    pub card_bg: Color32,
    pub bar_bg: Color32,
    pub tile_bg: Color32,
    pub tile_hover: Color32,
    pub border: Color32,
    pub divider: Color32,
    pub text: Color32,
    pub text_secondary: Color32,
    pub text_tertiary: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_text: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    pub selection: Color32,
    pub selection_border: Color32,
    pub tab_active: Color32,
    pub danger: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub input_bg: Color32,
}

fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn ca(hex: u32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, alpha)
}

pub fn palette(mode: ThemeMode) -> Palette {
    match mode {
        ThemeMode::Dark => Palette {
            dark: true,
            window_bg: c(0x12151C),
            sidebar_bg: c(0x12151C),
            content_bg: c(0x0E1117),
            card_bg: c(0x1A1F29),
            bar_bg: c(0x12151C),
            tile_bg: c(0x1A1F29),
            tile_hover: c(0x232A37),
            border: ca(0x9DB4FF, 0x26),
            divider: ca(0x9DB4FF, 0x18),
            text: c(0xE3E8F2),
            text_secondary: c(0xA6B0C3),
            text_tertiary: c(0x7A859A),
            accent: c(0x6E9BFF),
            accent_hover: c(0x8FB3FF),
            accent_text: c(0x06122E),
            hover: ca(0x9DB4FF, 0x12),
            pressed: ca(0x9DB4FF, 0x22),
            selection: ca(0x6E9BFF, 0x3D),
            selection_border: c(0x6E9BFF),
            tab_active: c(0x0E1117),
            danger: c(0xFF7A85),
            success: c(0x4ADE80),
            warning: c(0xFBBF24),
            input_bg: c(0x0B0E14),
        },
        ThemeMode::Light => Palette {
            dark: false,
            window_bg: c(0xECEFF5),
            sidebar_bg: c(0xE3E7EF),
            content_bg: c(0xF7F8FB),
            card_bg: c(0xFFFFFF),
            bar_bg: c(0xECEFF5),
            tile_bg: c(0xFFFFFF),
            tile_hover: c(0xD9DFEA),
            border: ca(0x1B2A4A, 0x33),
            divider: ca(0x1B2A4A, 0x22),
            text: c(0x141A26),
            text_secondary: c(0x445069),
            text_tertiary: c(0x5A6680),
            accent: c(0x2D5BD7),
            accent_hover: c(0x2449B8),
            accent_text: c(0xFFFFFF),
            hover: ca(0x141A26, 0x0D),
            pressed: ca(0x141A26, 0x1A),
            selection: ca(0x2D5BD7, 0x26),
            selection_border: c(0x2D5BD7),
            tab_active: c(0xF7F8FB),
            danger: c(0xB3261E),
            success: c(0x16A34A),
            warning: c(0xD97706),
            input_bg: c(0xEEF1F6),
        },
    }
}

/// 应用主题到 egui 样式
pub fn apply(ctx: &Context, mode: ThemeMode) -> Palette {
    let p = palette(mode);
    let mut style = (*ctx.style()).clone();
    let mut v = if p.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.panel_fill = p.window_bg;
    v.window_fill = p.card_bg;
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.extreme_bg_color = p.input_bg;
    v.faint_bg_color = p.card_bg;
    v.code_bg_color = p.tile_bg;
    v.selection.bg_fill = p.selection;
    v.selection.stroke = Stroke::new(1.0_f32, p.selection_border);
    v.hyperlink_color = p.accent;
    v.warn_fg_color = p.warning;
    v.error_fg_color = p.danger;
    v.text_cursor.stroke = Stroke::new(1.5_f32, p.accent);
    v.popup_shadow.color = Color32::from_black_alpha(if p.dark { 110 } else { 50 });
    v.window_shadow.color = Color32::from_black_alpha(if p.dark { 120 } else { 60 });

    let r = CornerRadius::same(6);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.card_bg;
    w.noninteractive.weak_bg_fill = p.card_bg;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.divider);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.noninteractive.corner_radius = r;

    w.inactive.bg_fill = p.tile_bg;
    w.inactive.weak_bg_fill = p.tile_bg;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    w.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.inactive.corner_radius = r;

    w.hovered.bg_fill = p.tile_hover;
    w.hovered.weak_bg_fill = p.tile_hover;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, p.border);
    w.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.hovered.corner_radius = r;

    w.active.bg_fill = p.pressed;
    w.active.weak_bg_fill = p.pressed;
    w.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    w.active.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.active.corner_radius = r;

    w.open.bg_fill = p.tile_hover;
    w.open.weak_bg_fill = p.tile_hover;
    w.open.bg_stroke = Stroke::new(1.0_f32, p.border);
    w.open.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.open.corner_radius = r;

    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = 28.0;
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.floating = true;
    style.spacing.scroll.bar_inner_margin = 4.0;
    style.spacing.menu_margin = egui::Margin::same(6);
    style.spacing.window_margin = egui::Margin::same(12);
    style.text_styles = [
        (TextStyle::Heading, FontId::new(19.0, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(13.5, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(11.5, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
    ]
    .into();
    ctx.set_style(style);
    p
}
