//! 构建脚本：自动扫描 locales/*.json，生成内置语言列表。
//! 添加新语言只需在 locales/ 放一个 JSON 文件，无需修改任何 Rust 代码。

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=locales");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let locales_dir = manifest_dir.join("locales");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));

    let mut entries: Vec<(String, String)> = Vec::new();
    if let Ok(rd) = fs::read_dir(&locales_dir) {
        for entry in rd.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let filename = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
            // 用绝对路径，include_str! 在编译期嵌入文件内容
            let abs = path.to_string_lossy().replace('\\', "/");
            entries.push((filename, abs));
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut code = String::from(
        "// 由 build.rs 自动生成，请勿手动编辑。\n\
         // 添加语言：在 locales/ 放一个带 languageName/code/translations 的 JSON 即可。\n\
         pub static BUILTIN_LOCALES: &[(&str, &str)] = &[\n",
    );
    for (filename, abs) in &entries {
        code.push_str(&format!(
            "    (\"{}\", include_str!(\"{}\")),\n",
            filename, abs
        ));
    }
    code.push_str("];\n");

    let out_file = out_dir.join("builtin_locales.rs");
    fs::write(&out_file, code).expect("写入 builtin_locales.rs 失败");
}
