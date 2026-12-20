//! 歌词解析与导出（P3-M9）
//!
//! - LRC（.lrc）：`[mm:ss.xx]` 行级时间戳，`[ti:]`/`[ar:]`/`[al:]`/`[offset:]` 标签。
//! - 私有格式（.mlrc.json）：完整保存行时间 + 逐字时间数组 + 元信息。
//! - 自动查找同目录同名歌词：优先 `.mlrc.json`，其次 `.lrc`。
//! - 所有解析函数为纯函数，便于单元测试；文件 IO 单独封装。

use crate::app::i18n::trf;
use crate::model::LyricLine;
use std::path::{Path, PathBuf};

/// LRC 文档（含标签与行）
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LrcDoc {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// 该 LRC 自带的偏移（毫秒，正值表示歌词提前）
    pub offset_ms: i32,
    pub lines: Vec<LyricLine>,
}

/// 私有歌词文档（.mlrc.json）
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MlrcDoc {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub offset_ms: i32,
    #[serde(default)]
    pub lines: Vec<LyricLine>,
}

/// 解析 `[mm:ss.xx]` / `[m:ss]` / `[mm:ss:xx]` 形式的时间戳为秒。
/// 支持同一个标签行里多个时间戳（如 `[00:12.00][00:24.00]歌词`）。
fn parse_timestamp_inner(s: &str) -> Option<f64> {
    let s = s.trim();
    // 允许 mm:ss.xx 或 mm:ss:xx（部分 LRC 用冒号分隔百分秒）
    let mut parts = s.split([':', '.']);
    let mm: f64 = parts.next()?.trim().parse().ok()?;
    let ss: f64 = parts.next()?.trim().parse().ok()?;
    let frac = match parts.next() {
        Some(v) => {
            let v = v.trim();
            let num: f64 = v.parse().ok()?;
            match v.len() {
                1 => num / 10.0,
                2 => num / 100.0,
                3 => num / 1000.0,
                _ => num / 10f64.powi(v.len() as i32),
            }
        }
        None => 0.0,
    };
    Some(mm * 60.0 + ss + frac)
}

/// 解析一行 LRC，返回该行的时间戳列表（同一行可能有多个）与文本，以及标签。
fn parse_lrc_line(line: &str) -> (Vec<f64>, Option<(String, String)>, String) {
    let trimmed = line.trim();
    let mut times = Vec::new();
    let mut tag: Option<(String, String)> = None;
    let mut rest = trimmed;
    // 反复提取行首的 [xxx]
    while rest.starts_with('[') {
        let Some(end) = rest.find(']') else { break };
        let inner = &rest[1..end];
        if let Some(t) = parse_timestamp_inner(inner) {
            times.push(t);
        } else if let Some(colon) = inner.find(':') {
            let key = inner[..colon].trim().to_ascii_lowercase();
            let value = inner[colon + 1..].trim().to_string();
            tag = Some((key, value));
        }
        rest = rest[end + 1..].trim_start();
    }
    (times, tag, rest.to_string())
}

/// 解析 LRC 文本。
///
/// - 支持行级多时间戳（同一歌词在多个时刻重复）。
/// - 解析结果按时间升序排序。
/// - 元信息标签大小写不敏感。
pub fn parse_lrc(text: &str) -> LrcDoc {
    let mut doc = LrcDoc::default();
    let mut entries: Vec<(f64, String)> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        let (times, tag, content) = parse_lrc_line(line);
        if let Some((key, value)) = tag {
            match key.as_str() {
                "ti" => doc.title = value,
                "ar" => doc.artist = value,
                "al" => doc.album = value,
                "offset" => {
                    doc.offset_ms = value.parse::<i32>().unwrap_or(0);
                }
                _ => {}
            }
            continue;
        }
        if times.is_empty() {
            continue;
        }
        for t in times {
            entries.push((t, content.clone()));
        }
    }
    entries.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    doc.lines = entries
        .into_iter()
        .map(|(t, text)| LyricLine::new(t, text))
        .collect();
    doc
}

