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
                .map_err(|e| format!("无法创建目录 {}：{e}", parent.display()))?;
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
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建数据目录 {}：{e}", dir.display()))?;
    let json = serde_json::to_string_pretty(data).map_err(|e| format!("序列化失败：{e}"))?;
    write_json_atomic(&dir.join("data.json"), &json)?;
    for project in &data.projects {
        if let Err(e) = save_project_to_storage(project) {
            eprintln!("[MusicList] 保存项目「{}」到存储位置失败：{e}", project.name);
        }
    }
    Ok(())
}
