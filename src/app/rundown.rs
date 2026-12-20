//! 节目单导入导出（P1-3.5）
//!
//! - JSON：节目单完整快照（曲目顺序、区段、增益、淡入淡出、标记、音效槽位与触发模式），
//!   可原样重新导入（文件名 .rundown.json）。
//! - CSV：一行一个曲目/音效的可读表格（Excel 可打开），导入时按 CSV 重建曲目。
//! - cue 表：可打印 HTML（浏览器打开即可打印/导出 PDF），含分组、区段、标记与 cue 信息。
//!
//! 所有导出内容都来自 Program 及 TrackItem 的既有字段，不引入新的持久化模型。

use crate::app::i18n::trf;
use crate::model::{
    AutoNextMode, Program, SfxRoute, SfxTriggerMode, TrackItem, TrackMarker,
};
use std::path::Path;

const JSON_VERSION: u32 = 1;

/// 节目单导出格式
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RundownFormat {
    Json,
    Csv,
    CueHtml,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn csv_cell(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn fmt_time(t: f64) -> String {
    if t <= 0.0 {
        return "0:00".into();
    }
    let secs = t.round() as u64;
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// 导出为完整 JSON 快照（含版本与节目名）
pub fn export_json(prog: &Program) -> Result<String, String> {
    #[derive(serde::Serialize)]
    struct Envelope<'a> {
        format: &'static str,
        version: u32,
        name: &'a str,
        program: &'a Program,
    }
    serde_json::to_string_pretty(&Envelope {
        format: "musiclist-rundown",
        version: JSON_VERSION,
        name: &prog.name,
        program: prog,
    })
    .map_err(|e| e.to_string())
}

/// 从 JSON 快照解析节目单；兼容直接保存的 Program 对象
pub fn import_json(text: &str) -> Result<Program, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("JSON 解析失败：{e}"))?;
    let prog_value = value.get("program").unwrap_or(&value);
    serde_json::from_value::<Program>(prog_value.clone())
        .map_err(|e| format!("节目单字段不完整：{e}"))
}

fn markers_text(t: &TrackItem) -> String {
    t.markers
        .iter()
        .map(|m| {
            if m.name.trim().is_empty() {
                fmt_time(m.time)
            } else {
                format!("{} {}", fmt_time(m.time), m.name.trim())
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn auto_next_text(t: &TrackItem) -> &'static str {
    match t.auto_next_mode_effective() {
        AutoNextMode::Inherit => "跟随上级",
        AutoNextMode::ManualOn => "手动开",
        AutoNextMode::ManualOff => "手动关",
    }
}

fn sfx_trigger_text(t: &TrackItem) -> &'static str {
    match t.effective_sfx_trigger() {
        SfxTriggerMode::Once => "一次性",
        SfxTriggerMode::Loop => "循环",
        SfxTriggerMode::Hold => "保持",
        SfxTriggerMode::Toggle => "切换",
        SfxTriggerMode::StopOthers => "停止其他",
        SfxTriggerMode::FadeStop => "淡出停止",
    }
}

fn sfx_route_text(t: &TrackItem) -> &'static str {
    match t.sfx_route {
        SfxRoute::Sfx => "音效",
        SfxRoute::Music => "音乐",
    }
}

/// 导出为 CSV（表头固定，便于 Excel 打开与回读）
pub fn export_csv(prog: &Program) -> String {
    let mut out = String::new();
    out.push_str("类型,序号,标题,文件名,组ID,时长,起点,终点,增益dB,淡入,淡出,循环,重复,自动下一首,标记,音效槽位,触发模式,路由,颜色,备注,绑定\n");
    for (i, t) in prog.playlist.iter().enumerate() {
        out.push_str(&row_csv("音乐", i + 1, t, None));
    }
    for (i, t) in prog.soundboard.iter().enumerate() {
        out.push_str(&row_csv("音效", i + 1, t, Some(i)));
    }
    out
}

fn row_csv(kind: &str, index: usize, t: &TrackItem, sfx_slot: Option<usize>) -> String {
    let cells = [
        kind.to_string(),
        index.to_string(),
        t.title.clone(),
        t.path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| t.path.to_string_lossy().into_owned()),
        t.group_id.map(|g| g.to_string()).unwrap_or_default(),
        t.duration.map(|d| format!("{d:.3}")).unwrap_or_default(),
        format!("{:.3}", t.start_time),
        t.end_time.map(|d| format!("{d:.3}")).unwrap_or_default(),
        format!("{:.1}", t.gain_db),
        format!("{:.2}", t.fade_in),
        format!("{:.2}", t.fade_out),
        if t.loop_track { "是" } else { "否" }.into(),
        t.repeat_count.to_string(),
        auto_next_text(t).into(),
        markers_text(t),
        sfx_slot
            .or(t.soundboard_slot)
            .map(|s| s.to_string())
            .unwrap_or_default(),
        if kind == "音效" { sfx_trigger_text(t).into() } else { String::new() },
        if kind == "音效" { sfx_route_text(t).into() } else { String::new() },
        format!("{:?}", t.cue_color),
        t.cue_notes.clone(),
        t.hotkey.clone().unwrap_or_default(),
    ];
    cells
        .iter()
        .map(|c| csv_cell(c))
        .collect::<Vec<_>>()
        .join(",")
        + "\n"
}

