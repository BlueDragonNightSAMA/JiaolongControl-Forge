//! 浮窗 OSD 覆盖层：动画状态机、渲染与弹窗窗口去边框。
//! 从 `app.rs` 拆出，保持纯 Rust + GPUI、零额外依赖。

use super::logo_vector;
use crate::config::OsdStyle;
use gpui::{
    div, linear_color_stop, linear_gradient, point, prelude::*, px, rgba, rgb, AnyElement, Bounds,
    Context, FontWeight, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, PathBuilder,
    Render, Rgba, Size, Window,
};

pub(super) enum OsdInteraction {
    None,
    Volume {
        percent: u8,
        muted: bool,
    },
    Keyboard {
        level: u8,
    },
    Media {
        playing: bool,
        position_ms: Option<u64>,
        duration_ms: Option<u64>,
        sampled_at: Option<std::time::Instant>,
    },
}

fn format_media_time(ms: u64) -> String {
    let total_secs = ms / 1000;
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}

fn live_media_position(
    position_ms: Option<u64>,
    duration_ms: Option<u64>,
    playing: bool,
    sampled_at: Option<std::time::Instant>,
) -> Option<(u64, u64, f32)> {
    let pos = position_ms?;
    let dur = duration_ms.filter(|&d| d > 0)?;
    let extra = if playing {
        sampled_at.map_or(0, |t| t.elapsed().as_millis() as u64)
    } else {
        0
    };
    let live = pos.saturating_add(extra).min(dur);
    let ratio = (live as f64 / dur as f64).clamp(0.0, 1.0) as f32;
    Some((live, dur, ratio))
}

struct OsdAnimState {
    expand_t: f32,
    content_alpha: f32,
    hold_remaining: f32,
    finished: bool,
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn osd_anim_state(elapsed_s: f32, anim_s: f32, hold_s: f32) -> OsdAnimState {
    let anim_s = anim_s.max(0.05);
    let hold_s = hold_s.max(0.1);
    if elapsed_s < anim_s {
        let p = (elapsed_s / anim_s).clamp(0.0, 1.0);
        let expand_raw = (p / 0.68).clamp(0.0, 1.0);
        let expand_t = 1.0 - (1.0 - expand_raw).powi(3);
        let content_alpha = smoothstep(0.38, 1.0, p);
        OsdAnimState {
            expand_t,
            content_alpha,
            hold_remaining: 1.0,
            finished: false,
        }
    } else if elapsed_s < anim_s + hold_s {
        let hold_elapsed = (elapsed_s - anim_s) / hold_s;
        OsdAnimState {
            expand_t: 1.0,
            content_alpha: 1.0,
            hold_remaining: (1.0 - hold_elapsed).clamp(0.0, 1.0),
            finished: false,
        }
    } else if elapsed_s < anim_s * 2.0 + hold_s {
        // Exact mirror reverse of enter: fade text out first, then collapse ribbon back to center.
        let q = (1.0 - (elapsed_s - anim_s - hold_s) / anim_s).clamp(0.0, 1.0);
        let expand_raw = (q / 0.68).clamp(0.0, 1.0);
        let expand_t = 1.0 - (1.0 - expand_raw).powi(3);
        let content_alpha = smoothstep(0.38, 1.0, q);
        OsdAnimState {
            expand_t,
            content_alpha,
            hold_remaining: 0.0,
            finished: false,
        }
    } else {
        OsdAnimState {
            expand_t: 0.0,
            content_alpha: 0.0,
            hold_remaining: 0.0,
            finished: true,
        }
    }
}

pub(super) struct OsdOverlay {
    pub(super) title: String,
    pub(super) subtitle: String,
    pub(super) interaction: OsdInteraction,
    /// 扩展信息 chip 行（温度 / 风扇 / 电量等，参考 Smooth 的信息胶囊）。
    pub(super) stats: Vec<(String, String)>,
    /// 当前系统 / 应用主题是否为深色（Smooth 胶囊据此切换配色）。
    pub(super) dark: bool,
    pub(super) accent: u32,
    pub(super) opacity: u8,
    pub(super) scale: f32,
    /// 浮窗外形：经典棱形飘带 / 灵动胶囊 / Smooth 胶囊。
    pub(super) style: OsdStyle,
    pub(super) started_at: std::time::Instant,
    pub(super) anim_duration: std::time::Duration,
    pub(super) hold_duration: std::time::Duration,
    pub(super) closing: bool,
    pub(super) dragging_volume: bool,
}

/// 胶囊类浮窗的玻璃调色板：胶囊是逐像素透明的独立浮窗，
/// 表面用半透明玻璃底色 + 顶部玻璃高光 + 亮边描边表现质感，
/// 桌面内容可透过胶囊隐约显示；文字层独立于底色不参与半透明叠加，保证可读性。
/// Smooth 胶囊提供浅色 / 深色两套配色，随系统主题切换。
struct CapsulePalette {
    top: Rgba,
    bottom: Rgba,
    sheen: Rgba,
    rim: Rgba,
    highlight: Rgba,
    subtext: Rgba,
    text: Rgba,
    chip_bg: Rgba,
    chip_text: Rgba,
}

fn capsule_palette() -> CapsulePalette {
    CapsulePalette {
        // 亚克力半透明：上部 72%、下部 62% 不透明的深蓝灰玻璃底
        top: rgba(0x2A3040B8),
        bottom: rgba(0x1519259E),
        // 顶部玻璃光泽（向下渐隐）
        sheen: rgba(0xFFFFFF33),
        rim: rgba(0xFFFFFF5E),
        highlight: rgba(0xFFFFFF73),
        subtext: rgba(0xE4E8F2F2),
        text: rgba(0xFFFFFF),
        chip_bg: rgba(0xFFFFFF1F),
        chip_text: rgba(0xE4E8F2F2),
    }
}

/// Smooth 胶囊调色板（参考 fursonek/Smooth 的玻璃层级与壁纸自适应配色思路）：
/// 深色为低饱和蓝灰玻璃，浅色为近白暖玻璃；两套均含亮边与高光。
fn smooth_pill_palette(dark: bool) -> CapsulePalette {
    if dark {
        CapsulePalette {
            top: rgba(0x333A49C4),
            bottom: rgba(0x1A1F2BB0),
            sheen: rgba(0xFFFFFF2E),
            rim: rgba(0xFFFFFF47),
            highlight: rgba(0xFFFFFF5C),
            subtext: rgba(0xD6DBE8F0),
            text: rgba(0xFFFFFF),
            chip_bg: rgba(0xFFFFFF1F),
            chip_text: rgba(0xE8ECF5E6),
        }
    } else {
        CapsulePalette {
            top: rgba(0xF6F8FCDB),
            bottom: rgba(0xE8ECF4C8),
            sheen: rgba(0xFFFFFF66),
            rim: rgba(0x1A243329),
            highlight: rgba(0xFFFFFFAA),
            subtext: rgba(0x5B6474E6),
            text: rgba(0x1B2029FF),
            chip_bg: rgba(0x1B202914),
            chip_text: rgba(0x39404FE0),
        }
    }
}

impl Render for OsdOverlay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scale = self.scale;
        let state = osd_anim_state(
            self.started_at.elapsed().as_secs_f32(),
            self.anim_duration.as_secs_f32(),
            self.hold_duration.as_secs_f32(),
        );
        if state.finished && !self.closing {
            self.closing = true;
            window.defer(cx, |window, _| window.remove_window());
        } else if !state.finished {
            window.request_animation_frame();
        }
        let controls = self.build_controls(scale, cx);

