//! 首页：模式入口与最近项目

use crate::app::i18n::trf;
use crate::app::i18n::tr;
use crate::app::theme::Palette;
use crate::app::widgets::*;
use crate::app::{MusicListApp, NewProjectDialog, NewProjectMode, OpenProjectDialog};
use crate::model::{AppMode, ProjectStorage};
use egui::{
    pos2, vec2, Align2, CornerRadius, FontId, Frame, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
};

fn home_mode_card(
    ui: &mut Ui,
    p: &Palette,
    w: f32,
    icon: Icon,
    title: &str,
    tag: &str,
    desc: &str,
    action: &str,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 182.0), Sense::click());
    let painter = ui.painter();
    let bg = if resp.hovered() { p.tile_hover } else { p.card_bg };
    painter.rect_filled(rect, CornerRadius::same(10), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(if resp.hovered() { 1.5_f32 } else { 1.0_f32 }, if resp.hovered() { p.accent } else { p.border }),
        StrokeKind::Inside,
    );
    let icon_rect = Rect::from_min_size(pos2(rect.left() + 16.0, rect.top() + 16.0), vec2(36.0, 36.0));
    painter.circle_filled(icon_rect.center(), 18.0, p.selection);
    paint_icon(painter, icon_rect.shrink(8.0), icon, p.accent);
    painter.text(
        pos2(rect.left() + 60.0, rect.top() + 24.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(17.0),
        p.text,
    );
    painter.text(
        pos2(rect.left() + 60.0, rect.top() + 45.0),
        Align2::LEFT_CENTER,
        tag,
        FontId::proportional(11.5),
        p.text_tertiary,
    );
    let desc_rect = Rect::from_min_max(
        pos2(rect.left() + 16.0, rect.top() + 64.0),
        pos2(rect.right() - 16.0, rect.bottom() - 34.0),
    );
    let clipped = painter.with_clip_rect(desc_rect);
    let g = clipped.layout(
        desc.to_string(),
        FontId::proportional(12.0),
        p.text_secondary,
        w - 32.0,
    );
    clipped.galley(desc_rect.left_top(), g, p.text_secondary);
    painter.text(
        pos2(rect.left() + 16.0, rect.bottom() - 18.0),
        Align2::LEFT_CENTER,
        action,
        FontId::proportional(12.5),
        p.accent,
    );
    painter.text(
        pos2(rect.right() - 16.0, rect.bottom() - 18.0),
        Align2::RIGHT_CENTER,
        "→",
        FontId::proportional(14.0),
        p.accent,
    );
    resp.clicked()
}

fn recent_project_row(
    ui: &mut Ui,
    p: &Palette,
    w: f32,
    name: &str,
    meta: &str,
    path: &str,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 56.0), Sense::click());
    let painter = ui.painter();
    let bg = if resp.hovered() {
        p.tile_hover
    } else {
        p.card_bg
    };
    painter.rect_filled(rect, CornerRadius::same(8), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, if resp.hovered() { p.accent } else { p.border }),
        StrokeKind::Inside,
    );
    paint_icon(
        painter,
        Rect::from_min_size(pos2(rect.left() + 14.0, rect.center().y - 9.0), vec2(18.0, 18.0)),
        Icon::Folder,
        p.accent,
    );
    let name_clip = Rect::from_min_max(
        pos2(rect.left() + 42.0, rect.top() + 4.0),
        pos2(rect.right() - 44.0, rect.top() + 30.0),
    );
    let np = painter.with_clip_rect(name_clip);
    let ng = np.layout_no_wrap(name.to_string(), FontId::proportional(14.0), p.text);
    np.galley(
        pos2(rect.left() + 42.0, rect.top() + 16.0 - ng.size().y / 2.0),
        ng,
        p.text,
    );
    let meta_clip = Rect::from_min_max(
        pos2(rect.left() + 42.0, rect.top() + 28.0),
        pos2(rect.right() - 44.0, rect.bottom() - 2.0),
    );
    let mp = painter.with_clip_rect(meta_clip);
    let mg = mp.layout_no_wrap(
        format!("{meta} · {path}"),
        FontId::proportional(11.5),
        p.text_tertiary,
    );
    mp.galley(
        pos2(rect.left() + 42.0, rect.top() + 39.0 - mg.size().y / 2.0),
        mg,
        p.text_tertiary,
    );
    painter.text(
        pos2(rect.right() - 18.0, rect.center().y),
        Align2::RIGHT_CENTER,
        "打开 →",
        FontId::proportional(12.0),
        p.accent,
    );
    resp.clicked()
}

