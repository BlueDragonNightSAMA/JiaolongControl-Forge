//! 界面动画：页面 / 弹窗过渡、侧栏选中标记滑动与图标微动效。
//!
//! 与 Argus 的动画设置语义对齐（跟随 Windows「动画效果」、关闭时直接到位），
//! 但实现为本项目的轻量 GPUI 补间：渲染时按时间计算插值，未结束才请求下一帧，
//! 静止时零开销；不修改滚动手感、不引入曲线动画档位。

use gpui::Window;
use std::time::{Duration, Instant};

const PAGE_MS: f32 = 180.0;
const MODAL_MS: f32 = 160.0;
const MARKER_MS: f32 = 200.0;
const ICON_MS: f32 = 140.0;

/// Windows「动画效果」系统开关（SPI_GETCLIENTAREAANIMATION）。
/// 读取失败时默认开启，避免禁用系统的机器完全失去反馈。
#[cfg(target_os = "windows")]
pub(super) fn windows_animations_enabled() -> bool {
    const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(
            ui_action: u32,
            ui_param: u32,
            pv_param: *mut core::ffi::c_void,
            f_win_ini: u32,
        ) -> i32;
    }
    let mut enabled = 1i32;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut enabled as *mut i32).cast(),
            0,
        ) != 0
            && enabled != 0
    }
}

#[cfg(not(target_os = "windows"))]
pub(super) fn windows_animations_enabled() -> bool {
    true
}

/// 三次缓出：起步轻快、落位柔和。
pub(super) fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// 返回 0..=1 的缓出进度，未结束时请求下一帧。
fn tick(
    window: &mut Window,
    started: &mut Option<Instant>,
    duration: Duration,
    enabled: bool,
) -> f32 {
    if !enabled {
        *started = None;
        return 1.0;
    }
    let Some(at) = *started else {
        return 1.0;
    };
    let t = at.elapsed().as_secs_f32() / duration.as_secs_f32();
    if t < 1.0 {
        window.request_animation_frame();
        ease_out(t)
    } else {
        *started = None;
        1.0
    }
}

#[derive(Default)]
pub(super) struct UiMotion {
    page_started: Option<Instant>,
    modal_started: Option<Instant>,
    modal_open: bool,
    marker_from: f32,
    marker_to: f32,
    marker_started: Option<Instant>,
    hover_key: Option<String>,
    hover_started: Option<Instant>,
}

impl UiMotion {
    pub(super) fn note_page_change(&mut self) {
        self.page_started = Some(Instant::now());
    }

    /// 仅在弹窗开关状态变化时启动过渡。
    pub(super) fn note_modal(&mut self, open: bool) {
        if self.modal_open != open {
            self.modal_open = open;
            self.modal_started = Some(Instant::now());
        }
    }

    pub(super) fn note_marker(&mut self, to: f32) {
        if (self.marker_to - to).abs() > 0.01 {
            self.marker_from = self.marker_value(false);
            self.marker_to = to;
            self.marker_started = Some(Instant::now());
        }
    }

    pub(super) fn note_hover(&mut self, key: Option<String>) {
        if self.hover_key != key {
            self.hover_key = key;
            self.hover_started = Some(Instant::now());
        }
    }

    fn marker_value(&self, enabled: bool) -> f32 {
        if !enabled {
            return self.marker_to;
        }
        match self.marker_started {
            Some(at) => {
                let t = (at.elapsed().as_secs_f32() * 1000.0 / MARKER_MS).clamp(0.0, 1.0);
                self.marker_from + (self.marker_to - self.marker_from) * ease_out(t)
            }
            None => self.marker_to,
        }
    }

    /// 页面切换：轻微淡入 + 上浮，避免整页闪切。
    pub(super) fn page_transition(&mut self, window: &mut Window, enabled: bool) -> (f32, f32) {
        let t = tick(
            window,
            &mut self.page_started,
            Duration::from_millis(PAGE_MS as u64),
            enabled,
        );
        (0.25 + 0.75 * t, (1.0 - t) * 6.0)
    }

    /// 弹窗 / 模态层淡入。
    pub(super) fn modal_opacity(&mut self, window: &mut Window, enabled: bool) -> f32 {
        tick(
            window,
            &mut self.modal_started,
            Duration::from_millis(MODAL_MS as u64),
            enabled,
        )
    }

    /// 侧栏选中标记的纵向位置（逻辑像素）。
    pub(super) fn marker_top(&mut self, window: &mut Window, enabled: bool) -> f32 {
        if !enabled {
            self.marker_started = None;
            return self.marker_to;
        }
        if let Some(at) = self.marker_started {
            let t = at.elapsed().as_secs_f32() * 1000.0 / MARKER_MS;
            if t < 1.0 {
                window.request_animation_frame();
                return self.marker_from
                    + (self.marker_to - self.marker_from) * ease_out(t);
            }
            self.marker_started = None;
        }
        self.marker_to
    }

    /// 图标悬停微动效：轻微放大，移出时回落。
    pub(super) fn icon_scale(
        &mut self,
        key: &str,
        window: &mut Window,
        enabled: bool,
    ) -> f32 {
        if !enabled {
            self.hover_started = None;
            return 1.0;
        }
        let hovering = self.hover_key.as_deref() == Some(key);
        let Some(at) = self.hover_started else {
            return if hovering { 1.12 } else { 1.0 };
        };
        let t = at.elapsed().as_secs_f32() * 1000.0 / ICON_MS;
        if t < 1.0 {
            window.request_animation_frame();
        } else {
            self.hover_started = None;
        }
        let t = ease_out(t);
        if hovering {
            1.0 + 0.12 * t
        } else {
            1.12 - 0.12 * t
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_out_is_bounded_and_monotonic() {
        assert_eq!(ease_out(-1.0), 0.0);
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        assert!(ease_out(0.25) > 0.25);
        assert!(ease_out(0.5) < ease_out(0.75));
    }

    #[test]
    fn marker_interpolates_from_previous_position() {
        let mut motion = UiMotion::default();
        motion.note_marker(40.0);
        assert_eq!(motion.marker_value(false), 40.0);
        motion.note_marker(120.0);
        let mid = motion.marker_value(true);
        assert!(mid >= 40.0 && mid <= 120.0);
    }
}
