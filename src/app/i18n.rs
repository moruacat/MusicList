//! 本地化（P2-M8）：外部 JSON 文件式双语支持
//!
//! - 语言文件位于数据目录 `locales/zh-CN.json` / `locales/en-US.json`，
//!   首次启动从内置模板释放；key 为原始中文文本，value 为译文。
//! - `tr(key)` 在当前词典中查找，未命中则回退 key 本身（中文），
//!   因此未翻译的文本在英文模式下仍显示中文，不会变成乱码或空白。
//! - 修改语言文件后可在设置页点「重新加载语言文件」立即生效。

use crate::model::Language;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

static DICT: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
static LANG: OnceLock<Mutex<Language>> = OnceLock::new();

fn dict() -> &'static Mutex<HashMap<String, String>> {
    DICT.get_or_init(|| Mutex::new(HashMap::new()))
}
fn lang_cell() -> &'static Mutex<Language> {
    LANG.get_or_init(|| Mutex::new(Language::ZhCN))
}

/// 内置模板（首次启动时写入数据目录，之后以文件为准）
pub const ZH_TEMPLATE: &str = include_str!("../../locales/zh-CN.json");
pub const EN_TEMPLATE: &str = include_str!("../../locales/en-US.json");

fn locale_path(lang: Language) -> std::path::PathBuf {
    crate::persist::data_dir()
        .join("locales")
        .join(format!("{}.json", lang.code()))
}

/// 确保语言文件存在，并把内置模板写入（仅首次）
pub fn ensure_files() {
    let dir = crate::persist::data_dir().join("locales");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("[i18n] 无法创建语言目录：{e}");
        return;
    }
    for (lang, template) in [
        (Language::ZhCN, ZH_TEMPLATE),
        (Language::EnUS, EN_TEMPLATE),
    ] {
        let path = locale_path(lang);
        if !path.exists() {
            if let Err(e) = std::fs::write(&path, template) {
                eprintln!("[i18n] 无法写入语言文件 {}：{e}", path.display());
            }
        }
    }
}

/// 从文件重新加载当前语言的词典
pub fn reload(lang: Language) -> Result<usize, String> {
    ensure_files();
    let path = locale_path(lang);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("读取语言文件失败：{e}"))?;
    let value: Value = serde_json::from_str(&text).map_err(|e| format!("语言文件 JSON 错误：{e}"))?;
    let mut map = HashMap::new();
    if let Some(obj) = value.as_object() {
        for (k, v) in obj {
            if let Some(s) = v.as_str() {
                if !s.is_empty() {
                    map.insert(k.clone(), s.to_string());
                }
            }
        }
    }
    let count = map.len();
    *dict().lock().unwrap() = map;
    *lang_cell().lock().unwrap() = lang;
    Ok(count)
}

/// 当前语言
pub fn current() -> Language {
    *lang_cell().lock().unwrap()
}

/// 翻译：命中返回译文，未命中回退原文（中文）
pub fn tr(key: &str) -> String {
    if current() == Language::ZhCN {
        return key.to_string();
    }
    dict()
        .lock()
        .ok()
        .and_then(|m| m.get(key).cloned())
        .unwrap_or_else(|| key.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_templates_parse() {
        let zh: Value = serde_json::from_str(ZH_TEMPLATE).unwrap();
        let en: Value = serde_json::from_str(EN_TEMPLATE).unwrap();
        assert!(zh.as_object().unwrap().len() > 50);
        assert!(en.as_object().unwrap().len() > 50);
        // 每个中文 key 在英文文件里都有对应项（可为空字符串表示未翻译）
        for k in zh.as_object().unwrap().keys() {
            assert!(en.as_object().unwrap().contains_key(k), "missing key: {k}");
        }
    }
}
