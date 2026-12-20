//! 命令面板：命令定义、过滤与动作枚举

use crate::app::i18n::tr;
use crate::model::AppMode;

#[derive(Clone, Debug)]
pub enum PaletteAction {
    Undo,
    Redo,
    Save,
    PlayPause,
    Stop,
    PrevTrack,
    NextTrack,
    SwitchMode(AppMode),
    ToggleTheme,
    OpenSettings,
    OpenDevices,
    NewProject,
    OpenProject,
    AddFiles,
    AddFolder,
    NewProgram,
    NewGroup,
    ClearPlaylist,
    ToggleDuck,
    ToggleAutoDuck,
    ToggleAutoLimit,
    ToggleMasterEq,
    OpenWaveEditor,
    ExportRundownJson,
    ExportRundownCsv,
    ExportRundownCue,
    ImportRundown,
    ExportDiagnostics,
    ExportDiagnosticsJson,
}

#[derive(Clone, Debug)]
pub struct PaletteCommand {
    pub category: String,
    pub title: String,
    pub shortcut: &'static str,
    pub action: PaletteAction,
    pub keywords: &'static str,
}

fn cmd(
    category: &str,
    title: &str,
    shortcut: &'static str,
    action: PaletteAction,
    keywords: &'static str,
) -> PaletteCommand {
    PaletteCommand {
        category: category.to_string(),
        title: title.to_string(),
        shortcut,
        action,
        keywords,
    }
}

/// 根据当前模式生成命令列表
pub fn build_commands(mode: AppMode) -> Vec<PaletteCommand> {
    let mut list = vec![
        cmd(&tr("编辑"), &tr("撤销"), "Ctrl+Z", PaletteAction::Undo, "undo 回退"),
        cmd(&tr("编辑"), &tr("重做"), "Ctrl+Y", PaletteAction::Redo, "redo 恢复"),
        cmd(&tr("编辑"), &tr("保存当前项目与配置"), "Ctrl+S", PaletteAction::Save, "save 写入"),
        cmd(&tr("播放"), &tr("播放 / 暂停"), "Space", PaletteAction::PlayPause, "play pause 继续"),
        cmd(&tr("播放"), &tr("停止播放"), "", PaletteAction::Stop, "stop 停止"),
        cmd(&tr("播放"), &tr("上一首"), "←", PaletteAction::PrevTrack, "prev 上一条"),
        cmd(&tr("播放"), &tr("下一首"), "→", PaletteAction::NextTrack, "next 下一条"),
        cmd(&tr("播放"), &tr("切换手动闪避"), "Alt", PaletteAction::ToggleDuck, "duck 闪避 压低音乐"),
        cmd(&tr("工作区"), &tr("切换到首页"), "", PaletteAction::SwitchMode(AppMode::Home), "home 首页"),
        cmd(&tr("工作区"), &tr("切换到项目模式"), "", PaletteAction::SwitchMode(AppMode::Project), "project 排歌 项目"),
        cmd(&tr("工作区"), &tr("切换到播放器模式"), "", PaletteAction::SwitchMode(AppMode::Player), "player 播放器"),
        cmd(&tr("文件"), &tr("新建项目…"), "", PaletteAction::NewProject, "new project 创建"),
        cmd(&tr("文件"), &tr("打开项目…"), "", PaletteAction::OpenProject, "open project 导入"),
        cmd(&tr("文件"), &tr("添加音频文件到当前列表"), "Ctrl+O", PaletteAction::AddFiles, "add files 音乐 音效"),
        cmd(&tr("文件"), &tr("添加音频文件夹到当前列表"), "", PaletteAction::AddFolder, "add folder 目录"),
        cmd(&tr("项目"), &tr("新建节目…"), "", PaletteAction::NewProgram, "program 节目"),
        cmd(&tr("项目"), &tr("新建音乐组…"), "", PaletteAction::NewGroup, "group 分组"),
        cmd(&tr("项目"), &tr("清空当前播放列表"), "", PaletteAction::ClearPlaylist, "clear 清空"),
        cmd(&tr("项目"), &tr("编辑选中曲目的波形与区段…"), "", PaletteAction::OpenWaveEditor, "waveform 波形 区段 选取"),
        cmd(&tr("项目"), &tr("导出节目单 (JSON 完整快照)…"), "", PaletteAction::ExportRundownJson, "export rundown json 节目单 导出"),
        cmd(&tr("项目"), &tr("导出节目单 (CSV 表格)…"), "", PaletteAction::ExportRundownCsv, "export rundown csv 节目单 导出"),
        cmd(&tr("项目"), &tr("导出可打印 cue 表 (HTML)…"), "", PaletteAction::ExportRundownCue, "export cue print html 节目单 导出"),
        cmd(&tr("项目"), &tr("导入节目单 (JSON / CSV)…"), "", PaletteAction::ImportRundown, "import rundown json csv 节目单 导入"),
        cmd(&tr("设置"), &tr("导出诊断报告 (文本)…"), "", PaletteAction::ExportDiagnostics, "diagnostics export log 日志 诊断 报告"),
        cmd(&tr("设置"), &tr("导出诊断报告 (JSON)…"), "", PaletteAction::ExportDiagnosticsJson, "diagnostics export json 日志 诊断 报告"),
        cmd(&tr("设置"), &tr("打开设置"), "", PaletteAction::OpenSettings, "settings 设置"),
        cmd(&tr("设置"), &tr("音频输出设备…"), "", PaletteAction::OpenDevices, "device audio 设备 输出"),
        cmd(&tr("设置"), &tr("切换深色 / 浅色主题"), "", PaletteAction::ToggleTheme, "theme dark light 主题 外观"),
        cmd(&tr("音频"), &tr("开关音效压低音乐（闪避）"), "", PaletteAction::ToggleAutoDuck, "duck 自动压低 音效"),
        cmd(&tr("音频"), &tr("开关自动压制（限幅）"), "", PaletteAction::ToggleAutoLimit, "limiter 限幅 过载"),
        cmd(&tr("音频"), &tr("开关总均衡器"), "", PaletteAction::ToggleMasterEq, "eq 均衡器 总均衡"),
    ];
    // 根据模式微调标题
    match mode {
        AppMode::Project => {
            for c in &mut list {
                if c.title.starts_with("添加音频") {
                    c.title = c.title.replace("当前列表", "播放列表 / 音效板");
                }
            }
        }
        AppMode::Player => {
            for c in &mut list {
                if c.title.starts_with("添加音频") {
                    c.title = c.title.replace("当前列表", "播放队列 / 音乐库");
                }
            }
        }
        AppMode::Home => {}
    }
    list
}