impl MusicListApp {
    pub fn ui_home_mode(&mut self, ui: &mut Ui) {
        let p = self.p;
        let mut go_mode: Option<AppMode> = None;
        let mut open_recent: Option<u64> = None;
        let mut new_project = false;
        let mut open_project = false;

        let width = ui.available_width();
        let content_w = (width - 80.0).clamp(520.0, 960.0);
        let margin = ((width - content_w) / 2.0).max(20.0);

        egui::ScrollArea::vertical()
            .id_salt("home_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(26.0);
                ui.horizontal(|ui| {
                    ui.add_space(margin);
                    ui.vertical(|ui| {
                        ui.set_width(content_w);
                        // 标题
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
                            ui.painter()
                                .rect_filled(r, CornerRadius::same(12), p.accent);
                            paint_icon(ui.painter(), r.shrink(8.0), Icon::Music, p.accent_text);
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new("MusicList").size(26.0).strong().color(p.text));
                                ui.label(
                                    RichText::new(tr("音乐节目排歌台 · 本地音乐播放器"))
                                        .size(13.0)
                                        .color(p.text_secondary),
                                );
                            });
                        });
                        ui.add_space(22.0);
                        // 模式入口卡片
                        let card_w = ((content_w - 16.0) / 2.0).max(240.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 16.0;
                            if home_mode_card(
                                ui,
                                &p,
                                card_w,
                                Icon::Folder,
                                "项目模式",
                                "排歌 / 演出",
                                "按项目、节目组织播放列表与音效板；每首曲目可单独设置音量、区段、淡入淡出、均衡器与循环。",
                                "进入项目模式",
                            ) {
                                go_mode = Some(AppMode::Project);
                            }
                            if home_mode_card(
                                ui,
                                &p,
                                card_w,
                                Icon::Speaker,
                                "播放器模式",
                                "日常听歌",
                                "扫描本地音乐库，像普通播放器一样管理播放队列，同样支持单曲属性调节与音效混音。",
                                "进入播放器模式",
                            ) {
                                go_mode = Some(AppMode::Player);
                            }
                        });
                        ui.add_space(18.0);
                        // 快捷操作
                        ui.horizontal(|ui| {
                            if btn_primary(ui, &tr("＋ 新建项目"), &p).clicked() {
                                new_project = true;
                            }
                            if btn(ui, &tr("打开项目…"), &p).clicked() {
                                open_project = true;
                            }
                        });
                        ui.add_space(20.0);
                        // 最近项目
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr("最近项目")).size(15.0).strong().color(p.text));
                            ui.label(
                                RichText::new(trf("共 {} 个项目", &[&self.data.projects.len()]))
                                    .size(11.5)
                                    .color(p.text_tertiary),
                            );
                        });
                        ui.add_space(8.0);
                        let mut shown: Vec<u64> = self
                            .data
                            .settings
                            .recent_projects
                            .iter()
                            .copied()
                            .filter(|id| self.data.project(*id).is_some())
                            .collect();
                        for proj in &self.data.projects {
                            if !shown.contains(&proj.id) {
                                shown.push(proj.id);
                            }
                        }
                        if shown.is_empty() {
                            Frame::new()
                                .fill(p.card_bg)
                                .stroke(Stroke::new(1.0_f32, p.border))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(egui::Margin::symmetric(16, 16))
                                .show(ui, |ui| {
                                    ui.set_width(content_w - 34.0);
                                    ui.label(
                                        RichText::new(tr("还没有项目")).size(13.5).color(p.text_secondary),
                                    );
                                    ui.add_space(2.0);
                                    ui.label(
                                        RichText::new(
                                            "点击上方「新建项目」选择存储位置创建项目，或「打开项目」打开已有的项目文件 / 文件夹。",
                                        )
                                        .size(12.0)
                                        .color(p.text_tertiary),
                                    );
                                });
                        } else {
                            for id in shown.into_iter().take(6) {
                                let Some(proj) = self.data.project(id).cloned() else {
                                    continue;
                                };
                                let desc = match &proj.storage {
                                    ProjectStorage::File { path } => {
                                        format!("引用模式 · {path}")
                                    }
                                    ProjectStorage::Folder { dir } => {
                                        format!("复制模式 · {dir}")
                                    }
                                    ProjectStorage::Internal => "内置存储".to_string(),
                                };
                                let tracks: usize =
                                    proj.programs.iter().map(|g| g.playlist.len()).sum();
                                let sfx: usize =
                                    proj.programs.iter().map(|g| g.soundboard.len()).sum();
                                let meta = format!(
                                    "{} 个节目 · {} 首曲目 · {} 个音效",
                                    proj.programs.len(),
                                    tracks,
                                    sfx
                                );
                                if recent_project_row(
                                    ui,
                                    &p,
                                    content_w,
                                    &proj.name,
                                    &meta,
                                    &desc,
                                ) {
                                    open_recent = Some(id);
                                }
                                ui.add_space(6.0);
                            }
                        }
                        ui.add_space(24.0);
                    });
                });
                ui.add_space(20.0);
                scroll_bottom_pad(ui);
            });

        if let Some(m) = go_mode {
            self.switch_mode(m);
        }
        if let Some(id) = open_recent {
            self.select_project(id);
            if self.mode != AppMode::Project {
                self.switch_mode(AppMode::Project);
            }
            self.record_recent_project(id);
        }
        if new_project {
            self.new_project = Some(NewProjectDialog {
                name: String::new(),
                mode: NewProjectMode::File,
                path: String::new(),
                error: None,
            });
        }
        if open_project {
            self.open_project = Some(OpenProjectDialog { error: None });
        }
    }
}