        let base_opacity = (self.opacity.clamp(30, 100) as f32) / 100.0;
        // 扩展信息 chip 行给三类样式统一增加的高度。
        let stats_extra = if self.stats.is_empty() { 0.0 } else { 20.0 * scale };
        let ribbon_w = 480.0 * scale;
        let ribbon_h = (90.0 * scale) + stats_extra;
        let tip = 26.0 * scale;
        let min_w = tip * 2.15;
        let current_w = min_w + (ribbon_w - min_w) * state.expand_t;
        let ribbon_alpha = base_opacity * (0.15 + 0.85 * (state.expand_t * 2.5).clamp(0.0, 1.0));
        let content_alpha = state.content_alpha;
        let accent_color = rgb(self.accent);
        let (bar_fill_ratio, bar_label) = match self.interaction {
            OsdInteraction::Volume { percent, muted } => (
                if muted { 0.0 } else { percent as f32 / 100.0 },
                if muted {
                    "MUTE".to_owned()
                } else {
                    format!("{percent}%")
                },
            ),
            OsdInteraction::Keyboard { level } => {
                (level.min(3) as f32 / 3.0, format!("LV {}/3", level.min(3)))
            }
            OsdInteraction::Media {
                playing,
                position_ms,
                duration_ms,
                sampled_at,
            } => {
                if let Some((live, dur, ratio)) =
                    live_media_position(position_ms, duration_ms, playing, sampled_at)
                {
                    (
                        ratio,
                        format!("{} / {}", format_media_time(live), format_media_time(dur)),
                    )
                } else {
                    (
                        if playing { state.hold_remaining } else { 0.0 },
                        if playing {
                            "PLAYING".to_owned()
                        } else {
                            "PAUSED".to_owned()
                        },
                    )
                }
            }
            OsdInteraction::None => (state.hold_remaining, "FORGE".to_owned()),
        };

