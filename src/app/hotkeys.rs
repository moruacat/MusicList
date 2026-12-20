//! 快捷键绑定：格式化、解析、匹配与录制控件

use crate::app::i18n::trf;
use crate::app::theme::Palette;
use egui::{Align2, Context, CornerRadius, FontId, Key, Modifiers, Sense, Stroke, StrokeKind, Ui};

pub fn key_name(key: Key) -> &'static str {
    match key {
        Key::ArrowDown => "ArrowDown",
        Key::ArrowLeft => "ArrowLeft",
        Key::ArrowRight => "ArrowRight",
        Key::ArrowUp => "ArrowUp",
        Key::Escape => "Escape",
        Key::Tab => "Tab",
        Key::Backspace => "Backspace",
        Key::Enter => "Enter",
        Key::Space => "Space",
        Key::Insert => "Insert",
        Key::Delete => "Delete",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "PageUp",
        Key::PageDown => "PageDown",
        Key::Colon => ":",
        Key::Comma => ",",
        Key::Backslash => "\\",
        Key::Slash => "/",
        Key::Pipe => "|",
        Key::Questionmark => "?",
        Key::Exclamationmark => "!",
        Key::OpenBracket => "[",
        Key::CloseBracket => "]",
        Key::OpenCurlyBracket => "{",
        Key::CloseCurlyBracket => "}",
        Key::Backtick => "`",
        Key::Minus => "-",
        Key::Period => ".",
        Key::Plus => "Plus",
        Key::Equals => "=",
        Key::Semicolon => ";",
        Key::Quote => "'",
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        Key::A => "A",
        Key::B => "B",
        Key::C => "C",
        Key::D => "D",
        Key::E => "E",
        Key::F => "F",
        Key::G => "G",
        Key::H => "H",
        Key::I => "I",
        Key::J => "J",
        Key::K => "K",
        Key::L => "L",
        Key::M => "M",
        Key::N => "N",
        Key::O => "O",
        Key::P => "P",
        Key::Q => "Q",
        Key::R => "R",
        Key::S => "S",
        Key::T => "T",
        Key::U => "U",
        Key::V => "V",
        Key::W => "W",
        Key::X => "X",
        Key::Y => "Y",
        Key::Z => "Z",
        Key::F1 => "F1",
        Key::F2 => "F2",
        Key::F3 => "F3",
        Key::F4 => "F4",
        Key::F5 => "F5",
        Key::F6 => "F6",
        Key::F7 => "F7",
        Key::F8 => "F8",
        Key::F9 => "F9",
        Key::F10 => "F10",
        Key::F11 => "F11",
        Key::F12 => "F12",
        Key::F13 => "F13",
        Key::F14 => "F14",
        Key::F15 => "F15",
        Key::F16 => "F16",
        Key::F17 => "F17",
        Key::F18 => "F18",
        Key::F19 => "F19",
        Key::F20 => "F20",
        Key::F21 => "F21",
        Key::F22 => "F22",
        Key::F23 => "F23",
        Key::F24 => "F24",
        Key::F25 => "F25",
        Key::F26 => "F26",
        Key::F27 => "F27",
        Key::F28 => "F28",
        Key::F29 => "F29",
        Key::F30 => "F30",
        Key::F31 => "F31",
        Key::F32 => "F32",
        Key::F33 => "F33",
        Key::F34 => "F34",
        Key::F35 => "F35",
        _ => "?",
    }
}

