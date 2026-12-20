//! 统一过渡动画 helper（P3-M12）
//!
//! - 所有动画通过 `ctx.animate_bool_with_time` / `animate_value_with_time`，
//!   基于状态 id，避免每帧重置。
//! - `animation_enabled=false` 或 `reduced_motion=true` 时立即完成（无障碍/低性能模式）。

use egui::Context;

/// 默认动画时长（秒）
#[allow(dead_code)]
pub const DEFAULT_TIME: f32 = 0.15;

/// 是否允许动画（全局开关 + 减少动态效果）
pub fn motion_allowed(enabled: bool, reduced: bool) -> bool {
    enabled && !reduced
}

/// 布尔状态动画：返回 0..1 的插值（0=关闭态，1=开启态）
pub fn anim_bool(ctx: &Context, enabled: bool, reduced: bool, id: &str, target: bool, time: f32) -> f32 {
    if !motion_allowed(enabled, reduced) {
        return if target { 1.0 } else { 0.0 };
    }
    ctx.animate_bool_with_time(egui::Id::new(id), target, time)
}

/// 数值动画：从当前值平滑到 target（speed 越大越快）
#[allow(dead_code)]
pub fn anim_value(ctx: &Context, enabled: bool, reduced: bool, id: &str, target: f32, speed: f32) -> f32 {
    if !motion_allowed(enabled, reduced) {
        return target;
    }
    ctx.animate_value_with_time(egui::Id::new(id), target, 1.0 / speed.max(0.1))
}

/// 透明度动画辅助：把 0..1 的进度转成 Color32 的 alpha 乘数
pub fn alpha_at(progress: f32) -> f32 {
    progress.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motion_allowed_matrix() {
        assert!(motion_allowed(true, false));
        assert!(!motion_allowed(false, false));
        assert!(!motion_allowed(true, true));
        assert!(!motion_allowed(false, true));
    }

    #[test]
    fn alpha_clamps() {
        assert_eq!(alpha_at(-1.0), 0.0);
        assert_eq!(alpha_at(0.5), 0.5);
        assert_eq!(alpha_at(2.0), 1.0);
    }
}