/// 解析 CSV 单元格（支持引号、逗号与双引号转义）
fn parse_csv_line(line: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut in_quote = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quote {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    in_quote = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' {
            in_quote = true;
        } else if c == ',' {
            cells.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    cells.push(cur);
    cells
}

fn parse_f64(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() {
        None
    } else {
        s.parse::<f64>().ok()
    }
}

fn parse_markers(s: &str) -> Vec<TrackMarker> {
    s.split(';')
        .filter_map(|part| {
            let part = part.trim();
            if part.is_empty() {
                return None;
            }
            let mut it = part.splitn(2, char::is_whitespace);
            let time = it.next().and_then(parse_f64)?;
            let name = it.next().unwrap_or("").trim().to_string();
            Some(TrackMarker { time, name })
        })
        .collect()
}

fn parse_trigger(s: &str) -> SfxTriggerMode {
    match s.trim() {
        "循环" => SfxTriggerMode::Loop,
        "保持" => SfxTriggerMode::Hold,
        "切换" => SfxTriggerMode::Toggle,
        "停止其他" => SfxTriggerMode::StopOthers,
        "淡出停止" => SfxTriggerMode::FadeStop,
        _ => SfxTriggerMode::Once,
    }
}

/// 从 CSV 导入节目单（只重建曲目/音效属性；路径仅保留文件名，导入后提示重链）
pub fn import_csv(text: &str, name: &str) -> Result<Program, String> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let header = lines.next().ok_or("CSV 为空")?;
    if !header.starts_with("类型,序号,标题") {
        return Err("CSV 表头不匹配（需要「类型,序号,标题…」）".into());
    }
    let mut prog = Program::new(0, name.to_string());
    let mut next_id = 1u64;
    for line in lines {
        let c = parse_csv_line(line);
        if c.len() < 7 {
            continue;
        }
        let kind = c[0].trim();
        if kind != "音乐" && kind != "音效" {
            continue;
        }
        let mut t = TrackItem::new(next_id, Path::new(c[3].trim()).to_path_buf());
        next_id += 1;
        t.title = c[2].trim().to_string();
        t.duration = parse_f64(&c[5]);
        t.start_time = parse_f64(&c[6]).unwrap_or(0.0);
        t.end_time = parse_f64(c.get(7).map(String::as_str).unwrap_or(""));
        t.gain_db = parse_f64(c.get(8).map(String::as_str).unwrap_or("")).unwrap_or(0.0) as f32;
        t.fade_in = parse_f64(c.get(9).map(String::as_str).unwrap_or("")).unwrap_or(0.0);
        t.fade_out = parse_f64(c.get(10).map(String::as_str).unwrap_or("")).unwrap_or(0.0);
        t.loop_track = c.get(11).map(|s| s.trim() == "是").unwrap_or(false);
        t.repeat_count = c
            .get(12)
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(1)
            .max(1);
        t.auto_next_mode = match c.get(13).map(String::as_str).unwrap_or("") {
            "手动开" => Some(AutoNextMode::ManualOn),
            "手动关" => Some(AutoNextMode::ManualOff),
            _ => Some(AutoNextMode::Inherit),
        };
        t.markers = parse_markers(c.get(14).map(String::as_str).unwrap_or(""));
        if let Some(slot) = c
            .get(15)
            .and_then(|s| s.trim().parse::<usize>().ok())
        {
            t.soundboard_slot = Some(slot);
        }
        if kind == "音效" {
            t.sfx_trigger = parse_trigger(c.get(16).map(String::as_str).unwrap_or(""));
            t.sfx_route = if c.get(17).map(|s| s.trim()) == Some("音乐") {
                SfxRoute::Music
            } else {
                SfxRoute::Sfx
            };
        }
        t.cue_notes = c.get(19).cloned().unwrap_or_default();
        t.hotkey = c
            .get(20)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        if kind == "音效" {
            prog.soundboard.push(t);
        } else {
            prog.playlist.push(t);
        }
    }
    if prog.playlist.is_empty() && prog.soundboard.is_empty() {
        return Err("CSV 中没有可导入的曲目".into());
    }
    Ok(prog)
}

