//! 远程控制（P2-M8）：OSC 命令接收 + cue 事件输出
//!
//! - 接收：UDP 监听，解析 OSC 地址 `/musiclist/<cmd>`，命令经 mpsc 交给 App 主线程执行。
//! - 输出：实现 CueSink，把 cue 事件以 OSC 消息发到目标主机端口（如 vMix / TouchOSC）。
//!
//! 线程生命周期：监听线程持有 `running: Arc<AtomicBool>`，App 关闭/设置变更时置 false，
//! socket 用短超时以便及时退出。

use crate::app::cue_bus::{CueEvent, CueSink};
use rosc::{decoder, encoder, OscMessage, OscPacket, OscType};
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

/// 外部控制命令（OSC / MIDI 共用）
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteCommand {
    /// 按绝对槽位触发音效（1 起；0 表示当前页第一格）
    Cue(u32),
    Play,
    Pause,
    Stop,
    Next,
    Prev,
    /// 闪避开/关
    Duck(bool),
    /// GO：播放当前选中项 / 下一 cue
    Go,
    /// 全部停止
    StopAll,
}

/// 解析 OSC 包为命令。地址格式：`/musiclist/<cmd>`，参数可带槽位/布尔。
pub fn parse_osc_packet(packet: &OscPacket) -> Option<RemoteCommand> {
    let OscPacket::Message(msg) = packet else { return None };
    if !msg.addr.starts_with("/musiclist/") {
        return None;
    }
    let cmd = &msg.addr[11..];
    let arg = msg.args.first();
    let num = |i: usize| -> Option<u32> {
        msg.args.get(i).and_then(|a| match a {
            OscType::Int(v) => Some(*v as u32),
            OscType::Float(v) => Some(*v as u32),
            OscType::Long(v) => Some(*v as u32),
            _ => None,
        })
    };
    let boolean = || -> Option<bool> {
        arg.and_then(|a| match a {
            OscType::Bool(v) => Some(*v),
            OscType::Int(v) => Some(*v != 0),
            OscType::Float(v) => Some(*v != 0.0),
            _ => None,
        })
    };
    match cmd {
        "cue" | "trigger" => Some(RemoteCommand::Cue(num(0).unwrap_or(0))),
        "play" => Some(RemoteCommand::Play),
        "pause" => Some(RemoteCommand::Pause),
        "stop" => Some(RemoteCommand::Stop),
        "next" => Some(RemoteCommand::Next),
        "prev" => Some(RemoteCommand::Prev),
        "duck" => Some(RemoteCommand::Duck(boolean().unwrap_or(true))),
        "go" => Some(RemoteCommand::Go),
        "stop_all" => Some(RemoteCommand::StopAll),
        _ => None,
    }
}

/// OSC 接收器：持有监听线程句柄与停止标志
pub struct OscReceiver {
    running: Arc<AtomicBool>,
    rx: Receiver<RemoteCommand>,
    pub port: u16,
}

