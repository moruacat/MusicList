use crate::app::i18n::trf;
use crate::model::{AppData, Project, ProjectStorage};
use std::path::{Path, PathBuf};

/// 便携模式标记文件位置：可执行文件同目录下的 portable.txt
pub fn portable_marker_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    Some(dir.join("portable.txt"))
}

/// 是否启用便携模式（exe 同目录存在 portable.txt）
pub fn is_portable_enabled() -> bool {
    portable_marker_path().map(|p| p.is_file()).unwrap_or(false)
}

/// 开启 / 关闭便携模式（仅写入或删除标记文件，重启后生效）
pub fn set_portable_enabled(enabled: bool) -> Result<(), String> {
    let Some(marker) = portable_marker_path() else {
        return Err("无法确定程序所在目录".into());
    };
    if enabled {
        std::fs::write(&marker, b"portable").map_err(|e| format!("无法创建 portable.txt：{e}"))
    } else if marker.exists() {
        std::fs::remove_file(&marker).map_err(|e| format!("无法删除 portable.txt：{e}"))
    } else {
        Ok(())
    }
}

/// 便携模式数据目录：exe 同目录下 data 文件夹
pub fn portable_data_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.join("data"))
}

/// 数据目录：优先使用环境变量 MUSICLIST_DATA_DIR；便携模式使用 exe 同目录 data；
/// Windows 默认为 %APPDATA%\MusicList，其他平台为 ~/.config/musiclist
pub fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("MUSICLIST_DATA_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    if is_portable_enabled() {
        if let Some(dir) = portable_data_dir() {
            return dir;
        }
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        if !appdata.is_empty() {
            return PathBuf::from(appdata).join("MusicList");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.is_empty() {
            return PathBuf::from(home).join(".config").join("musiclist");
        }
    }
    PathBuf::from(".")
}

pub fn data_file() -> PathBuf {
    data_dir().join("data.json")
}

/// 加载数据；文件不存在或损坏时返回默认数据（损坏文件备份为 data.json.bak）
pub fn load() -> AppData {
    let path = data_file();
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => return AppData::default(),
    };
    // 容忍 UTF-8 BOM（例如用记事本编辑过配置）
    let text = text.trim_start_matches('\u{feff}').to_string();
    match serde_json::from_str::<AppData>(&text) {
        Ok(mut data) => {
            // 旧版本数据没有 onboarded 字段：已有使用痕迹时视为已完成引导
            let has_onboarded_field = text.contains("\"onboarded\"");
            let has_history = !data.projects.is_empty()
                || !data.player.folders.is_empty()
                || !data.player.library.is_empty()
                || !data.player.queue.is_empty()
                || data.settings.last_project_id.is_some();
            if !has_onboarded_field && has_history {
                data.settings.onboarded = true;
            }
            // 兼容旧数据：为音效板条目分配槽位（保留已有槽位与空位）
            for project in &mut data.projects {
                for program in &mut project.programs {
                    program.normalize_soundboard_slots();
                }
            }
            data
        }
        Err(e) => {
            eprintln!("[MusicList] 配置文件解析失败：{e}，已备份为 data.json.bak");
            let backup = data_dir().join("data.json.bak");
            let _ = std::fs::write(&backup, text);
            AppData::default()
        }
    }
}

fn write_json_atomic(path: &Path, json: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| trf("无法创建目录 {}：{e}", &[&parent.display()]))?;
        }
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, json.as_bytes()).map_err(|e| format!("写入失败：{e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("替换文件失败：{e}"))?;
    Ok(())
}

/// 将项目写入其存储位置（文件模式：指定 JSON 文件；文件夹模式：<dir>/project.json）
pub fn save_project_to_storage(project: &Project) -> Result<(), String> {
    match &project.storage {
        ProjectStorage::Internal => Ok(()),
        ProjectStorage::File { path } => {
            let json = serde_json::to_string_pretty(project)
                .map_err(|e| format!("序列化项目失败：{e}"))?;
            write_json_atomic(Path::new(path), &json)
        }
        ProjectStorage::Folder { dir } => {
            let json = serde_json::to_string_pretty(project)
                .map_err(|e| format!("序列化项目失败：{e}"))?;
            write_json_atomic(&Path::new(dir).join("project.json"), &json)
        }
    }
}

/// 保存数据（先写临时文件再替换，避免写入中断损坏配置），并同步写出各项目文件
pub fn save(data: &AppData) -> Result<(), String> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| trf("无法创建数据目录 {}：{e}", &[&dir.display()]))?;
    let json = serde_json::to_string_pretty(data).map_err(|e| format!("序列化失败：{e}"))?;
    rotate_backup(&dir);
    write_json_atomic(&dir.join("data.json"), &json)?;
    for project in &data.projects {
        if let Err(e) = save_project_to_storage(project) {
            eprintln!("[MusicList] 保存项目「{}」到存储位置失败：{e}", project.name);
        }
    }
    Ok(())
}

