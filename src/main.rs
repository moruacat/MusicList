#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod controller;
mod model;
mod persist;

use eframe::egui;
use std::sync::Arc;

/// 加载中文字体（优先微软雅黑，回退到黑体 / 系统字体）
fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let candidates: [(&str, u32); 6] = [
        ("C:\\Windows\\Fonts\\msyh.ttc", 0),
        ("C:\\Windows\\Fonts\\msyh.ttf", 0),
        ("C:\\Windows\\Fonts\\simhei.ttf", 0),
        ("/System/Library/Fonts/PingFang.ttc", 0),
        ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 2),
        ("/usr/share/fonts/truetype/wqy/wqy-microhei.ttc", 0),
    ];
    for (path, index) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fd = egui::FontData::from_owned(bytes);
            fd.index = index;
            fonts.font_data.insert("cjk".into(), Arc::new(fd));
            if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                fam.insert(0, "cjk".into());
            }
            if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                fam.push("cjk".into());
            }
            break;
        }
    }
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
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(size)
        .with_min_inner_size([1080.0, 680.0])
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
