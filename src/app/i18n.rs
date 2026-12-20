//! 本地化（P3 重写）：JSON 自带语言名，语言文件编译进软件，加语言无需改代码。
//!
//! - `locales/*.json` 由 build.rs 自动扫描并 `include_str!` 编译进二进制；
//!   在 locales/ 放一个新 JSON（含 languageName/code/translations）即可加语言。
//! - 数据目录 `locales/` 下也可放 JSON 覆盖/新增语言（热加载，无需重编译）。
//! - JSON 格式：
//!   ```json
//!   { "languageName": "English", "englishName": "English", "code": "en-US",
//!     "translations": { "中文 key": "English value" } }
//!   ```
//! - `tr(key)` 未命中回退 key 本身（中文），保证渐进覆盖不破坏界面。

use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

// build.rs 生成：&[(&str 文件名, &str JSON 内容)]
include!(concat!(env!("OUT_DIR"), "/builtin_locales.rs"));

/// 单个语言文件解析结果
#[derive(Clone, Debug, Deserialize)]
pub struct LocaleFile {
    #[serde(default, rename = "languageName")]
    pub language_name: String,
    #[serde(default, rename = "englishName")]
    pub english_name: String,
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub translations: HashMap<String, String>,
}

/// 可供 UI 显示的语言信息
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageInfo {
    pub code: String,
    pub name: String,
    pub english_name: String,
    pub builtin: bool,
}

static DICT: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
static LANG: OnceLock<Mutex<String>> = OnceLock::new();

fn dict() -> &'static Mutex<HashMap<String, String>> {
    DICT.get_or_init(|| Mutex::new(HashMap::new()))
}
fn lang_cell() -> &'static Mutex<String> {
    LANG.get_or_init(|| Mutex::new("zh-CN".to_string()))
}

fn data_locale_dir() -> std::path::PathBuf {
    crate::persist::data_dir().join("locales")
}

/// 解析单个 JSON 内容（兼容旧格式：扁平 key→value 无 translations 字段）
fn parse_locale(text: &str) -> Result<LocaleFile, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("语言文件 JSON 错误：{e}"))?;
    let obj = value.as_object().ok_or_else(|| "语言文件根节点必须是对象".to_string())?;
    if obj.contains_key("translations") {
        let lf: LocaleFile = serde_json::from_value(value).map_err(|e| e.to_string())?;
        Ok(lf)
    } else {
        let mut translations = HashMap::new();
        for (k, v) in obj {
            if let Some(s) = v.as_str() {
                translations.insert(k.clone(), s.to_string());
            }
        }
        Ok(LocaleFile { language_name: String::new(), english_name: String::new(), code: String::new(), translations })
    }
}

/// 内置语言 + 数据目录语言的并集（数据目录覆盖同名 code）
pub fn available_languages() -> Vec<LanguageInfo> {
    let mut map: HashMap<String, LanguageInfo> = HashMap::new();
    for (filename, content) in BUILTIN_LOCALES {
        if let Ok(lf) = parse_locale(content) {
            let code = if lf.code.is_empty() { filename.trim_end_matches(".json").to_string() } else { lf.code.clone() };
            let name = if lf.language_name.is_empty() { code.clone() } else { lf.language_name.clone() };
            let english_name = if lf.english_name.is_empty() { name.clone() } else { lf.english_name.clone() };
            map.insert(code.clone(), LanguageInfo { code, name, english_name, builtin: true });
        }
    }
    if let Ok(rd) = std::fs::read_dir(data_locale_dir()) {
        for entry in rd.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") { continue; }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            if let Ok(lf) = parse_locale(&text) {
                let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
                let code = if lf.code.is_empty() { stem.clone() } else { lf.code.clone() };
                if code.is_empty() { continue; }
                let builtin_meta = BUILTIN_LOCALES.iter()
                    .find(|(f, _)| *f == format!("{}.json", code) || *f == format!("{}.json", stem))
                    .and_then(|(_, c)| parse_locale(c).ok());
                let name = if !lf.language_name.is_empty() { lf.language_name.clone() }
                    else if let Some(b) = &builtin_meta { b.language_name.clone() } else { code.clone() };
                let english_name = if !lf.english_name.is_empty() { lf.english_name.clone() }
                    else if let Some(b) = &builtin_meta { b.english_name.clone() } else { name.clone() };
                map.insert(code.clone(), LanguageInfo { code, name, english_name, builtin: false });
            }
        }
    }
    let mut list: Vec<LanguageInfo> = map.into_values().collect();
    list.sort_by(|a, b| a.code.cmp(&b.code));
    list.sort_by_key(|l| if l.code == "zh-CN" { 0 } else { 1 });
    list
}

