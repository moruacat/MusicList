//! vMix GT 字幕推送（P3-M10）
//!
//! - 后台线程持有 TcpStream，UI 线程只做非阻塞发送。
//! - 无界通道 + worker 按字段去重：每个字段只保留最新待发送状态，合并高频更新。
//! - HTTP GET：`/api/?Function=SetText&Input=..&SelectedName=..&Value=..`
//! - 所有网络操作带超时；失败只记录状态，不影响音频与编辑。

use crate::app::i18n::trf;
use crate::model::VmixConfig;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// 单次推送任务
#[derive(Clone, Debug, PartialEq)]
pub struct VmixText {
    pub field: String,
    pub value: String,
}

/// 最近一次发送状态
#[derive(Clone, Debug, Default)]
pub struct VmixStatus {
    pub last_ok: bool,
    pub last_message: String,
    pub sent_count: u64,
}

/// 支付状态快照（Arc<Mutex> 供 UI 非阻塞读取）
pub type StatusCell = Arc<Mutex<VmixStatus>>;

/// vMix 推送器（后台线程 + 有界通道）
pub struct VmixSender {
    tx: Option<Sender<VmixText>>,
    status: StatusCell,
    _worker: Option<JoinHandle<()>>,
}

impl VmixSender {
    /// 按配置创建推送器；未启用或配置无效时返回空推送器。
    pub fn new(cfg: &VmixConfig) -> Self {
        let status = Arc::new(Mutex::new(VmixStatus::default()));
        if !cfg.enabled || cfg.host.trim().is_empty() || cfg.input.trim().is_empty() {
            return Self { tx: None, status, _worker: None };
        }
        let (tx, rx) = mpsc::channel::<VmixText>();
        let worker_cfg = cfg.clone();
        let worker_status = status.clone();
        let worker = std::thread::spawn(move || worker_loop(worker_cfg, rx, worker_status));
        Self { tx: Some(tx), status, _worker: Some(worker) }
    }

    /// 非阻塞投递一条推送（无界通道，worker 按字段合并高频更新）
    pub fn send(&self, field: &str, value: &str) {
        let Some(tx) = &self.tx else { return };
        let msg = VmixText { field: field.to_string(), value: value.to_string() };
        let _ = tx.send(msg);
    }

    pub fn status(&self) -> VmixStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// 当前配置指纹（用于检测设置变更并重建推送器）
    pub fn fingerprint(cfg: &VmixConfig) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}",
            cfg.enabled, cfg.host, cfg.port, cfg.input, cfg.now_field,
            cfg.lyric_field, cfg.use_tcp, cfg.clear_on_stop
        )
    }
}

fn set_status(status: &StatusCell, ok: bool, message: impl Into<String>) {
    if let Ok(mut s) = status.lock() {
        s.last_ok = ok;
        s.last_message = message.into();
        if ok {
            s.sent_count += 1;
        }
    }
}

fn worker_loop(cfg: VmixConfig, rx: Receiver<VmixText>, status: StatusCell) {
    while let Ok(msg) = rx.recv() {
        // 合并高频更新：按字段去重，每个字段只保留最新一条（不同字段都要发）
        let mut pending: Vec<VmixText> = vec![msg];
        while let Ok(newer) = rx.try_recv() {
            if let Some(slot) = pending.iter_mut().find(|m| m.field == newer.field) {
                *slot = newer;
            } else {
                pending.push(newer);
            }
        }
        for item in pending {
            match send_set_text(&cfg, &item.field, &item.value) {
                Ok(()) => set_status(&status, true, trf("已发送 {} = {}", &[&item.field, &item.value])),
                Err(e) => set_status(&status, false, e),
            }
        }
    }
}

/// percent-encode（RFC 3986 简化版：保留 A-Za-z0-9-_.~，其余转 %XX）
pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// 构造 SetText 请求路径（不含 host）
pub fn set_text_path(cfg: &VmixConfig, field: &str, value: &str) -> String {
    format!(
        "/api/?Function=SetText&Input={}&SelectedName={}&Value={}",
        url_encode(&cfg.input),
        url_encode(field),
        url_encode(value),
    )
}

/// 执行一次 HTTP GET SetText（带超时）
fn send_set_text(cfg: &VmixConfig, field: &str, value: &str) -> Result<(), String> {
    let addr = format!("{}:{}", cfg.host, cfg.port);
    let sockaddr = addr
        .to_socket_addrs()
        .map_err(|e| format!("地址解析失败 {addr}：{e}"))?
        .next()
        .ok_or_else(|| format!("无法解析地址 {addr}"))?;
    let mut stream = TcpStream::connect_timeout(&sockaddr, Duration::from_secs(2))
        .map_err(|e| format!("连接 vMix 失败 {addr}：{e}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|e| e.to_string())?;

    if cfg.use_tcp {
        // TCP API：换行分隔的纯命令（vMix TCP 8089 使用 Function=... 形式）
        let cmd = format!("SETTEXT {} {} {}\r\n", cfg.input, field, value);
        stream.write_all(cmd.as_bytes()).map_err(|e| format!("发送失败：{e}"))?;
    } else {
        let path = set_text_path(cfg, field, value);
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
            cfg.host
        );
        stream.write_all(req.as_bytes()).map_err(|e| format!("发送失败：{e}"))?;
        let mut resp = String::new();
        stream.read_to_string(&mut resp).map_err(|e| format!("读取响应失败：{e}"))?;
        let status_line = resp.lines().next().unwrap_or("");
        if !status_line.contains(" 200 ") && !status_line.contains(" 201 ") {
            return Err(format!("vMix 返回错误：{status_line}"));
        }
    }
    Ok(())
}

/// 测试连接（UI 线程调用，带超时；同步执行但 2 秒内返回）
pub fn test_connection(cfg: &VmixConfig) -> Result<(), String> {
    send_set_text(cfg, "MusicList_Test", "ok")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_encodes_chinese_and_special() {
        assert_eq!(url_encode("a b&c=中"), "a%20b%26c%3D%E4%B8%AD");
        assert_eq!(url_encode("abc-_.~"), "abc-_.~");
    }

    #[test]
    fn set_text_path_shape() {
        let cfg = VmixConfig {
            enabled: true,
            host: "127.0.0.1".into(),
            port: 8088,
            input: "标题1".into(),
            now_field: " now ".into(),
            lyric_field: "lyric".into(),
            use_tcp: false,
            clear_on_stop: true,
        };
        let path = set_text_path(&cfg, "now", "测试 & 歌词");
        assert!(path.starts_with("/api/?Function=SetText&Input="));
        assert!(path.contains("SelectedName=now"));
        assert!(path.contains("Value=%E6%B5%8B%E8%AF%95%20%26%20%E6%AD%8C%E8%AF%8D"));
    }

    #[test]
    fn sender_disabled_has_no_channel() {
        let cfg = VmixConfig::default();
        let s = VmixSender::new(&cfg);
        s.send("now", "x");
        assert_eq!(s.status().sent_count, 0);
    }
}