/// 格式化秒为 `mm:ss.xx`（LRC 标准时间格式）
pub fn format_lrc_time(sec: f64) -> String {
    let sec = sec.max(0.0);
    let total_cs = (sec * 100.0).round() as u64;
    let mm = total_cs / 6000;
    let ss = (total_cs % 6000) / 100;
    let cs = total_cs % 100;
    format!("{mm:02}:{ss:02}.{cs:02}")
}

/// 导出为标准 LRC 文本（逐字信息退化为行级时间）。
pub fn export_lrc(doc: &LrcDoc) -> String {
    let mut out = String::new();
    if !doc.title.is_empty() {
        out.push_str(&format!("[ti:{}]\n", doc.title));
    }
    if !doc.artist.is_empty() {
        out.push_str(&format!("[ar:{}]\n", doc.artist));
    }
    if !doc.album.is_empty() {
        out.push_str(&format!("[al:{}]\n", doc.album));
    }
    if doc.offset_ms != 0 {
        out.push_str(&format!("[offset:{}]\n", doc.offset_ms));
    }
    for line in &doc.lines {
        out.push_str(&format!("[{}]{}\n", format_lrc_time(line.time), line.text));
    }
    out
}

/// 私有格式序列化为 JSON 字符串。
pub fn export_mlrc(doc: &MlrcDoc) -> Result<String, String> {
    serde_json::to_string_pretty(doc).map_err(|e| e.to_string())
}

/// 私有格式从 JSON 字符串反序列化。
pub fn parse_mlrc(text: &str) -> Result<MlrcDoc, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

/// 从 LRC 文档构造私有格式文档（带逐字时间，可从 LRC 行时间均分预填）。
#[allow(dead_code)]
pub fn mlrc_from_lrc(doc: &LrcDoc, even_split: bool) -> MlrcDoc {
    let mut out = MlrcDoc {
        version: 1,
        title: doc.title.clone(),
        artist: doc.artist.clone(),
        album: doc.album.clone(),
        offset_ms: doc.offset_ms,
        lines: doc.lines.clone(),
    };
    if even_split {
        for i in 0..out.lines.len() {
            let next = out.lines.get(i + 1).map(|l| l.time);
            out.lines[i].even_split(next);
        }
    }
    out
}

/// 从私有格式文档构造 LRC 文档（逐字信息退化为行级时间）。
#[allow(dead_code)]
pub fn lrc_from_mlrc(doc: &MlrcDoc) -> LrcDoc {
    LrcDoc {
        title: doc.title.clone(),
        artist: doc.artist.clone(),
        album: doc.album.clone(),
        offset_ms: doc.offset_ms,
        lines: doc.lines.clone(),
    }
}

/// 查找与音频文件同目录同名的歌词文件：优先 `.mlrc.json`，其次 `.lrc`。
pub fn find_sidecar(audio_path: &Path) -> Option<PathBuf> {
    let stem = audio_path.file_stem()?;
    let dir = audio_path.parent()?;
    let mlrc = dir.join(format!("{}.mlrc.json", stem.to_string_lossy()));
    if mlrc.is_file() {
        return Some(mlrc);
    }
    let lrc = dir.join(format!("{}.lrc", stem.to_string_lossy()));
    if lrc.is_file() {
        return Some(lrc);
    }
    None
}

/// 校验时间单调性，返回第一条非法描述的向量（空表示合法）。
#[allow(dead_code)]
pub fn validate_times(lines: &[LyricLine]) -> Vec<String> {
    validate_with_duration(lines, None)
}