pub fn parse_key_name(name: &str) -> Option<Key> {
    let upper = name.to_ascii_uppercase();
    let key = match upper.as_str() {
        "ARROWDOWN" => Key::ArrowDown,
        "ARROWLEFT" => Key::ArrowLeft,
        "ARROWRIGHT" => Key::ArrowRight,
        "ARROWUP" => Key::ArrowUp,
        "ESCAPE" | "ESC" => Key::Escape,
        "TAB" => Key::Tab,
        "BACKSPACE" => Key::Backspace,
        "ENTER" | "RETURN" => Key::Enter,
        "SPACE" => Key::Space,
        "INSERT" => Key::Insert,
        "DELETE" | "DEL" => Key::Delete,
        "HOME" => Key::Home,
        "END" => Key::End,
        "PAGEUP" => Key::PageUp,
        "PAGEDOWN" => Key::PageDown,
        ":" => Key::Colon,
        "," => Key::Comma,
        "\\" => Key::Backslash,
        "/" => Key::Slash,
        "|" => Key::Pipe,
        "?" => Key::Questionmark,
        "!" => Key::Exclamationmark,
        "[" => Key::OpenBracket,
        "]" => Key::CloseBracket,
        "{" => Key::OpenCurlyBracket,
        "}" => Key::CloseCurlyBracket,
        "`" => Key::Backtick,
        "-" => Key::Minus,
        "." => Key::Period,
        "PLUS" => Key::Plus,
        "=" => Key::Equals,
        ";" => Key::Semicolon,
        "'" => Key::Quote,
        "0" => Key::Num0,
        "1" => Key::Num1,
        "2" => Key::Num2,
        "3" => Key::Num3,
        "4" => Key::Num4,
        "5" => Key::Num5,
        "6" => Key::Num6,
        "7" => Key::Num7,
        "8" => Key::Num8,
        "9" => Key::Num9,
        "A" => Key::A,
        "B" => Key::B,
        "C" => Key::C,
        "D" => Key::D,
        "E" => Key::E,
        "F" => Key::F,
        "G" => Key::G,
        "H" => Key::H,
        "I" => Key::I,
        "J" => Key::J,
        "K" => Key::K,
        "L" => Key::L,
        "M" => Key::M,
        "N" => Key::N,
        "O" => Key::O,
        "P" => Key::P,
        "Q" => Key::Q,
        "R" => Key::R,
        "S" => Key::S,
        "T" => Key::T,
        "U" => Key::U,
        "V" => Key::V,
        "W" => Key::W,
        "X" => Key::X,
        "Y" => Key::Y,
        "Z" => Key::Z,
        "F1" => Key::F1,
        "F2" => Key::F2,
        "F3" => Key::F3,
        "F4" => Key::F4,
        "F5" => Key::F5,
        "F6" => Key::F6,
        "F7" => Key::F7,
        "F8" => Key::F8,
        "F9" => Key::F9,
        "F10" => Key::F10,
        "F11" => Key::F11,
        "F12" => Key::F12,
        "F13" => Key::F13,
        "F14" => Key::F14,
        "F15" => Key::F15,
        "F16" => Key::F16,
        "F17" => Key::F17,
        "F18" => Key::F18,
        "F19" => Key::F19,
        "F20" => Key::F20,
        "F21" => Key::F21,
        "F22" => Key::F22,
        "F23" => Key::F23,
        "F24" => Key::F24,
        "F25" => Key::F25,
        "F26" => Key::F26,
        "F27" => Key::F27,
        "F28" => Key::F28,
        "F29" => Key::F29,
        "F30" => Key::F30,
        "F31" => Key::F31,
        "F32" => Key::F32,
        "F33" => Key::F33,
        "F34" => Key::F34,
        "F35" => Key::F35,
        _ => return None,
    };
    Some(key)
}

/// 将按键事件格式化为绑定字符串，如 "Ctrl+O"、"Space"、"F1"、"["
pub fn format_binding(key: Key, modifiers: Modifiers) -> String {
    let mut s = String::new();
    if modifiers.ctrl {
        s.push_str("Ctrl+");
    }
    if modifiers.alt {
        s.push_str("Alt+");
    }
    if modifiers.shift {
        s.push_str("Shift+");
    }
    if modifiers.command && !modifiers.ctrl {
        s.push_str("Cmd+");
    }
    s.push_str(key_name(key));
    s
}

/// 解析绑定字符串为 (键, Ctrl, Alt, Shift)
pub fn parse_binding(binding: &str) -> Option<(Key, bool, bool, bool)> {
    let trimmed = binding.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parts: Vec<&str> = trimmed.split('+').collect();
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    for part in &parts[..parts.len().saturating_sub(1)] {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "cmd" | "command" => ctrl = true,
            "alt" | "option" => alt = true,
            "shift" => shift = true,
            _ => {}
        }
    }
    let key = parse_key_name(parts.last()?)?;
    Some((key, ctrl, alt, shift))
}

/// 绑定是否在当前帧被按下
pub fn is_pressed(ctx: &Context, binding: &str) -> bool {
    let Some((key, ctrl, alt, shift)) = parse_binding(binding) else {
        return false;
    };
    ctx.input(|i| {
        i.key_pressed(key)
            && i.modifiers.ctrl == ctrl
            && i.modifiers.alt == alt
            && i.modifiers.shift == shift
    })
}