/// 按关键词过滤命令，返回命令在列表中的索引（按相关度与原始顺序排序）
pub fn filter_commands(commands: &[PaletteCommand], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return (0..commands.len()).collect();
    }
    let tokens: Vec<&str> = q.split_whitespace().collect();
    let mut scored: Vec<(i32, usize)> = Vec::new();
    for (i, c) in commands.iter().enumerate() {
        let title_l = c.title.to_lowercase();
        let hay = format!(
            "{} {} {} {}",
            c.category,
            c.title,
            c.shortcut,
            c.keywords
        )
        .to_lowercase();
        if !tokens.iter().all(|t| hay.contains(t)) {
            continue;
        }
        let mut score = 0i32;
        if title_l == q {
            score += 100;
        } else if title_l.starts_with(&q) {
            score += 60;
        } else if title_l.contains(&q) {
            score += 30;
        }
        for t in &tokens {
            if title_l.contains(t) {
                score += 10;
            }
            if c.category.to_lowercase().contains(t) {
                score += 4;
            }
        }
        scored.push((score, i));
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, i)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_filter_matches_chinese_and_keywords() {
        let cmds = build_commands(AppMode::Project);
        let r = filter_commands(&cmds, "撤销");
        assert!(!r.is_empty());
        assert!(cmds[r[0]].title.contains("撤销"));
        let r = filter_commands(&cmds, "duck");
        assert!(r.iter().any(|i| matches!(cmds[*i].action, PaletteAction::ToggleDuck)));
        let r = filter_commands(&cmds, "waveform");
        assert!(r.iter().any(|i| matches!(cmds[*i].action, PaletteAction::OpenWaveEditor)));
        assert!(filter_commands(&cmds, "不存在的命令xyz").is_empty());
    }
}