        if self.style == OsdStyle::SmoothPill {
            return self
                .smooth_pill_view(
                    scale,
                    state.expand_t,
                    state.content_alpha,
                    controls,
                    bar_fill_ratio,
                    bar_label,
                    accent_color,
                    base_opacity,
                )
                .into_any_element();
        }
        if self.style == OsdStyle::Capsule {
            return self
                .capsule_view(
                    scale,
                    state.expand_t,
                    state.content_alpha,
                    controls,
                    bar_fill_ratio,
                    bar_label,
                    accent_color,
                    base_opacity,
                )
                .into_any_element();
        }
        let ribbon_path =
            move |bounds: gpui::Bounds<gpui::Pixels>, inset: f32, stroke: Option<f32>| {
                let x0 = bounds.origin.x + px(inset);
                let x1 = bounds.origin.x + bounds.size.width - px(inset);
                let y0 = bounds.origin.y + px(inset);
                let y1 = bounds.origin.y + bounds.size.height - px(inset);
                let ym = (y0 + y1) * 0.5;
                let max_t = ((bounds.size.width.as_f32() * 0.5) - inset).max(4.0 * scale);
                let t = px((tip - inset * 0.65).clamp(4.0 * scale, max_t));
                let mut pb = match stroke {
                    Some(w) => PathBuilder::stroke(px(w)),
                    None => PathBuilder::fill(),
                };
                pb.move_to(point(x0 + t, y0));
                pb.line_to(point(x1 - t, y0));
                pb.line_to(point(x1, ym));
                pb.line_to(point(x1 - t, y1));
                pb.line_to(point(x0 + t, y1));
                pb.line_to(point(x0, ym));
                pb.close();
                pb.build().ok()
            };
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .relative()
                    .w(px(current_w))
                    .h(px(ribbon_h))
                    .overflow_hidden()
                    .opacity(ribbon_alpha)
                    .child(
                        // Divinity: Original Sin 2 inspired beveled hexagonal ribbon with pointed triangular end caps.
                        gpui::canvas(
                            |_, _, _| {},
                            move |bounds, _, window, _| {
                                // Outer dark drop frame
                                if let Some(path) = ribbon_path(bounds, 1.0 * scale, None) {
                                    window.paint_path(path, gpui::rgba(0x0B0C10EB));
                                }
                                // Recessed metallic bronze/steel outer rim
                                if let Some(path) =
                                    ribbon_path(bounds, 2.0 * scale, Some(2.4 * scale))
                                {
                                    window.paint_path(path, gpui::rgba(0x9A8F80FF));
                                }
                                // Dark inner bevel background
                                if let Some(path) = ribbon_path(bounds, 6.0 * scale, None) {
                                    window.paint_path(path, gpui::rgba(0x111218F5));
                                }
                                // Crisp accent inner rim echoing active state
                                if let Some(path) =
                                    ribbon_path(bounds, 6.5 * scale, Some(1.3 * scale))
                                {
                                    let mut rim = accent_color;
                                    rim.a = 0.80;
                                    window.paint_path(path, rim);
                                }
                                // Top continuous recessed progress bar (replaces thin split line)
                                let rail_left = bounds.origin.x + px(tip + 12.0 * scale);
                                let rail_right =
                                    bounds.origin.x + bounds.size.width - px(tip + 12.0 * scale);
                                let rail_w = (rail_right - rail_left).as_f32().max(0.0);
                                if rail_w > 6.0 * scale {
                                    let rail_y = bounds.origin.y + px(12.0 * scale);
                                    let rail_h = px(7.0 * scale);
                                    // Metallic bar outline
                                    window.paint_quad(gpui::fill(
                                        Bounds::new(
                                            point(
                                                rail_left - px(1.0 * scale),
                                                rail_y - px(1.0 * scale),
                                            ),
                                            Size::new(
                                                px(rail_w + 2.0 * scale),
                                                rail_h + px(2.0 * scale),
                                            ),
                                        ),
                                        gpui::rgba(0x786F63BB),
                                    ));
                                    // Dark recessed progress track
                                    window.paint_quad(gpui::fill(
                                        Bounds::new(
                                            point(rail_left, rail_y),
                                            Size::new(px(rail_w), rail_h),
                                        ),
                                        gpui::rgba(0x1C1F29FF),
                                    ));
                                    // Active continuous progress fill with top specular highlight
                                    let fill_w = (rail_w * bar_fill_ratio.clamp(0.0, 1.0)).max(0.0);
                                    if fill_w > 0.5 {
                                        window.paint_quad(gpui::fill(
                                            Bounds::new(
                                                point(rail_left, rail_y),
                                                Size::new(px(fill_w), rail_h),
                                            ),
                                            accent_color,
                                        ));
                                        window.paint_quad(gpui::fill(
                                            Bounds::new(
                                                point(rail_left, rail_y),
                                                Size::new(px(fill_w), px(2.0 * scale)),
                                            ),
                                            gpui::rgba(0xFFFFFF45),
                                        ));
                                    }
                                    // Subtle DOS2-style notch dividers
                                    for frac in [0.25_f32, 0.5, 0.75] {
                                        window.paint_quad(gpui::fill(
                                            Bounds::new(
                                                point(rail_left + px(rail_w * frac), rail_y),
                                                Size::new(px(1.2 * scale), rail_h),
                                            ),
                                            gpui::rgba(0x0B0C10C0),
                                        ));
                                    }
                                    // Bottom metallic thin highlight line
                                    let bot_y =
                                        bounds.origin.y + bounds.size.height - px(13.0 * scale);
                                    window.paint_quad(gpui::fill(
                                        Bounds::new(
                                            point(rail_left, bot_y),
                                            Size::new(px(rail_w), px(1.5 * scale)),
                                        ),
                                        gpui::rgba(0x9A8F8066),
                                    ));
                                }
                            },
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .child(
                        div()
                            .relative()
                            .size_full()
                            .pl(px(tip + 14.0 * scale))
                            .pr(px(tip + 14.0 * scale))
                            .pt(px(23.0 * scale))
                            .pb(px(15.0 * scale))
                            .opacity(content_alpha)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0 * scale))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0 * scale))
                                    .min_w_0()
                                    .flex_1()
                                    .child(logo_vector::dragon_logo(34.0 * scale))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .flex_1()
                                            .overflow_hidden()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0 * scale))
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(6.0 * scale))
                                                    .child(
                                                        div()
                                                            .text_color(rgb(0xF6F2E9))
                                                            .text_size(px(13.0 * scale))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .line_clamp(1)
                                                            .text_ellipsis()
                                                            .child(self.title.clone()),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_shrink_0()
                                                            .text_color(rgb(0xB8AE9E))
                                                            .text_size(px(9.0 * scale))
                                                            .child(bar_label),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_color(rgb(0xADA69B))
                                                    .text_size(px(10.5 * scale))
                                                    .line_clamp(1)
                                                    .text_ellipsis()
                                                    .child(self.subtitle.clone()),
                                            )
                                            .when(!self.stats.is_empty(), |column| {
                                                column.child(self.stats_chips_row(
                                                    scale,
                                                    rgba(0xFFFFFF1F),
                                                    rgba(0xD8DCE6F0),
                                                ))
                                            }),
                                    ),
                            )
                            .child(controls),
                    ),
            )
            .into_any_element()
    }
}

