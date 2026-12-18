//! Windows 集成：音频文件格式关联（仅写入当前用户 HKCU，不覆盖已有默认关联）

use crate::audio::decode::AUDIO_EXTENSIONS;

pub const PROG_ID: &str = "MusicList.AudioFile";

#[derive(Clone, Copy, Debug, Default)]
pub struct AssocStatus {
    /// 已指向 MusicList 的扩展名数量
    pub linked: usize,
    /// 支持的音频扩展名总数
    pub total: usize,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AssocResult {
    /// 本次新关联的扩展名数量
    pub linked: usize,
    /// 因用户已有其他默认关联而跳过的数量
    pub skipped: usize,
}

#[cfg(target_os = "windows")]
fn run_reg(args: &[&str]) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("reg")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("无法调用注册表工具：{e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// 读取 HKCU\Software\Classes\<ext> 的默认值；不存在时返回 None
#[cfg(target_os = "windows")]
fn ext_default_value(ext: &str) -> Option<String> {
    let key = format!("HKCU\\Software\\Classes\\.{ext}");
    let Ok(out) = run_reg(&["query", &key, "/ve"]) else {
        return None;
    };
    for line in out.lines() {
        if let Some(pos) = line.find("REG_SZ") {
            return Some(line[pos + "REG_SZ".len()..].trim().to_string());
        }
    }
    Some(String::new())
}

#[cfg(not(target_os = "windows"))]
pub fn association_status() -> AssocStatus {
    AssocStatus {
        linked: 0,
        total: AUDIO_EXTENSIONS.len(),
    }
}

#[cfg(target_os = "windows")]
pub fn association_status() -> AssocStatus {
    let linked = AUDIO_EXTENSIONS
        .iter()
        .filter(|ext| {
            ext_default_value(ext)
                .map(|v| v.eq_ignore_ascii_case(PROG_ID))
                .unwrap_or(false)
        })
        .count();
    AssocStatus {
        linked,
        total: AUDIO_EXTENSIONS.len(),
    }
}

#[cfg(not(target_os = "windows"))]
pub fn register_audio_associations() -> Result<AssocResult, String> {
    Err("仅 Windows 支持文件关联".into())
}

#[cfg(target_os = "windows")]
pub fn register_audio_associations() -> Result<AssocResult, String> {
    let exe = std::env::current_exe().map_err(|e| format!("无法获取程序路径：{e}"))?;
    let exe_str = exe.to_string_lossy().to_string();
    let base = format!("HKCU\\Software\\Classes\\{PROG_ID}");
    run_reg(&["add", &base, "/ve", "/d", "MusicList 音频文件", "/f"])?;
    run_reg(&[
        "add",
        &format!("{base}\\DefaultIcon"),
        "/ve",
        "/d",
        &format!("{exe_str},0"),
        "/f",
    ])?;
    run_reg(&[
        "add",
        &format!("{base}\\shell\\open\\command"),
        "/ve",
        "/d",
        &format!("\"{exe_str}\" \"%1\""),
        "/f",
    ])?;

    let mut linked = 0;
    let mut skipped = 0;
    for ext in AUDIO_EXTENSIONS {
        // 不覆盖用户已有的其他默认关联
        let existing = ext_default_value(ext).unwrap_or_default();
        if !existing.is_empty() && !existing.eq_ignore_ascii_case(PROG_ID) {
            skipped += 1;
            continue;
        }
        let key = format!("HKCU\\Software\\Classes\\.{ext}");
        if run_reg(&["add", &key, "/ve", "/d", PROG_ID, "/f"]).is_ok() {
            linked += 1;
        }
    }
    Ok(AssocResult { linked, skipped })
}

#[cfg(not(target_os = "windows"))]
pub fn unregister_audio_associations() -> Result<usize, String> {
    Err("仅 Windows 支持文件关联".into())
}

#[cfg(target_os = "windows")]
pub fn unregister_audio_associations() -> Result<usize, String> {
    let mut removed = 0;
    for ext in AUDIO_EXTENSIONS {
        let is_ours = ext_default_value(ext)
            .map(|v| v.eq_ignore_ascii_case(PROG_ID))
            .unwrap_or(false);
        if is_ours {
            let key = format!("HKCU\\Software\\Classes\\.{ext}");
            if run_reg(&["delete", &key, "/ve", "/f"]).is_ok() {
                removed += 1;
            }
        }
    }
    let base = format!("HKCU\\Software\\Classes\\{PROG_ID}");
    let _ = run_reg(&["delete", &base, "/f"]);
    Ok(removed)
}