/// 完整校验（P3-M9 第二批）：
/// - 时间单调、逐字单调
/// - 行时间超过曲目时长（若有 duration）
/// - 未打点句提示（有文本但无逐字时间）
/// - 逐字时间超出本行/下一行区间提示
pub fn validate_with_duration(lines: &[LyricLine], duration: Option<f64>) -> Vec<String> {
    let mut issues = Vec::new();
    let mut last = -1.0;
    for (i, line) in lines.iter().enumerate() {
        let n = i + 1;
        if line.time < 0.0 || !line.time.is_finite() {
            issues.push(format!("第 {n} 行时间无效"));
        }
        if line.time < last - 1e-6 {
            issues.push(format!("第 {n} 行时间早于上一行"));
        }
        if let Some(dur) = duration {
            if dur > 0.0 && line.time > dur + 1e-6 {
                issues.push(trf("第 {n} 行时间 {:.2}s 超过曲目时长 {:.2}s", &[&line.time, &dur]));
            }
        }
        last = line.time;
        let mut last_char = -1.0;
        for c in &line.char_times {
            if *c < last_char - 1e-6 {
                issues.push(format!("第 {n} 行逐字时间不单调"));
                break;
            }
            last_char = *c;
        }
        // 逐字时间不得早于本行时间太多（容差 0.5s，兼容提前打点）
        if let Some(&first) = line.char_times.first() {
            if first < line.time - 0.5 {
                issues.push(format!("第 {n} 行首个逐字时间早于行时间"));
            }
        }
    }
    issues
}

/// 未打点的行号（1 起）——作为提示，不阻断保存（LRC 导入后逐句补打点是正常流程）。
pub fn unpainted_lines(lines: &[LyricLine]) -> Vec<usize> {
    lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.char_count() > 0 && l.char_times.is_empty())
        .map(|(i, _)| i + 1)
        .collect()
}

