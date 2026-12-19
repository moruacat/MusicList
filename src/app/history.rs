//! 撤销 / 重做历史：对项目数据与播放队列做事务式快照

use crate::model::{Project, TrackItem};

/// 可回滚的数据快照（不包含设置、音乐库缓存与选中态）
#[derive(Clone, Debug, PartialEq)]
pub struct EditSnapshot {
    pub projects: Vec<Project>,
    pub queue: Vec<TrackItem>,
}

/// 撤销 / 重做栈
#[derive(Default)]
pub struct History {
    undo: Vec<EditSnapshot>,
    redo: Vec<EditSnapshot>,
}

const HISTORY_LIMIT: usize = 50;

impl History {
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    /// 记录一次修改前的快照，并清空重做栈
    pub fn record(&mut self, before: EditSnapshot) {
        if self.undo.last() == Some(&before) {
            self.redo.clear();
            return;
        }
        self.undo.push(before);
        if self.undo.len() > HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// 撤销：传入当前快照，返回应恢复的旧快照，并把当前快照压入重做栈
    pub fn undo(&mut self, current: EditSnapshot) -> Option<EditSnapshot> {
        let prev = self.undo.pop()?;
        self.redo.push(current);
        Some(prev)
    }

    /// 重做：传入当前快照，返回应恢复的新快照，并把当前快照压回撤销栈
    pub fn redo(&mut self, current: EditSnapshot) -> Option<EditSnapshot> {
        let next = self.redo.pop()?;
        self.undo.push(current);
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Program;

    fn snap_with_program_name(name: &str) -> EditSnapshot {
        let mut p = Project::new(1, "P".into(), crate::model::ProjectStorage::Internal);
        p.programs.push(Program::new(2, name.into()));
        EditSnapshot {
            projects: vec![p],
            queue: Vec::new(),
        }
    }

    #[test]
    fn undo_redo_roundtrip() {
        let mut h = History::default();
        let s0 = snap_with_program_name("A");
        let s1 = snap_with_program_name("B");
        h.record(s0.clone());
        assert!(h.can_undo());
        let restored = h.undo(s1.clone()).unwrap();
        assert_eq!(restored, s0);
        assert!(h.can_redo());
        let redone = h.redo(s0.clone()).unwrap();
        assert_eq!(redone, s1);
        assert!(!h.can_redo());
    }

    #[test]
    fn record_clears_redo_and_respects_limit() {
        let mut h = History::default();
        for i in 0..(HISTORY_LIMIT + 10) {
            h.record(snap_with_program_name(&format!("S{i}")));
        }
        // 超过上限后仍可撤销，但最多保留 HISTORY_LIMIT 步
        let mut cur = snap_with_program_name("current");
        let mut steps = 0;
        while let Some(prev) = h.undo(cur.clone()) {
            cur = prev;
            steps += 1;
        }
        assert_eq!(steps, HISTORY_LIMIT);
        h.record(snap_with_program_name("new"));
        assert!(!h.can_redo());
    }
}