/// 首次启动：把内置语言文件释放到数据目录（允许用户编辑/新增）
pub fn ensure_files() {
    let dir = data_locale_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("[i18n] 无法创建语言目录：{e}");
        return;
    }
    for (filename, content) in BUILTIN_LOCALES {
        let path = dir.join(filename);
        if !path.exists() {
            if let Err(e) = std::fs::write(&path, content) {
                eprintln!("[i18n] 无法写入语言文件 {}：{e}", path.display());
            }
        }
    }
}

/// 加载指定语言（优先数据目录，其次内置），返回翻译条数
pub fn reload(code: &str) -> Result<usize, String> {
    let code = crate::model::normalize_language(code);
    let mut text: Option<String> = BUILTIN_LOCALES.iter()
        .find(|(filename, _)| filename.trim_end_matches(".json") == code)
        .map(|(_, c)| (*c).to_string());
    if text.is_none() {
        for (_, c) in BUILTIN_LOCALES {
            if let Ok(lf) = parse_locale(c) {
                if lf.code == code { text = Some((*c).to_string()); break; }
            }
        }
    }
    let user_path = data_locale_dir().join(format!("{code}.json"));
    if let Ok(t) = std::fs::read_to_string(&user_path) { text = Some(t); }
    let text = text.ok_or_else(|| format!("未找到语言：{code}"))?;
    let lf = parse_locale(&text)?;
    if std::env::var("MUSICLIST_DEBUG_I18N").is_ok() {
        eprintln!("[i18n] reload code={code} count={} sample={:?}", lf.translations.len(),
            lf.translations.get("标题"));
    }
    *dict().lock().map_err(|e| e.to_string())? = lf.translations.clone();
    *lang_cell().lock().map_err(|e| e.to_string())? = code;
    Ok(lf.translations.len())
}

/// 当前语言 code
pub fn current() -> String {
    lang_cell().lock().map(|s| s.clone()).unwrap_or_else(|_| "zh-CN".to_string())
}

/// 翻译：命中返回译文，未命中回退原文（中文）
pub fn tr(key: &str) -> String {
    if current() == "zh-CN" { return key.to_string(); }
    dict().lock().ok().and_then(|m| m.get(key).cloned()).unwrap_or_else(|| key.to_string())
}

/// 带占位符的翻译：按出现顺序把 `{}` / `{name}` / `{name:?}` 替换为 args
pub fn trf(key: &str, args: &[&dyn std::fmt::Display]) -> String {
    let t = tr(key);
    let chars: Vec<char> = t.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut ai = 0;
    while i < chars.len() {
        if chars[i] == '{' {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != '}' { j += 1; }
            if j < chars.len() {
                if ai < args.len() { out.push_str(&args[ai].to_string()); ai += 1; }
                else { for c in &chars[i..=j] { out.push(*c); } }
                i = j + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_locales_parse() {
        assert!(BUILTIN_LOCALES.len() >= 2);
        for (filename, content) in BUILTIN_LOCALES {
            let lf = parse_locale(content).unwrap();
            assert!(!lf.translations.is_empty(), "{} 无翻译", filename);
            assert!(!lf.code.is_empty(), "{} 缺 code", filename);
            assert!(!lf.language_name.is_empty(), "{} 缺 languageName", filename);
        }
    }

    #[test]
    fn available_languages_dynamic() {
        let langs = available_languages();
        assert!(langs.iter().any(|l| l.code == "zh-CN"));
        assert!(langs.iter().any(|l| l.code == "en-US"));
        assert!(langs.iter().any(|l| l.name == "中文"));
    }

    #[test]
    fn trf_replaces_in_order() {
        *dict().lock().unwrap() = {
            let mut m = HashMap::new();
            m.insert("测试 {} 和 {}".to_string(), "Test {} and {}".to_string());
            m
        };
        *lang_cell().lock().unwrap() = "en-US".to_string();
        assert_eq!(trf("测试 {} 和 {}", &[&1, &2]), "Test 1 and 2");
        *lang_cell().lock().unwrap() = "zh-CN".to_string();
        dict().lock().unwrap().clear();
    }
}