/// 两个绑定是否等价（按键 + Ctrl/Alt/Shift 完全相同）
pub fn same_binding(a: &str, b: &str) -> bool {
    match (parse_binding(a), parse_binding(b)) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

/// 单曲按钮绑定的保留键检查（主键盘 1-9、Shift+数字快速播放、基础导航键、内置 Ctrl 组合）
pub fn reserved_track_binding_reason(binding: &str) -> Option<&'static str> {
    let (key, ctrl, alt, shift) = parse_binding(binding)?;
    let bare = !ctrl && !alt && !shift;
    if bare
        && matches!(
            key,
            Key::Num1
                | Key::Num2
                | Key::Num3
                | Key::Num4
                | Key::Num5
                | Key::Num6
                | Key::Num7
                | Key::Num8
                | Key::Num9
        )
    {
        return Some("主键盘区 1-9 保留给音效板触发");
    }
    if shift
        && !ctrl
        && !alt
        && matches!(
            key,
            Key::Num0
                | Key::Num1
                | Key::Num2
                | Key::Num3
                | Key::Num4
                | Key::Num5
                | Key::Num6
                | Key::Num7
                | Key::Num8
                | Key::Num9
        )
    {
        return Some("Shift+数字保留给快速序号播放（按住 Shift 输入序号）");
    }
    if bare
        && matches!(
            key,
            Key::Escape
                | Key::Enter
                | Key::Tab
                | Key::Backspace
                | Key::Space
                | Key::Comma
                | Key::Period
                | Key::PageUp
                | Key::PageDown
        )
    {
        return Some("基础操作 / 内置快捷键为保留键");
    }
    if ctrl
        && !alt
        && ((!shift && matches!(key, Key::S | Key::F | Key::K | Key::Z | Key::Y))
            || (shift && key == Key::Z))
    {
        return Some("内置 Ctrl 快捷键（保存 / 搜索 / 命令面板 / 撤销重做）");
    }
    None
}

/// 校验单曲按钮绑定：不得使用保留键，且不得与设置中的快捷键、
/// 节目快捷键或其他曲目的绑定冲突
pub fn validate_track_binding(
    data: &crate::model::AppData,
    binding: &str,
    track_id: u64,
) -> Result<(), String> {
    let trimmed = binding.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    if parse_binding(trimmed).is_none() {
        return Err(format!("无法识别的按键绑定：{trimmed}"));
    }
    if let Some(reason) = reserved_track_binding_reason(trimmed) {
        return Err(format!("{reason}，不能绑定为曲目快捷键"));
    }
    let hk = &data.settings.hotkeys;
    let settings_keys: [(&str, &str); 9] = [
        ("播放 / 暂停", &hk.play_pause),
        ("停止", &hk.stop),
        ("上一首", &hk.prev_track),
        ("下一首", &hk.next_track),
        ("添加音频文件", &hk.add_files),
        ("音效板上一页", &hk.sfx_page_prev),
        ("音效板下一页", &hk.sfx_page_next),
        ("起点到播放头", &hk.region_start_to_playhead),
        ("终点到播放头", &hk.region_end_to_playhead),
    ];
    for (name, val) in settings_keys {
        if !val.trim().is_empty() && same_binding(trimmed, val) {
            return Err(format!("与设置中的快捷键「{name}」（{val}）冲突"));
        }
    }
    for project in &data.projects {
        for program in &project.programs {
            if let Some(ph) = &program.hotkey {
                if same_binding(trimmed, ph) {
                    return Err(format!(
                        "与节目快捷键「{}」（{}）冲突",
                        program.name, ph
                    ));
                }
            }
            for t in program.playlist.iter().chain(program.soundboard.iter()) {
                if t.id == track_id {
                    continue;
                }
                if let Some(th) = &t.hotkey {
                    if same_binding(trimmed, th) {
                        return Err(trf("已被曲目「{}」占用（{}）", &[&t.title, &th]));
                    }
                }
            }
        }
    }
    for t in &data.player.queue {
        if t.id == track_id {
            continue;
        }
        if let Some(th) = &t.hotkey {
            if same_binding(trimmed, th) {
                return Err(trf("已被曲目「{}」占用（{}）", &[&t.title, &th]));
            }
        }
    }
    Ok(())
}

pub fn binding_display(binding: &str) -> String {
    if binding.trim().is_empty() {
        "未绑定".to_string()
    } else {
        binding.to_string()
    }
}