/// 导出可打印 cue 表（HTML，浏览器打开后可直接打印）
pub fn export_cue_html(prog: &Program) -> String {
    let mut out = String::new();
    out.push_str("<!DOCTYPE html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\">");
    out.push_str("<title>节目单 - ");
    out.push_str(&esc(&prog.name));
    out.push_str("</title><style>");
    out.push_str("body{font-family:'Microsoft YaHei',sans-serif;margin:32px;color:#222}");
    out.push_str("h1{font-size:24px;margin:0 0 8px}h2{font-size:16px;margin:24px 0 8px;border-bottom:2px solid #444;padding-bottom:4px}");
    out.push_str("table{border-collapse:collapse;width:100%;font-size:12px}th,td{border:1px solid #bbb;padding:6px 8px;text-align:left;vertical-align:top}");
    out.push_str("th{background:#eee}.num{width:36px;text-align:center}.time{white-space:nowrap}.cue{background:#fffbe6}");
    out.push_str("@media print{body{margin:12mm;font-size:10px}table{font-size:9px}th,td{padding:3px 5px}}");
    out.push_str("</style></head><body>");
    out.push_str(&trf("<h1>节目单 · {}</h1>", &[&esc(&prog.name)]));
    out.push_str(&format!(
        "<p>曲目 {} 首 · 音效 {} 条 · 音乐组 {} 个</p>",
        prog.playlist.len(),
        prog.soundboard.len(),
        prog.groups.len()
    ));

    if !prog.playlist.is_empty() {
        out.push_str("<h2>音乐播放列表</h2><table><tr><th>#</th><th>标题</th><th>时长</th><th>区段</th><th>增益</th><th>淡入/淡出</th><th>自动</th><th>标记 / 备注</th></tr>");
        for (i, t) in prog.playlist.iter().enumerate() {
            let group = prog
                .groups
                .iter()
                .find(|g| Some(g.id) == t.group_id)
                .map(|g| g.name.as_str())
                .unwrap_or("");
            out.push_str(&format!(
                "<tr><td class='num'>{}</td><td>{}{}</td><td class='time'>{}</td><td class='time'>{} – {}</td><td>{:.1} dB</td><td>{:.1} / {:.1} s</td><td>{}</td><td>{}{}</td></tr>",
                i + 1,
                esc(&t.title),
                if group.is_empty() {
                    String::new()
                } else {
                    format!(" <small>[{}]</small>", esc(group))
                },
                t.duration.map(fmt_time).unwrap_or_else(|| "—".into()),
                fmt_time(t.start_time),
                t.end_time.map(fmt_time).unwrap_or_else(|| "结尾".into()),
                t.gain_db,
                t.fade_in,
                t.fade_out,
                auto_next_text(t),
                esc(&markers_text(t)),
                if t.cue_notes.is_empty() {
                    String::new()
                } else {
                    format!("<br><small>{}</small>", esc(&t.cue_notes))
                },
            ));
        }
        out.push_str("</table>");
    }

    if !prog.soundboard.is_empty() {
        out.push_str("<h2>音效 Cue 表</h2><table><tr><th>格</th><th>标题</th><th>触发</th><th>路由</th><th>增益</th><th>时长</th><th>备注 / 标记</th></tr>");
        for (i, t) in prog.soundboard.iter().enumerate() {
            let slot = t.soundboard_slot.unwrap_or(i) + 1;
            out.push_str(&format!(
                "<tr class='cue'><td class='num'>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{:.1} dB</td><td class='time'>{}</td><td>{}{}</td></tr>",
                slot,
                esc(&t.title),
                sfx_trigger_text(t),
                sfx_route_text(t),
                t.gain_db,
                t.duration.map(fmt_time).unwrap_or_else(|| "—".into()),
                esc(&t.cue_notes),
                if t.markers.is_empty() {
                    String::new()
                } else {
                    format!("<br><small>{}</small>", esc(&markers_text(t)))
                },
            ));
        }
        out.push_str("</table>");
    }

    out.push_str("</body></html>");
    out
}

