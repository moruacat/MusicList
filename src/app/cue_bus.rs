//! 音效板 cue 事件总线：为后续 MIDI / OSC / 外部控制后端预留的统一接入点
//!
//! 当前不接任何具体协议后端；UI 触发/停止音效时通过 `CueBus::emit` 发布事件，
//! 未来 MIDI 输出或 OSC 服务只需实现 `CueSink` 并调用 `subscribe` 注册。

use std::sync::{Arc, Mutex};

/// Cue 事件类型
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CueEventKind {
    /// 音效开始播放
    Trigger,
    /// 按住模式开始
    HoldStart,
    /// 按住模式松开 / 手动停止
    Release,
    /// 停止单个音效
    Stop,
    /// 停止全部音效
    StopAll,
    /// 音效自然播放结束（预留：轮询发现消失时由 UI 发布）
    Finished,
}

impl CueEventKind {
    pub fn wire(self) -> &'static str {
        match self {
            CueEventKind::Trigger => "trigger",
            CueEventKind::HoldStart => "hold_on",
            CueEventKind::Release => "hold_off",
            CueEventKind::Stop => "stop",
            CueEventKind::StopAll => "stop_all",
            CueEventKind::Finished => "finished",
        }
    }
}

/// 一条 cue 事件（携带项目 / 节目 / 音效 / 槽位定位信息）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CueEvent {
    pub project_id: u64,
    pub program_id: u64,
    pub item_id: u64,
    /// 绝对槽位（0 起），未知为 None
    pub slot: Option<usize>,
    pub kind: CueEventKind,
}

impl CueEvent {
    /// 线协议文本：`cue:<kind> p:<project> g:<program> id:<item> slot:<n>`
    /// （供未来 MIDI / OSC 后端做映射，不含换行）
    pub fn to_wire(&self) -> String {
        let slot = self
            .slot
            .map(|s| s.to_string())
            .unwrap_or_else(|| "-".to_string());
        format!(
            "cue:{} p:{} g:{} id:{} slot:{}",
            self.kind.wire(),
            self.project_id,
            self.program_id,
            self.item_id,
            slot
        )
    }
}

/// 外部后端接入接口（MIDI / OSC 等）
pub trait CueSink: Send + Sync {
    fn on_cue(&self, event: &CueEvent);
}

/// 进程内事件总线：广播给所有已注册的接收器
#[derive(Default)]
pub struct CueBus {
    sinks: Mutex<Vec<Arc<dyn CueSink>>>,
}

impl CueBus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn subscribe(&self, sink: Arc<dyn CueSink>) {
        if let Ok(mut sinks) = self.sinks.lock() {
            sinks.push(sink);
        }
    }

    /// 发布事件；回调在锁外执行，避免接收器回调中再次触发事件导致死锁
    pub fn emit(&self, event: CueEvent) {
        let sinks: Vec<Arc<dyn CueSink>> = match self.sinks.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => return,
        };
        for sink in sinks {
            sink.on_cue(&event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Recorder(Mutex<Vec<CueEvent>>);

    impl CueSink for Recorder {
        fn on_cue(&self, event: &CueEvent) {
            self.0.lock().unwrap().push(event.clone());
        }
    }

    #[test]
    fn bus_broadcasts_and_formats_wire() {
        let bus = CueBus::new();
        let rec = Arc::new(Recorder(Mutex::new(Vec::new())));
        bus.subscribe(rec.clone());
        let ev = CueEvent {
            project_id: 1,
            program_id: 2,
            item_id: 9,
            slot: Some(3),
            kind: CueEventKind::Trigger,
        };
        bus.emit(ev.clone());
        let got = rec.0.lock().unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0], ev);
        assert_eq!(got[0].to_wire(), "cue:trigger p:1 g:2 id:9 slot:3");
    }
}
