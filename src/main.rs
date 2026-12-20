#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod controller;
mod model;
mod persist;

use eframe::egui;
use std::sync::Arc;

/// 加载中文字体（P3-M11：微软雅黑 UI index 1 + 粗体字族）
///
/// - `cjk`：常规字体，Windows 用 msyh.ttc 的 index 1（Microsoft YaHei UI），
///   比 index 0（标准版）字形更清晰；其它平台回退到系统中文字体。
/// - `cjk-bold`：粗体字体，Windows 用 msyhbd.ttc，供标题/强调真正加粗。
fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    // (路径, TTC index, 是否为粗体)
    let candidates: [(&str, u32, bool); 8] = [
        ("C:\\Windows\\Fonts\\msyh.ttc", 1, false),
        ("C:\\Windows\\Fonts\\msyh.ttf", 0, false),
        ("C:\\Windows\\Fonts\\simhei.ttf", 0, false),
        ("/System/Library/Fonts/PingFang.ttc", 0, false),
        ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 2, false),
        ("/usr/share/fonts/truetype/wqy/wqy-microhei.ttc", 0, false),
        ("C:\\Windows\\Fonts\\msyhbd.ttc", 0, true),
        ("/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc", 2, true),
    ];
    let mut has_regular = false;
    for (path, index, is_bold) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fd = egui::FontData::from_owned(bytes);
            fd.index = index;
            if is_bold {
                // 粗体作为独立 font family，供标题/强调使用
                fonts.font_data.insert("cjk-bold".into(), Arc::new(fd));
                let bold_family = egui::FontFamily::Name("cjk-bold".into());
                fonts.families.insert(bold_family, vec!["cjk-bold".into()]);
            } else {
                fonts.font_data.insert("cjk".into(), Arc::new(fd));
                if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                    fam.insert(0, "cjk".into());
                }
                if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                    fam.push("cjk".into());
                }
                has_regular = true;
            }
        }
    }
    let _ = has_regular;
    ctx.set_fonts(fonts);
}

fn main() -> eframe::Result<()> {
    let saved = persist::load();
    let mut size = [1360.0f32, 860.0];
    let mut pos: Option<[f32; 2]> = None;
    if let Some([w, h]) = saved.settings.window_size {
        if w.is_finite() && h.is_finite() && w >= 1080.0 && h >= 680.0 && w <= 10000.0 && h <= 10000.0 {
            size = [w, h];
        }
    }
    if let Some([x, y]) = saved.settings.window_pos {
        if x.is_finite() && y.is_finite() && x > -10000.0 && y > -10000.0 && x < 20000.0 && y < 20000.0 {
            pos = Some([x, y]);
        }
    }
    let mut size_from_env = false;
    if let Ok(s) = std::env::var("MUSICLIST_WINDOW_SIZE") {
        let parts: Vec<&str> = s.split('x').collect();
        if parts.len() == 2 {
            if let (Ok(w), Ok(h)) = (parts[0].parse::<f32>(), parts[1].parse::<f32>()) {
                size = [w, h];
                size_from_env = true;
            }
        }
    }
    // 最小窗口尺寸（P3-M11：可用环境变量覆盖以验证窄窗口折叠布局）
    let mut min_size = [1080.0f32, 680.0];
    if let Ok(s) = std::env::var("MUSICLIST_MIN_SIZE") {
        let parts: Vec<&str> = s.split('x').collect();
        if parts.len() == 2 {
            if let (Ok(w), Ok(h)) = (parts[0].parse::<f32>(), parts[1].parse::<f32>()) {
                if w >= 320.0 && h >= 240.0 {
                    min_size = [w, h];
                }
            }
        }
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(size)
        .with_min_inner_size(min_size)
        .with_title("MusicList — 音乐节目排歌台")
        .with_app_id("musiclist");
    if !size_from_env {
        if let Some([x, y]) = pos {
            viewport = viewport.with_position([x, y]);
        }
        if saved.settings.window_maximized {
            viewport = viewport.with_maximized(true);
        }
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "MusicList",
        options,
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            Ok(Box::new(app::MusicListApp::new(cc)))
        }),
    )
}
