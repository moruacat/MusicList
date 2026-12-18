use crate::model::{AppData, Project, ProjectStorage};
use std::path::{Path, PathBuf};

/// 数据目录：优先使用环境变量 MUSICLIST_DATA_DIR，Windows 默认为 %APPDATA%\MusicList，
/// 其他平台为 ~/.config/musiclist
pub fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("MUSICLIST_DATA_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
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
        Ok(data) => data,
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