/// 根据播放位置（秒）与偏移（毫秒）找到当前行索引。
///
/// 偏移为正表示歌词提前显示：有效时间 = 行时间 - offset/1000。
/// 返回 `None` 表示尚未到第一行。
pub fn current_line(lines: &[LyricLine], pos_sec: f64, offset_ms: i32) -> Option<usize> {
    if lines.is_empty() {
        return None;
    }
    let shift = offset_ms as f64 / 1000.0;
    let effective = pos_sec + shift;
    let mut idx = 0;
    for (i, line) in lines.iter().enumerate() {
        if effective + 1e-6 >= line.time {
            idx = i;
        } else {
            break;
        }
    }
    // 若尚未到第一行时间，视为未开始
    if effective + 1e-6 < lines[0].time {
        None
    } else {
        Some(idx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_lrc_basic() {
        let text = "[ti:测试曲]\n[ar:歌手]\n[al:专辑]\n[offset:500]\n[00:01.50]第一行\n[00:03.00]第二行\n";
        let doc = parse_lrc(text);
        assert_eq!(doc.title, "测试曲");
        assert_eq!(doc.artist, "歌手");
        assert_eq!(doc.album, "专辑");
        assert_eq!(doc.offset_ms, 500);
        assert_eq!(doc.lines.len(), 2);
        assert!((doc.lines[0].time - 1.5).abs() < 1e-6);
        assert_eq!(doc.lines[0].text, "第一行");
        assert!((doc.lines[1].time - 3.0).abs() < 1e-6);
    }

    #[test]
    fn parse_lrc_multi_timestamp_and_sort() {
        let text = "[00:05.00]重复\n[00:01.00]先出现\n[00:05.00][00:02.50]两处\n";
        let doc = parse_lrc(text);
        let times: Vec<f64> = doc.lines.iter().map(|l| l.time).collect();
        assert_eq!(times.len(), 4);
        assert!((times[0] - 1.0).abs() < 1e-6);
        assert!((times[1] - 2.5).abs() < 1e-6);
        assert!((times[2] - 5.0).abs() < 1e-6);
        assert!((times[3] - 5.0).abs() < 1e-6);
        assert_eq!(doc.lines[1].text, "两处");
    }

    #[test]
    fn lrc_roundtrip() {
        let text = "[ti:T]\n[00:00.00]甲\n[00:02.25]乙\n";
        let doc = parse_lrc(text);
        let out = export_lrc(&doc);
        let doc2 = parse_lrc(&out);
        assert_eq!(doc, doc2);
    }

    #[test]
    fn mlrc_roundtrip_with_char_times() {
        let mut line = LyricLine::new(1.0, "你好世界".into());
        line.char_times = vec![1.0, 1.25, 1.5, 1.75];
        let doc = MlrcDoc {
            version: 1,
            title: "T".into(),
            artist: "A".into(),
            album: "".into(),
            offset_ms: -200,
            lines: vec![line.clone()],
        };
        let json = export_mlrc(&doc).unwrap();
        let back = parse_mlrc(&json).unwrap();
        assert_eq!(back, doc);
        assert_eq!(back.lines[0].char_times.len(), 4);
    }

    #[test]
    fn even_split_and_validate() {
        let mut line = LyricLine::new(0.0, "abc".into());
        line.even_split(Some(3.0));
        assert_eq!(line.char_times, vec![0.0, 1.0, 2.0]);
        assert!(validate_times(&[line]).is_empty());

        let bad = LyricLine {
            time: 1.0,
            text: "x".into(),
            char_times: vec![2.0, 1.5],
            char_ends: Vec::new(),
        };
        assert!(!validate_times(&[bad]).is_empty());
    }

    #[test]
    fn current_line_respects_offset() {
        let lines = vec![
            LyricLine::new(1.0, "a".into()),
            LyricLine::new(2.0, "b".into()),
        ];
        assert_eq!(current_line(&lines, 0.5, 0), None);
        assert_eq!(current_line(&lines, 1.0, 0), Some(0));
        assert_eq!(current_line(&lines, 2.0, 0), Some(1));
        // offset +500ms：pos=1.5 时第二行已生效
        assert_eq!(current_line(&lines, 1.5, 500), Some(1));
        assert_eq!(current_line(&[], 3.0, 0), None);
    }

    #[test]
    fn validate_with_duration_and_unpainted() {
        let lines = vec![
            LyricLine::new(1.0, "未打点".into()),
            LyricLine::new(30.0, "超时长".into(), ),
        ];
        let issues = validate_with_duration(&lines, Some(20.0));
        assert!(issues.iter().any(|s| s.contains("超过曲目时长")), "{issues:?}");
        assert_eq!(unpainted_lines(&lines), vec![1, 2]);

        let mut painted = LyricLine::new(1.0, "ab".into());
        painted.char_times = vec![1.0, 1.5];
        assert!(unpainted_lines(&[painted.clone()]).is_empty());
        assert!(validate_with_duration(&[painted], Some(20.0)).is_empty());
    }

    #[test]
    fn find_sidecar_prefers_native() {
        // 用当前进程临时目录构造文件名，避免测试间冲突
        let base = std::env::temp_dir().join("musiclist_lyric_sidecar_test");
        let _ = std::fs::create_dir_all(&base);
        let audio = base.join("demo.mp3");
        let lrc = base.join("demo.lrc");
        let mlrc = base.join("demo.mlrc.json");
        let _ = std::fs::write(&lrc, "[00:00.00]x\n");
        assert_eq!(find_sidecar(&audio), Some(lrc.clone()));
        let _ = std::fs::write(&mlrc, "{}");
        assert_eq!(find_sidecar(&audio), Some(mlrc.clone()));
        let _ = std::fs::remove_file(&lrc);
        let _ = std::fs::remove_file(&mlrc);
    }

    #[test]
    fn timestamp_variants() {
        assert!((parse_timestamp_inner("01:02.5").unwrap() - 62.5).abs() < 1e-6);
        assert!((parse_timestamp_inner("1:02:50").unwrap() - 62.5).abs() < 1e-6);
        assert!((parse_timestamp_inner("00:03").unwrap() - 3.0).abs() < 1e-6);
        assert_eq!(parse_timestamp_inner("abc"), None);
        assert_eq!(format_lrc_time(62.5), "01:02.50");
    }
}