impl OsdOverlay {
    fn build_controls(&self, scale: f32, cx: &mut Context<Self>) -> gpui::Div {
        let mut controls = div().flex().items_center().gap(px(8.0 * scale));

        match self.interaction {
            OsdInteraction::Volume { percent, muted } => {
                let fill_width = 84.0 * scale * percent as f32 / 100.0;
                controls = controls
                    .child(
                        div()
                            .relative()
                            .w(px(84.0 * scale))
                            .h(px(24.0 * scale))
                            .cursor_pointer()
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top(px(10.0 * scale))
                                    .w(px(84.0 * scale))
                                    .h(px(4.0 * scale))
                                    .rounded_full()
                                    .bg(rgb(0x3A3D48)),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top(px(10.0 * scale))
                                    .w(px(fill_width))
                                    .h(px(4.0 * scale))
                                    .rounded_full()
                                    .bg(rgb(self.accent)),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                    this.dragging_volume = true;
                                    this.update_volume_from_pointer(event.position.x.as_f32());
                                    cx.notify();
                                }),
                            )
                            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                                if this.dragging_volume && event.dragging() {
                                    this.update_volume_from_pointer(event.position.x.as_f32());
                                    cx.notify();
                                }
                            }))
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| this.finish_volume_drag(cx)),
                            )
                            .on_mouse_up_out(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| this.finish_volume_drag(cx)),
                            ),
                    )
                    .child(self.control_button(
                        if muted { "取消静音" } else { "静音" },
                        |this, cx| this.toggle_mute(cx),
                        cx,
                    ));
            }
            OsdInteraction::Keyboard { level } => {
                for selected_level in 0..=3 {
                    let selected = selected_level <= level;
                    controls = controls.child(
                        div()
                            .id(format!("osd-keyboard-level-{selected_level}"))
                            .w(px(12.0 * scale))
                            .h(px(12.0 * scale))
                            .rounded(px(2.0 * scale))
                            .bg(rgb(if selected { self.accent } else { 0x3A3D48 }))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_keyboard_level(selected_level, cx)
                            })),
                    );
                }
            }
            OsdInteraction::Media { playing, .. } => {
                controls = controls
                    .child(self.control_button(
                        "上一曲",
                        |this, _| this.send_media_command("prev"),
                        cx,
                    ))
                    .child(self.control_button(
                        if playing { "暂停" } else { "播放" },
                        |this, cx| this.toggle_playback(cx),
                        cx,
                    ))
                    .child(self.control_button(
                        "下一曲",
                        |this, _| this.send_media_command("next"),
                        cx,
                    ));
            }
            OsdInteraction::None => {}
        }
        controls
    }

    /// 灵动胶囊：圆角药丸浮窗，宽度由收缩态圆形展开为长胶囊，亚克力半透明质感。
    fn capsule_view(
        &self,
        scale: f32,
        expand_t: f32,
        content_alpha: f32,
        controls: gpui::Div,
        bar_fill_ratio: f32,
        bar_label: String,
        accent: Rgba,
        base_opacity: f32,
    ) -> AnyElement {
        let capsule_w = 448.0 * scale;
        let stats_extra = if self.stats.is_empty() { 0.0 } else { 20.0 * scale };
        let capsule_h = (76.0 * scale) + stats_extra;
        let width = capsule_h + (capsule_w - capsule_h) * expand_t.clamp(0.0, 1.0);
        let alpha = base_opacity * (0.35 + 0.65 * (expand_t * 2.2).clamp(0.0, 1.0));
        let palette = capsule_palette();
        let radius = capsule_h * 0.5;
        // 进度条两端收进药丸圆弧内，避免在圆角处伸出胶囊轮廓
        let track_inset = radius + 6.0 * scale;
        let track_w = (capsule_w - 2.0 * track_inset).max(0.0);
        let fill_w = track_w * bar_fill_ratio.clamp(0.0, 1.0);
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .relative()
                    .w(px(width))
                    .h(px(capsule_h))
                    .rounded(px(radius))
                    .overflow_hidden()
                    .border_1()
                    .border_color(palette.rim)
                    .shadow_lg()
                    // 亚克力半透明玻璃底：底色层自身也必须带药丸圆角并裁切高光，
                    // 否则 GPUI 会把渐变背景绘制成矩形，导致胶囊看起来变方
                    .child(
                        div()
                            .absolute()
                            .left(px(0.0))
                            .top(px(0.0))
                            .w_full()
                            .h_full()
                            .rounded(px(radius))
                            .overflow_hidden()
                            .opacity(alpha)
                            .bg(linear_gradient(
                                180.0,
                                linear_color_stop(palette.top, 0.0),
                                linear_color_stop(palette.bottom, 1.0),
                            ))
                            .child(
                                div()
                                    .absolute()
                                    .left(px(0.0))
                                    .top(px(0.0))
                                    .w_full()
                                    .h(px(capsule_h * 0.52))
                                    .rounded(px(radius))
                                    .overflow_hidden()
                                    .bg(linear_gradient(
                                        180.0,
                                        linear_color_stop(palette.sheen, 0.0),
                                        linear_color_stop(rgba(0xFFFFFF00), 1.0),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(radius))
                            .right(px(radius))
                            .top(px(1.0))
                            .h(px(1.0))
                            .bg(palette.highlight),
                    )
                    .child(
                        div()
                            .size_full()
                            .opacity(content_alpha)
                            .pl(px(20.0 * scale))
                            .pr(px(18.0 * scale))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0 * scale))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0 * scale))
                                    .min_w_0()
                                    .flex_1()
                                    .child(logo_vector::dragon_logo(36.0 * scale))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .flex_1()
                                            .overflow_hidden()
                                            .flex()
                                            .flex_col()
                                            .gap(px(1.0 * scale))
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(6.0 * scale))
                                                    .child(
                                                        div()
                                                            .text_color(rgb(0xFFFFFF))
                                                            .text_size(px(13.0 * scale))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .line_clamp(1)
                                                            .text_ellipsis()
                                                            .child(self.title.clone()),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_shrink_0()
                                                            .text_color(palette.subtext)
                                                            .text_size(px(9.0 * scale))
                                                            .child(bar_label),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_color(palette.subtext)
                                                    .text_size(px(10.0 * scale))
                                                    .line_clamp(1)
                                                    .text_ellipsis()
                                                    .child(self.subtitle.clone()),
                                            )
                                            .when(!self.stats.is_empty(), |column| {
                                                column.child(self.stats_chips_row(
                                                    scale,
                                                    palette.chip_bg,
                                                    palette.chip_text,
                                                ))
                                            }),
                                    ),
                            )
                            .child(controls),
                    )
                    .child(
                        div()
                            .absolute()
                            .bottom(px(7.0 * scale))
                            .left(px((capsule_w - track_w) * 0.5))
                            .w(px(track_w))
                            .h(px(3.0 * scale))
                            .rounded_full()
                            .bg(rgba(0xFFFFFF24))
                            .child(
                                div()
                                    .w(px(fill_w))
                                    .h_full()
                                    .rounded_full()
                                    .bg(accent),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// 扩展信息 chip 行：每个统计项一个小圆角 chip（温度 / 风扇 / 电量等）。
    /// 无数据时返回空行（不占高度）。
    fn stats_chips_row(&self, scale: f32, bg: Rgba, text_color: Rgba) -> gpui::Div {
        let mut row = div().flex().flex_wrap().items_center().gap(px(5.0 * scale));
        for (label, value) in &self.stats {
            row = row.child(
                div()
                    .flex()
                    .items_center()
                    .h(px(18.0 * scale))
                    .px(px(8.0 * scale))
                    .rounded_full()
                    .bg(bg)
                    .child(
                        div()
                            .text_size(px(9.5 * scale))
                            .text_color(text_color)
                            .child(format!("{label} {value}")),
                    ),
            );
        }
        row
    }

    /// Smooth 胶囊：参考 fursonek/Smooth 的胶囊浮窗——玻璃底色（backdrop + tint 层级）、
    /// 顶部高光、亮边描边与阴影；配色分浅色 / 深色两套，随系统主题切换；
    /// 内容在标题 / 副标题下增加扩展信息 chip 行。
    #[allow(clippy::too_many_arguments)]
    fn smooth_pill_view(
        &self,
        scale: f32,
        expand_t: f32,
        content_alpha: f32,
        controls: gpui::Div,
        bar_fill_ratio: f32,
        bar_label: String,
        accent: Rgba,
        base_opacity: f32,
    ) -> AnyElement {
        let pill_w = 520.0 * scale;
        let stats_extra = if self.stats.is_empty() { 0.0 } else { 20.0 * scale };
        let pill_h = (84.0 * scale) + stats_extra;
        let width = pill_h + (pill_w - pill_h) * expand_t.clamp(0.0, 1.0);
        let alpha = base_opacity * (0.35 + 0.65 * (expand_t * 2.2).clamp(0.0, 1.0));
        let palette = smooth_pill_palette(self.dark);
        let radius = pill_h * 0.5;
        let track_inset = radius + 8.0 * scale;
        let track_w = (pill_w - 2.0 * track_inset).max(0.0);
        let fill_w = track_w * bar_fill_ratio.clamp(0.0, 1.0);
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .relative()
                    .w(px(width))
                    .h(px(pill_h))
                    .rounded(px(radius))
                    .overflow_hidden()
                    .border_1()
                    .border_color(palette.rim)
                    .shadow_lg()
                    // 玻璃底色层：与灵动胶囊相同，子层必须自带圆角并裁切高光，
                    // 否则 GPUI 会把渐变背景绘制成矩形。
                    .child(
                        div()
                            .absolute()
                            .left(px(0.0))
                            .top(px(0.0))
                            .w_full()
                            .h_full()
                            .rounded(px(radius))
                            .overflow_hidden()
                            .opacity(alpha)
                            .bg(linear_gradient(
                                180.0,
                                linear_color_stop(palette.top, 0.0),
                                linear_color_stop(palette.bottom, 1.0),
                            ))
                            .child(
                                div()
                                    .absolute()
                                    .left(px(0.0))
                                    .top(px(0.0))
                                    .w_full()
                                    .h(px(pill_h * 0.5))
                                    .rounded(px(radius))
                                    .overflow_hidden()
                                    .bg(linear_gradient(
                                        180.0,
                                        linear_color_stop(palette.sheen, 0.0),
                                        linear_color_stop(rgba(0xFFFFFF00), 1.0),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(radius))
                            .right(px(radius))
                            .top(px(1.0))
                            .h(px(1.0))
                            .bg(palette.highlight),
                    )
                    .child(
                        div()
                            .size_full()
                            .opacity(content_alpha)
                            .pl(px(14.0 * scale))
                            .pr(px(18.0 * scale))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0 * scale))
                            .child(
                                // 左侧：圆角 logo chip + 标题 / 副标题 / 扩展信息 chip 行
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0 * scale))
                                    .min_w_0()
                                    .flex_1()
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .w(px(40.0 * scale))
                                            .h(px(40.0 * scale))
                                            .rounded(px(12.0 * scale))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .bg(palette.chip_bg)
                                            .border_1()
                                            .border_color(palette.rim)
                                            .child(logo_vector::dragon_logo(28.0 * scale)),
                                    )
                                    .child(
                                        div()
                                            .min_w_0()
                                            .flex_1()
                                            .overflow_hidden()
                                            .flex()
                                            .flex_col()
                                            .gap(px(1.0 * scale))
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(6.0 * scale))
                                                    .child(
                                                        div()
                                                            .text_color(palette.text)
                                                            .text_size(px(13.5 * scale))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .line_clamp(1)
                                                            .text_ellipsis()
                                                            .child(self.title.clone()),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_shrink_0()
                                                            .text_color(palette.subtext)
                                                            .text_size(px(9.0 * scale))
                                                            .child(bar_label),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_color(palette.subtext)
                                                    .text_size(px(10.0 * scale))
                                                    .line_clamp(1)
                                                    .text_ellipsis()
                                                    .child(self.subtitle.clone()),
                                            )
                                            .when(!self.stats.is_empty(), |column| {
                                                column.child(self.stats_chips_row(
                                                    scale,
                                                    palette.chip_bg,
                                                    palette.chip_text,
                                                ))
                                            }),
                                    ),
                            )
                            .child(controls),
                    )
                    .child(
                        div()
                            .absolute()
                            .bottom(px(6.0 * scale))
                            .left(px((pill_w - track_w) * 0.5))
                            .w(px(track_w))
                            .h(px(3.0 * scale))
                            .rounded_full()
                            .bg(palette.chip_bg)
                            .child(
                                div()
                                    .w(px(fill_w))
                                    .h_full()
                                    .rounded_full()
                                    .bg(accent),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn control_button(
        &self,
        label: &'static str,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let scale = self.scale;
        div()
            .id(format!("osd-control-{label}"))
            .min_w(px(24.0 * scale))
            .h(px(28.0 * scale))
            .px(px(5.0 * scale))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(0x282B36))
            .text_color(rgb(0xFFFFFF))
            .text_size(px(9.0 * scale))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| action(this, cx)))
            .child(label)
    }

    fn update_volume_from_pointer(&mut self, pointer_x: f32) {
        if let OsdInteraction::Volume { percent, .. } = &mut self.interaction {
            let track_left = 320.0 * self.scale;
            let track_width = 84.0 * self.scale;
            *percent = (((pointer_x - track_left) / track_width) * 100.0)
                .round()
                .clamp(0.0, 100.0) as u8;
        }
    }

    fn finish_volume_drag(&mut self, cx: &mut Context<Self>) {
        if !self.dragging_volume {
            return;
        }
        self.dragging_volume = false;
        if let OsdInteraction::Volume { percent, .. } = self.interaction {
            let target = percent;
            std::thread::spawn(move || {
                let _ = crate::modules::audio::set_volume(target);
            });
        }
        cx.notify();
    }

    fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        if let OsdInteraction::Volume { muted, .. } = &mut self.interaction {
            *muted = !*muted;
            let target = *muted;
            std::thread::spawn(move || {
                let _ = crate::modules::audio::set_mute(target);
            });
            cx.notify();
        }
    }

    fn set_keyboard_level(&mut self, level: u8, cx: &mut Context<Self>) {
        self.interaction = OsdInteraction::Keyboard { level };
        self.subtitle = format!("档位 {level} / 3");
        std::thread::spawn(move || {
            let _ = crate::modules::oem::set_keyboard_brightness(level);
        });
        cx.notify();
    }

    fn send_media_command(&self, command: &'static str) {
        std::thread::spawn(move || {
            let _ = crate::modules::oem::send_media_command(command);
        });
    }

    fn toggle_playback(&mut self, cx: &mut Context<Self>) {
        self.send_media_command("playpause");
        if let OsdInteraction::Media {
            playing,
            position_ms,
            duration_ms,
            sampled_at,
        } = &mut self.interaction
        {
            if let Some((live, _, _)) =
                live_media_position(*position_ms, *duration_ms, *playing, *sampled_at)
            {
                *position_ms = Some(live);
            }
            *sampled_at = Some(std::time::Instant::now());
            *playing = !*playing;
        }
        cx.notify();
    }
}