/// 快捷键录制按钮（固定宽度，避免布局跳动）；返回 true 表示被点击
pub fn recorder_button(ui: &mut Ui, p: &Palette, binding: &str, recording: bool) -> bool {
    let label = if recording {
        "按下按键…".to_string()
    } else {
        binding_display(binding)
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(150.0, 26.0), Sense::click());
    let painter = ui.painter();
    let bg = if recording {
        p.selection
    } else if resp.hovered() {
        p.tile_hover
    } else {
        p.input_bg
    };
    painter.rect_filled(rect, CornerRadius::same(6), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(
            1.0_f32,
            if recording { p.accent } else { p.border },
        ),
        StrokeKind::Inside,
    );
    let text_color = if recording {
        p.accent
    } else if binding.trim().is_empty() {
        p.text_tertiary
    } else {
        p.text
    };
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.5),
        text_color,
    );
    resp.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binding_roundtrip() {
        let cases = [
            (Key::Space, Modifiers::NONE, "Space"),
            (Key::O, Modifiers::CTRL, "Ctrl+O"),
            (Key::F1, Modifiers::NONE, "F1"),
            (Key::Num5, Modifiers::NONE, "5"),
            (Key::OpenBracket, Modifiers::NONE, "["),
            (Key::K, Modifiers::CTRL | Modifiers::SHIFT, "Ctrl+Shift+K"),
            (Key::ArrowDown, Modifiers::NONE, "ArrowDown"),
        ];
        for (key, modifiers, expected) in cases {
            let text = format_binding(key, modifiers);
            assert_eq!(text, expected);
            let parsed = parse_binding(&text).unwrap();
            assert_eq!(parsed.0, key);
        }
        assert!(parse_binding("").is_none());
        assert!(parse_binding("Ctrl+").is_none());
    }

    #[test]
    fn track_binding_validation() {
        use crate::model::{AppData, Program, Project, ProjectStorage, TrackItem};
        use std::path::PathBuf;
        let mut data = AppData::default();
        let mut prog = Program::new(2, "节目".into());
        prog.playlist.push(TrackItem::new(10, PathBuf::from("a.wav")));
        prog.playlist.push(TrackItem::new(11, PathBuf::from("b.wav")));
        prog.hotkey = Some("F1".into());
        let mut project = Project::new(1, "项目".into(), ProjectStorage::Internal);
        project.programs.push(prog);
        data.projects.push(project);
        data.player.queue.push(TrackItem::new(20, PathBuf::from("q.wav")));
        // 默认设置含 Space / Arrow / Ctrl+O 等
        assert!(validate_track_binding(&data, "F5", 10).is_ok());
        assert!(validate_track_binding(&data, "Ctrl+Shift+K", 10).is_ok());
        assert!(validate_track_binding(&data, "Ctrl+Shift+1", 10).is_ok());
        assert!(validate_track_binding(&data, "", 10).is_ok());
        // 主键盘区 1-9 保留
        for b in ["1", "5", "9"] {
            let e = validate_track_binding(&data, b, 10).unwrap_err();
            assert!(e.contains("1-9"), "{e}");
        }
        // Shift+数字 保留给快速序号播放（Ctrl+数字 不再保留，可绑定）
        let e = validate_track_binding(&data, "Shift+2", 10).unwrap_err();
        assert!(e.contains("快速序号"), "{e}");
        assert!(validate_track_binding(&data, "Ctrl+2", 10).is_ok());
        // 基础操作保留键
        for b in ["Space", "Escape", "Enter", "Tab", ",", "PageDown"] {
            assert!(validate_track_binding(&data, b, 10).is_err(), "{b}");
        }
        // 设置中的全局快捷键冲突（默认 Space / Arrow / Ctrl+O）
        let e = validate_track_binding(&data, "Space", 10).unwrap_err();
        assert!(e.contains("保留") || e.contains("设置"), "{e}");
        data.settings.hotkeys.play_pause = "P".into();
        let e = validate_track_binding(&data, "P", 10).unwrap_err();
        assert!(e.contains("设置中的快捷键"), "{e}");
        // 节目快捷键冲突
        let e = validate_track_binding(&data, "F1", 10).unwrap_err();
        assert!(e.contains("节目快捷键"), "{e}");
        // 其他曲目占用（含队列）
        data.projects[0].programs[0].playlist[1].hotkey = Some("F6".into());
        let e = validate_track_binding(&data, "F6", 10).unwrap_err();
        assert!(e.contains("已被曲目"), "{e}");
        data.player.queue[0].hotkey = Some("F7".into());
        let e = validate_track_binding(&data, "F7", 10).unwrap_err();
        assert!(e.contains("已被曲目"), "{e}");
        // 自己占用允许重新绑定同一键（更新自身）
        data.projects[0].programs[0].playlist[0].hotkey = Some("F8".into());
        assert!(validate_track_binding(&data, "F8", 10).is_ok());
        // 冲突判断按解析后的按键 + 修饰键，大小写不敏感
        assert!(same_binding("ctrl+shift+k", "Ctrl+Shift+K"));
        assert!(!same_binding("K", "Ctrl+K"));
    }
}