impl OscReceiver {
    pub fn start(port: u16) -> Result<Self, String> {
        let socket = UdpSocket::bind(("0.0.0.0", port))
            .map_err(|e| format!("无法监听 UDP {port}：{e}"))?;
        socket
            .set_read_timeout(Some(200.ms()))
            .map_err(|e| e.to_string())?;
        let running = Arc::new(AtomicBool::new(true));
        let (tx, rx) = mpsc::channel();
        let run_flag = running.clone();
        std::thread::Builder::new()
            .name("osc-recv".into())
            .spawn(move || {
                let mut buf = [0u8; 2048];
                while run_flag.load(Ordering::Relaxed) {
                    match socket.recv_from(&mut buf) {
                        Ok((len, _)) => {
                            if let Ok((_, packet)) = decoder::decode_udp(&buf[..len]) {
                                if let Some(cmd) = parse_osc_packet(&packet) {
                                    let _ = tx.send(cmd);
                                }
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock
                            || e.kind() == std::io::ErrorKind::TimedOut => {}
                        Err(_) => break,
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { running, rx, port })
    }

    /// 非阻塞取出本帧收到的命令
    pub fn try_recv(&self) -> Option<RemoteCommand> {
        self.rx.try_recv().ok()
    }
}

impl Drop for OscReceiver {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
    }
}

/// OSC 输出 sink：cue 事件以 `/musiclist/cue` 消息发出
pub struct OscSink {
    target: SocketAddr,
    socket: UdpSocket,
}

impl OscSink {
    pub fn new(host: &str, port: u16) -> Result<Self, String> {
        let target: SocketAddr = format!("{host}:{port}")
            .parse()
            .map_err(|e| format!("OSC 目标地址无效：{e}"))?;
        let socket = UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
        Ok(Self { target, socket })
    }
}

impl CueSink for OscSink {
    fn on_cue(&self, event: &CueEvent) {
        let msg = OscMessage {
            addr: "/musiclist/cue".into(),
            args: vec![
                OscType::String(event.kind.wire().into()),
                OscType::Int(event.project_id as i32),
                OscType::Int(event.program_id as i32),
                OscType::Int(event.item_id as i32),
                OscType::Int(event.slot.map(|s| s as i32).unwrap_or(-1)),
            ],
        };
        if let Ok(packet) = encoder::encode(&OscPacket::Message(msg)) {
            let _ = self.socket.send_to(&packet, self.target);
        }
    }
}

// 让 Duration 的 ms() 写法可用（避免依赖 rand/num）
trait MillisExt {
    fn ms(self) -> Duration;
}
impl MillisExt for u64 {
    fn ms(self) -> Duration {
        Duration::from_millis(self)
    }
}


// ==================== MIDI 输入（P2-M8） ====================

use midir::{Ignore, MidiInput, MidiInputConnection};

/// 列出可用 MIDI 输入设备名称
pub fn list_midi_inputs() -> Vec<String> {
    let mut input = match MidiInput::new("MusicList-in") {
        Ok(i) => i,
        Err(_) => return Vec::new(),
    };
    input.ignore(Ignore::None);
    input
        .ports()
        .iter()
        .filter_map(|p| input.port_name(p).ok())
        .collect()
}

/// MIDI 音符 → 远程命令映射
///
/// - 0..=8：当前页音效槽位 1..9（cue）
/// - 36..=44：播放队列第 1..9 首（cue 到音乐轨）
/// - 60：播放/暂停，61：停止，62：闪避切换，63：下一首，64：上一首，65：停止全部
pub fn midi_note_to_command(note: u8) -> Option<RemoteCommand> {
    match note {
        0..=8 => Some(RemoteCommand::Cue(note as u32 + 1)),
        36..=44 => Some(RemoteCommand::Cue(note as u32 - 35)),
        60 => Some(RemoteCommand::Play),
        61 => Some(RemoteCommand::Stop),
        62 => Some(RemoteCommand::Duck(true)),
        63 => Some(RemoteCommand::Next),
        64 => Some(RemoteCommand::Prev),
        65 => Some(RemoteCommand::StopAll),
        _ => None,
    }
}

/// MIDI 接收连接（持有即保持连接；Drop 时断开）
pub struct MidiReceiver {
    _conn: MidiInputConnection<()>,
}

impl MidiReceiver {
    pub fn connect(device_name: Option<&str>, tx: Sender<RemoteCommand>) -> Result<Self, String> {
        let mut input = MidiInput::new("MusicList").map_err(|e| format!("MIDI 初始化失败：{e}"))?;
        input.ignore(Ignore::None);
        let ports = input.ports();
        if ports.is_empty() {
            return Err("没有可用的 MIDI 输入设备".into());
        }
        let (idx, port) = if let Some(name) = device_name {
            ports
                .iter()
                .enumerate()
                .find(|(_, p)| input.port_name(p).map(|n| n == name).unwrap_or(false))
                .map(|(i, p)| (i, p.clone()))
                .ok_or_else(|| format!("找不到 MIDI 设备「{name}」"))?
        } else {
            (0, ports[0].clone())
        };
        let _name = input
            .port_name(&port)
            .unwrap_or_else(|_| format!("MIDI 输入 {idx}"));
        let conn = input
            .connect(
                &port,
                "MusicList-remote",
                move |_ts, data, _| {
                    if data.len() < 3 { return; }
                    let status = data[0] & 0xF0;
                    let note = data[1];
                    let vel = data[2];
                    // Note On（力度 > 0）触发；Note Off 忽略（Hold 由 OSC 控制）
                    if status == 0x90 && vel > 0 {
                        if let Some(cmd) = midi_note_to_command(note) {
                            let _ = tx.send(cmd);
                        }
                    }
                },
                (),
            )
            .map_err(|e| format!("MIDI 连接失败：{e:?}"))?;
        Ok(Self { _conn: conn })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(addr: &str, args: Vec<OscType>) -> OscPacket {
        OscPacket::Message(OscMessage { addr: addr.into(), args })
    }

    #[test]
    fn parse_osc_commands() {
        assert_eq!(
            parse_osc_packet(&msg("/musiclist/cue", vec![OscType::Int(7)])),
            Some(RemoteCommand::Cue(7))
        );
        assert_eq!(
            parse_osc_packet(&msg("/musiclist/duck", vec![OscType::Bool(false)])),
            Some(RemoteCommand::Duck(false))
        );
        assert_eq!(
            parse_osc_packet(&msg("/musiclist/play", vec![])),
            Some(RemoteCommand::Play)
        );
        assert_eq!(
            parse_osc_packet(&msg("/other/play", vec![])),
            None
        );
        assert_eq!(
            parse_osc_packet(&OscPacket::Bundle(rosc::OscBundle { timetag: rosc::OscTime { seconds: 0, fractional: 0 }, content: vec![] })),
            None
        );
    }

    #[test]
    fn midi_note_mapping() {
        assert_eq!(midi_note_to_command(0), Some(RemoteCommand::Cue(1)));
        assert_eq!(midi_note_to_command(8), Some(RemoteCommand::Cue(9)));
        assert_eq!(midi_note_to_command(36), Some(RemoteCommand::Cue(1)));
        assert_eq!(midi_note_to_command(44), Some(RemoteCommand::Cue(9)));
        assert_eq!(midi_note_to_command(60), Some(RemoteCommand::Play));
        assert_eq!(midi_note_to_command(65), Some(RemoteCommand::StopAll));
        assert_eq!(midi_note_to_command(127), None);
    }
}