/// Remove the 1px DWM top line/border Windows 11 draws on popup windows.
pub(super) fn strip_osd_window_chrome(window: &Window) {
    #[cfg(target_os = "windows")]
    {
        if let Some(hwnd) = super::win32_hwnd(window) {
            unsafe {
                #[link(name = "user32")]
                unsafe extern "system" {
                    fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
                    fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
                    fn SetWindowPos(
                        hwnd: isize,
                        after: isize,
                        x: i32,
                        y: i32,
                        cx: i32,
                        cy: i32,
                        flags: u32,
                    ) -> i32;
                }
                #[link(name = "dwmapi")]
                unsafe extern "system" {
                    fn DwmSetWindowAttribute(
                        hwnd: isize,
                        attribute: u32,
                        value: *const std::ffi::c_void,
                        size: u32,
                    ) -> i32;
                }
                const GWL_STYLE: i32 = -16;
                const WS_BORDER: isize = 0x0080_0000;
                const WS_DLGFRAME: isize = 0x0040_0000;
                const WS_THICKFRAME: isize = 0x0004_0000;
                const WS_CAPTION: isize = 0x00C0_0000;
                const WS_POPUP: isize = 0x8000_0000_u32 as isize;
                const SWP_NOSIZE: u32 = 0x0001;
                const SWP_NOMOVE: u32 = 0x0002;
                const SWP_NOZORDER: u32 = 0x0004;
                const SWP_NOACTIVATE: u32 = 0x0010;
                const SWP_FRAMECHANGED: u32 = 0x0020;
                const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
                const DWMWA_BORDER_COLOR: u32 = 34;
                const DWMWCP_DONOTROUND: u32 = 1;
                const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;

                let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
                let clean =
                    (style & !(WS_CAPTION | WS_THICKFRAME | WS_BORDER | WS_DLGFRAME)) | WS_POPUP;
                SetWindowLongPtrW(hwnd, GWL_STYLE, clean);
                let border_none = DWMWA_COLOR_NONE;
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_BORDER_COLOR,
                    (&border_none as *const u32).cast(),
                    std::mem::size_of::<u32>() as u32,
                );
                let no_round = DWMWCP_DONOTROUND;
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    (&no_round as *const u32).cast(),
                    std::mem::size_of::<u32>() as u32,
                );
                SetWindowPos(
                    hwnd,
                    0,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

#[cfg(test)]
mod osd_tests {
    use super::{
        capsule_palette, format_media_time, live_media_position, osd_anim_state,
        smooth_pill_palette,
    };

    #[test]
    fn smooth_pill_palette_switches_between_light_and_dark() {
        let dark = smooth_pill_palette(true);
        let light = smooth_pill_palette(false);
        assert_ne!(dark.top, light.top);
        assert_ne!(dark.text, light.text);
        assert_ne!(dark.rim, light.rim);
        // 深色玻璃用浅色文字，浅色玻璃用深色文字。
        assert_eq!(dark.text, gpui::rgba(0xFFFFFF));
        assert_eq!(light.text, gpui::rgba(0x1B2029FF));
        // 灵动胶囊保持固定深色亚克力配色，不受主题影响。
        let capsule = capsule_palette();
        assert_eq!(capsule.text, gpui::rgba(0xFFFFFF));
    }

    #[test]
    fn osd_expands_from_center_fades_text_and_reverses_on_exit() {
        let anim = 0.5;
        let hold = 2.0;

        // Start: narrow closed ribbon, invisible text
        let s0 = osd_anim_state(0.0, anim, hold);
        assert_eq!(s0.expand_t, 0.0);
        assert_eq!(s0.content_alpha, 0.0);
        assert_eq!(s0.hold_remaining, 1.0);
        assert!(!s0.finished);

        // Early enter: ribbon expands before text starts fading in
        let s_early = osd_anim_state(0.15, anim, hold);
        assert!(s_early.expand_t > 0.5);
        assert_eq!(s_early.content_alpha, 0.0);

        // Hold midpoint: fully expanded, 50% progress bar remaining
        let s_hold = osd_anim_state(anim + hold * 0.5, anim, hold);
        assert_eq!(s_hold.expand_t, 1.0);
        assert_eq!(s_hold.content_alpha, 1.0);
        assert!((s_hold.hold_remaining - 0.5).abs() < 1e-4);

        // Late exit mirrors early enter: text fades out before ribbon fully collapses
        let s_exit = osd_anim_state(anim + hold + (anim - 0.15), anim, hold);
        assert!((s_exit.expand_t - s_early.expand_t).abs() < 1e-4);
        assert!((s_exit.content_alpha - s_early.content_alpha).abs() < 1e-4);
        assert!(!s_exit.finished);

        // After total duration: finished triggers window close
        let s_done = osd_anim_state(anim * 2.0 + hold + 0.05, anim, hold);
        assert!(s_done.finished);
    }

    #[test]
    fn formats_media_time_and_clamps_progress() {
        assert_eq!(format_media_time(102_000), "01:42");
        assert_eq!(format_media_time(3_725_000), "1:02:05");
        let (_, dur, ratio) =
            live_media_position(Some(60_000), Some(120_000), false, None).unwrap();
        assert_eq!(dur, 120_000);
        assert!((ratio - 0.5).abs() < 1e-4);
    }
}