/// 根据扩展名选择导入格式
pub fn import_auto(path: &Path) -> Result<Program, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("读取文件失败：{e}"))?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "csv" => import_csv(&text, path.file_stem().unwrap_or_default().to_string_lossy().as_ref()),
        _ => import_json(&text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{CueColor, TrackEqMode};
    use std::path::PathBuf;

    fn sample() -> Program {
        let mut p = Program::new(1, "测试节目".into());
        let mut a = TrackItem::new(10, PathBuf::from("a.mp3"));
        a.title = "开场曲".into();
        a.duration = Some(12.5);
        a.start_time = 2.0;
        a.end_time = Some(9.0);
        a.gain_db = -3.0;
        a.fade_in = 0.5;
        a.fade_out = 1.0;
        a.markers = vec![TrackMarker { time: 3.5, name: "副歌".into() }];
        a.eq_mode = TrackEqMode::Override;
        p.playlist.push(a);
        let mut s = TrackItem::new(11, PathBuf::from("b.wav"));
        s.title = "掌声".into();
        s.sfx_trigger = SfxTriggerMode::Loop;
        s.sfx_route = SfxRoute::Music;
        s.cue_color = CueColor::Red;
        s.cue_notes = "主持人上台".into();
        s.soundboard_slot = Some(0);
        p.soundboard.push(s);
        p
    }

    #[test]
    fn json_roundtrip_keeps_rundown_fields() {
        let p = sample();
        let json = export_json(&p).unwrap();
        let back = import_json(&json).unwrap();
        assert_eq!(back.name, p.name);
        assert_eq!(back.playlist.len(), 1);
        assert_eq!(back.playlist[0].start_time, 2.0);
        assert_eq!(back.playlist[0].end_time, Some(9.0));
        assert_eq!(back.playlist[0].markers[0].name, "副歌");
        assert_eq!(back.soundboard[0].sfx_trigger, SfxTriggerMode::Loop);
        assert_eq!(back.soundboard[0].sfx_route, SfxRoute::Music);
    }

    #[test]
    fn csv_roundtrip_keeps_core_fields() {
        let p = sample();
        let csv = export_csv(&p);
        let back = import_csv(&csv, "导入节目").unwrap();
        assert_eq!(back.name, "导入节目");
        assert_eq!(back.playlist.len(), 1);
        assert_eq!(back.playlist[0].title, "开场曲");
        assert!((back.playlist[0].gain_db + 3.0).abs() < 1e-5);
        assert_eq!(back.soundboard[0].sfx_trigger, SfxTriggerMode::Loop);
        assert_eq!(back.soundboard[0].sfx_route, SfxRoute::Music);
        assert_eq!(back.soundboard[0].markers.len(), 0);
    }

    #[test]
    fn cue_html_contains_groups_and_cues() {
        let p = sample();
        let html = export_cue_html(&p);
        assert!(html.contains("开场曲"));
        assert!(html.contains("副歌"));
        assert!(html.contains("主持人上台"));
        assert!(html.contains("切换") || html.contains("循环"));
    }
}
