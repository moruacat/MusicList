//! 音乐库后台扫描与曲目探测

use crate::audio::decode::{is_audio_file, probe_meta};
use crate::model::LibraryEntry;
use std::path::{Path, PathBuf};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender};

/// 递归收集文件夹内的音频文件（不跟随符号链接，避免循环）
pub fn collect_audio_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            collect_audio_files(&path, out);
        } else if ft.is_file() && is_audio_file(&path) {
            out.push(path);
        }
    }
}

pub enum ScanMsg {
    Entry(LibraryEntry),
    /// 未变更文件（保留原条目，仅用于统计）
    Unchanged,
    Done,
}

pub struct ScanState {
    pub rx: Option<Receiver<ScanMsg>>,
    pub running: bool,
    pub scanned: usize,
}

impl ScanState {
    pub fn new() -> Self {
        Self {
            rx: None,
            running: false,
            scanned: 0,
        }
    }
}

/// 文件修改时间（Unix 秒）
pub fn file_mtime(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 后台扫描多个文件夹，逐个发送音乐库条目。
/// `existing` 为 path→mtime 索引；mtime 相同的文件跳过探测（增量扫描）。
pub fn spawn_scan(
    folders: Vec<String>,
    existing: HashMap<String, u64>,
    tx: Sender<ScanMsg>,
) {
    std::thread::spawn(move || {
        for folder in folders {
            let root = PathBuf::from(&folder);
            if !root.is_dir() {
                continue;
            }
            let mut files = Vec::new();
            collect_audio_files(&root, &mut files);
            files.sort();
            for path in files {
                let path_str = path.to_string_lossy().to_string();
                let mtime = file_mtime(&path);
                if existing.get(&path_str).copied() == Some(mtime) && mtime != 0 {
                    let _ = tx.send(ScanMsg::Unchanged);
                    continue;
                }
                let meta = probe_meta(&path);
                let file_stem = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "未知曲目".to_string());
                let (title, artist, album, duration, year) = match meta {
                    Ok(m) => (
                        m.title.unwrap_or_else(|| file_stem.clone()),
                        m.artist.unwrap_or_default(),
                        m.album.unwrap_or_default(),
                        m.duration,
                        m.year,
                    ),
                    Err(_) => (file_stem, String::new(), String::new(), None, None),
                };
                let entry = LibraryEntry {
                    path: path.to_string_lossy().to_string(),
                    title,
                    artist,
                    album,
                    duration,
                    folder: folder.clone(),
                    mtime,
                    year,
                    rating: 0,
                    play_count: 0,
                    last_played: 0,
                };
                if tx.send(ScanMsg::Entry(entry)).is_err() {
                    return;
                }
            }
        }
        let _ = tx.send(ScanMsg::Done);
    });
}

/// 异步探测任务：添加曲目后回填时长与标签
pub struct ProbeMsg {
    pub id: u64,
    pub duration: Option<f64>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub replay_gain_db: Option<f32>,
    pub replay_peak: Option<f32>,
}

pub fn spawn_probe(id: u64, path: PathBuf, tx: Sender<ProbeMsg>) {
    std::thread::spawn(move || {
        if let Ok(meta) = probe_meta(&path) {
            let _ = tx.send(ProbeMsg {
                id,
                duration: meta.duration,
                title: meta.title,
                artist: meta.artist.filter(|s| !s.trim().is_empty()),
                album: meta.album.filter(|s| !s.trim().is_empty()),
                replay_gain_db: meta.replay_gain_db,
                replay_peak: meta.replay_peak,
            });
        }
    });
}