// ---------- 备份与崩溃恢复（M4） ----------

/// 备份目录：数据目录下的 backups
pub fn backups_dir() -> PathBuf {
    data_dir().join("backups")
}

/// 备份节流间隔：同一时间段内不重复备份，避免自动保存刷屏
const BACKUP_INTERVAL_SECS: u64 = 300;
/// 备份保留份数
const BACKUP_KEEP: usize = 20;

fn file_mtime(p: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(p).ok().and_then(|m| m.modified().ok())
}

/// 最近的备份（按修改时间倒序）
pub fn list_backups() -> Vec<PathBuf> {
    let dir = backups_dir();
    let mut items: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| {
                    p.extension().map(|e| e == "json").unwrap_or(false)
                        && p.file_name()
                            .map(|n| n.to_string_lossy().starts_with("data-"))
                            .unwrap_or(false)
                })
                .collect()
        })
        .unwrap_or_default();
    items.sort_by_key(|p| std::cmp::Reverse(file_mtime(p)));
    items
}

/// 立即创建一份备份（手动备份或保存前轮转），返回备份文件路径
pub fn backup_now() -> Result<PathBuf, String> {
    let dir = data_dir();
    let current = dir.join("data.json");
    if !current.is_file() {
        return Err("当前还没有可备份的数据文件".into());
    }
    let bdir = backups_dir();
    std::fs::create_dir_all(&bdir).map_err(|e| format!("无法创建备份目录：{e}"))?;
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let target = bdir.join(format!("data-{secs}.json"));
    std::fs::copy(&current, &target).map_err(|e| format!("备份失败：{e}"))?;
    Ok(target)
}

/// 保存前轮转备份：5 分钟内已有备份则跳过，并清理超出保留份数的旧备份
fn rotate_backup(dir: &Path) {
    let current = dir.join("data.json");
    if !current.is_file() {
        return;
    }
    let bdir = backups_dir();
    if std::fs::create_dir_all(&bdir).is_err() {
        return;
    }
    let list = list_backups();
    let fresh = list.first().and_then(|p| file_mtime(p)).and_then(|t| {
        std::time::SystemTime::now()
            .duration_since(t)
            .ok()
            .map(|d| d.as_secs())
    });
    if fresh.map(|s| s < BACKUP_INTERVAL_SECS).unwrap_or(false) {
        return;
    }
    let _ = backup_now();
    // 清理超出保留份数的旧备份
    for old in list_backups().into_iter().skip(BACKUP_KEEP) {
        let _ = std::fs::remove_file(old);
    }
}

/// 从备份文件恢复数据：校验并写回 data.json，返回解析后的数据
pub fn restore_from(backup: &Path) -> Result<AppData, String> {
    let text = std::fs::read_to_string(backup).map_err(|e| format!("读取备份失败：{e}"))?;
    let text = text.trim_start_matches('\u{feff}').to_string();
    let mut data: AppData =
        serde_json::from_str(&text).map_err(|e| format!("备份文件格式不正确：{e}"))?;
    for project in &mut data.projects {
        for program in &mut project.programs {
            program.normalize_soundboard_slots();
        }
    }
    let dir = data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建数据目录：{e}"))?;
    // 覆盖前先备份当前数据，保证恢复操作本身可回退
    let current = dir.join("data.json");
    if current.is_file() {
        let _ = backup_now();
    }
    let json = serde_json::to_string_pretty(&data).map_err(|e| format!("序列化失败：{e}"))?;
    write_json_atomic(&dir.join("data.json"), &json)?;
    Ok(data)
}

/// 会话锁文件：正常退出时删除，启动时若仍存在说明上次异常退出
pub fn session_lock_path() -> PathBuf {
    data_dir().join("session.lock")
}

/// 是否残留上次未正常退出的会话锁
pub fn has_stale_session() -> bool {
    session_lock_path().is_file()
}

/// 写入本次会话锁
pub fn write_session_lock() {
    let path = session_lock_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let _ = std::fs::write(&path, format!("{}\n{}\n", std::process::id(), secs));
}

/// 正常退出时清理会话锁
pub fn clear_session_lock() {
    let path = session_lock_path();
    if path.is_file() {
        let _ = std::fs::remove_file(path);
    }
}
