//! 诊断日志与报告导出（P2-M8）
//!
//! - 进程内环形日志缓冲：记录错误 / 警告 / 关键事件，上限 500 条。
//! - 一键导出诊断报告：文本（便于发邮件/贴 issue）或 JSON（便于程序解析）。
//!   报告包含系统信息、音频设备与格式、引擎参数、播放状态、日志与备份列表。

use std::fmt::Write as _;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// 日志级别
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

impl LogLevel {
    pub fn label(self) -> &'static str {
        match self {
            LogLevel::Info => "INFO",
            LogLevel::Warn => "WARN",
            LogLevel::Error => "ERROR",
        }
    }
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    /// Unix 秒（带小数）
    pub ts: f64,
    pub level: LogLevel,
    pub msg: String,
}

impl LogEntry {
    fn time_str(&self) -> String {
        let secs = self.ts as u64;
        let frac = ((self.ts - secs as f64) * 1000.0) as u64;
        // 用本地时间的可读形式（无需额外依赖：输出 UTC+8 偏移不重要，保留 Unix 秒）
        format!("{secs}.{frac:03}")
    }

    pub fn format_line(&self) -> String {
        format!("{} [{}] {}", self.time_str(), self.level.label(), self.msg)
    }
}

const MAX_ENTRIES: usize = 500;

fn buffer() -> &'static Mutex<Vec<LogEntry>> {
    static LOG: Mutex<Vec<LogEntry>> = Mutex::new(Vec::new());
    &LOG
}

fn now_ts() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// 记录一条日志（缓冲满时丢弃最旧一条）
pub fn log(level: LogLevel, msg: impl Into<String>) {
    if let Ok(mut buf) = buffer().lock() {
        if buf.len() >= MAX_ENTRIES {
            buf.remove(0);
        }
        buf.push(LogEntry {
            ts: now_ts(),
            level,
            msg: msg.into(),
        });
    }
}

pub fn info(msg: impl Into<String>) {
    log(LogLevel::Info, msg);
}
#[allow(dead_code)]
pub fn warn(msg: impl Into<String>) {
    log(LogLevel::Warn, msg);
}
pub fn error(msg: impl Into<String>) {
    log(LogLevel::Error, msg);
}

/// 取当前日志快照（按时间顺序）
pub fn snapshot() -> Vec<LogEntry> {
    buffer().lock().map(|b| b.clone()).unwrap_or_default()
}

pub fn clear() {
    if let Ok(mut b) = buffer().lock() {
        b.clear();
    }
}

/// 报告章节：标题 + 若干 key: value 行
#[derive(Clone, Debug, Default)]
pub struct ReportSection {
    pub title: String,
    pub lines: Vec<String>,
}

impl ReportSection {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            lines: Vec::new(),
        }
    }
    pub fn add(&mut self, key: &str, value: impl Into<String>) {
        self.lines.push(format!("{}: {}", key, value.into()));
    }
    pub fn note(&mut self, text: impl Into<String>) {
        self.lines.push(text.into());
    }
}

/// 组装完整报告为文本
pub fn format_text(
    app_version: &str,
    generated_at: &str,
    sections: &[ReportSection],
    logs: &[LogEntry],
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "MusicList 诊断报告");
    let _ = writeln!(out, "==================");
    let _ = writeln!(out, "版本: {app_version}");
    let _ = writeln!(out, "生成时间 (UTC): {generated_at}");
    let _ = writeln!(out, "");
    for sec in sections {
        let _ = writeln!(out, "[{}]", sec.title);
        for line in &sec.lines {
            let _ = writeln!(out, "  {line}");
        }
        let _ = writeln!(out, "");
    }
    let _ = writeln!(out, "[日志]");
    if logs.is_empty() {
        let _ = writeln!(out, "  （无记录）");
    } else {
        for e in logs {
            let _ = writeln!(out, "  {}", e.format_line());
        }
    }
    out
}

/// 组装完整报告为 JSON（复用 serde_json 的 Value，避免额外模型）
pub fn format_json(
    app_version: &str,
    generated_at: &str,
    sections: &[ReportSection],
    logs: &[LogEntry],
) -> Result<String, String> {
    use serde_json::{json, Value};
    let secs: Vec<Value> = sections
        .iter()
        .map(|s| {
            json!({
                "title": s.title,
                "lines": s.lines,
            })
        })
        .collect();
    let log_vals: Vec<Value> = logs
        .iter()
        .map(|e| {
            json!({
                "time": e.ts,
                "level": e.level.label(),
                "message": e.msg,
            })
        })
        .collect();
    serde_json::to_string_pretty(&json!({
        "app": "MusicList",
        "version": app_version,
        "generated_at_utc": generated_at,
        "sections": secs,
        "logs": log_vals,
    }))
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_buffer_caps_and_formats() {
        clear();
        for i in 0..MAX_ENTRIES + 10 {
            info(format!("entry {i}"));
        }
        let logs = snapshot();
        assert_eq!(logs.len(), MAX_ENTRIES);
        assert!(logs[0].msg.contains("entry 10"));
        assert!(logs.last().unwrap().msg.contains("entry 509"));
        assert!(logs[0].format_line().contains("[INFO]"));
        clear();
    }

    #[test]
    fn report_text_and_json() {
        let mut sec = ReportSection::new("系统");
        sec.add("OS", "Windows");
        let logs = vec![LogEntry {
            ts: 1700000000.5,
            level: LogLevel::Error,
            msg: "test failure".into(),
        }];
        let text = format_text("0.5.0", "2026-01-01", &[sec.clone()], &logs);
        assert!(text.contains("Windows"));
        assert!(text.contains("test failure"));
        let json = format_json("0.5.0", "2026-01-01", &[sec], &logs).unwrap();
        assert!(json.contains("OS: Windows"));
        assert!(json.contains("\"ERROR\""));
    }
}
