use super::*;
use gpui::{relative, svg, Div, Rgba, WindowControlArea};

pub(super) fn ui_font() -> gpui::Font {
    let mut font = gpui::font("Segoe UI");
    font.fallbacks = Some(gpui::FontFallbacks(Arc::new(vec![
        "Microsoft YaHei UI".into(),
        "Microsoft JhengHei UI".into(),
    ])));
    font.features = gpui::FontFeatures(Arc::new(vec![("tnum".into(), 1)]));
    font
}

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Home,
    Cpu,
    Gpu,
    Chip,
    Curve,
    Fan,
    Keys,
    Display,
    Controls,
    Settings,
    Bolt,
    Battery,
    Color,
    List,
    Bell,
    Rocket,
    Balance,
    Leaf,
    Refresh,
    Pulse,
    Close,
    Min,
    Max,
    Restore,
}
pub(super) fn surface_alpha(mut color: Rgba, alpha: f32) -> Rgba {
    color.a = alpha.clamp(0.0, 1.0);
    color
}

pub(super) fn icon(kind: Icon, size: f32, color: Rgba) -> impl IntoElement {
    use Icon::*;
    let path = match kind {
        Home=>"M3 10 12 3 21 10V21H15V14H9V21H3Z",
        Cpu=>"M5 5H19V19H5ZM9 9H15V15H9ZM9 2V5M15 2V5M2 9H5M2 15H5M19 9H22M19 15H22M9 19V22M15 19V22",
        Gpu=>"M2 4V20M2 6H22V17H2M6 17V20H14V17M12 11.5a3 3 0 1 1-6 0 3 3 0 0 1 6 0M16 10H19M16 13H19",
        Chip=>"M12 2 22 8 12 14 2 8ZM2 12 12 18 22 12M2 16 12 22 22 16",
        Curve=>"M3 3V21H22M6 17C14 17 9 7 18 7M22 7a2 2 0 1 1-4 0 2 2 0 1 1 4 0",
        Fan=>"M14 12a2 2 0 1 1-4 0 2 2 0 0 1 4 0M12 10C8 2 13 1 17 4L14 10M14 12C22 8 23 13 20 17L14 14M12 14C16 22 11 23 7 20L10 14M10 12C2 16 1 11 4 7L10 10",
        Keys=>"M2 5H22V19H2ZM6 9h.1M10 9h.1M14 9h.1M18 9h.1M6 12h.1M10 12h.1M14 12h.1M18 12h.1M8 15H16",
        Display=>"M2 4H22V17H2ZM12 17V21M8 21H16M5 13 9 9 12 12 16 8 19 11",
        Controls=>"M3 7H6M10 7H21M3 17H14M18 17H21M10 7a2 2 0 1 1-4 0 2 2 0 0 1 4 0M18 17a2 2 0 1 1-4 0 2 2 0 0 1 4 0",
        Settings=>"M12 2 21 7V17L12 22 3 17V7ZM15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 0 1 7 0",
        Bolt=>"M14 2 4 14H11L10 22 20 10H13Z",
        Battery=>"M2 8H17V16H2ZM19.5 10.5V13.5M4.5 10.5H11V13.5H4.5Z",
        Color=>"M12 3a9 9 0 1 0 0 18c3 0 0-5 3-5h2c7 0 5-13-5-13ZM6 12h.4M9 8h.4M14 7h.4M17 11h.4",
        List=>"M8 6H21M8 12H21M8 18H21M3 6h1M3 12h1M3 18h1",
        Bell=>"M5 10a7 7 0 0 1 14 0v4l2 4H3l2-4ZM10 21q2 2 4 0M12 2v1",
        Rocket=>"M7 13C10 6 15 3 21 3 21 9 18 14 11 17ZM8 11H3L7 6 12 7M13 16V21L18 17 17 12M7 17 3 21M17 9a2 2 0 1 1-4 0 2 2 0 0 1 4 0",
        Balance=>"M12 3V21M7 21H17M4 6H20M5 6 2 14Q5 18 8 14ZM19 6 16 14Q19 18 22 14ZM2 14H8M16 14H22",
        Leaf=>"M5 17C0 5 13 5 21 3 21 13 19 22 7 19M3 21 15 10",
        Refresh=>"M20 10a8 8 0 1 0 0 5M20 4V10H14",
        Pulse=>"M2 13H7L10 4 14 20 17 11 19 13H22",
        Close=>"M5 5 19 19M5 19 19 5",Min=>"M4 12H20",Max=>"M5 5H19V19H5Z",Restore=>"M4 8H16V20H4ZM8 8V4H20V16H16",
    };
    let data = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><path d="{path}" stroke="black" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" fill="none"/></svg>"#
    );
    svg()
        .data(data.as_bytes())
        .size(px(size))
        .flex_shrink_0()
        .text_color(color)
}

impl ControlForgeApp {
    pub(super) fn border_color(&self) -> Rgba {
        if self.is_light_theme() {
            gpui::rgba(0x00000014)
        } else {
            // Argus 深色卡片描边近隐形：白 6% 而非 8%。
            gpui::rgba(0xffffff10)
        }
    }
    pub(super) fn chart_secondary_color(&self) -> Rgba {
        self.muted_text_color()
    }
    pub(super) fn tinted(&self) -> Rgba {
        self.panel_color().blend(Rgba {
            a: 0.16,
            ..self.accent_color()
        })
    }
    pub(super) fn on_accent(&self) -> Rgba {
        let c = self.accent_color();
        if c.r * 0.299 + c.g * 0.587 + c.b * 0.114 > 0.58 {
            rgb(0x121212)
        } else {
            rgb(0xffffff)
        }
    }
    pub(super) fn heading(&self, title: &str) -> Div {
        div()
            .text_base()
            .font_weight(FontWeight::SEMIBOLD)
            .child(title.to_owned())
    }
    pub(super) fn caption(&self, text: impl Into<SharedString>) -> Div {
        div()
            .text_xs()
            .text_color(self.muted_text_color())
            .child(text.into())
    }
    pub(super) fn panel(&self) -> Div {
        let has_bg = self.has_background_image();
        div()
            .min_w_0()
            .p_4()
            .rounded(px(16.))
            .bg(self.panel_surface())
            // Fluent 分层卡片：常驻发丝描边，浅色/壁纸模式再加轻投影，
            // 让白卡在浅灰底上有 Win11 原生设置页的轮廓感。
            .border_1()
            .border_color(if has_bg {
                surface_alpha(self.border_color(), 0.78)
            } else {
                self.border_color()
            })
            .when(has_bg || self.is_light_theme(), |d| d.shadow_sm())
            .flex()
            .flex_col()
            .gap_4()
    }
    pub(super) fn cell(&self) -> Div {
        let has_bg = self.has_background_image();
        // 深色模式嵌套卡：从面板色向黑轻混得到细腻层次（Argus 式），
        // 避免直接用侧栏色造成与卡片之间生硬的大反差色块。
        let dark_fill = self
            .panel_color()
            .blend(gpui::Rgba {
                a: 0.18,
                ..gpui::rgb(0x000000)
            });
        let (cell_bg, cell_border) = if has_bg {
            (
                surface_alpha(self.sidebar_color(), 0.78),
                surface_alpha(self.border_color(), 0.72),
            )
        } else if self.is_light_theme() {
            (self.sidebar_color(), self.border_color())
        } else {
            (dark_fill, gpui::rgba(0xffffff0A))
        };
        div()
            .min_w_0()
            .rounded(px(12.))
            .bg(cell_bg)
            .border_1()
            .border_color(cell_border)
            .px_4()
            .py_2()
    }
    /// Argus 式设置行卡片底座：卡片容器，左右两端对齐。
    fn setting_row_base(&self) -> Div {
        let has_bg = self.has_background_image();
        div()
            .min_w_0()
            .px_4()
            .py_3()
            .rounded(px(12.))
            .bg(self.panel_surface())
            .border_1()
            .border_color(self.border_color())
            .when(has_bg || self.is_light_theme(), |d| d.shadow_sm())
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
    }

    /// 设置行左侧：彩色圆片图标 + 标题/描述（与主页 Hero 图标 chip 同风格）。
    fn setting_row_left(&self, kind: Icon, title: &str, desc: &str) -> Div {
        div()
            .flex()
            .items_center()
            .gap_3()
            .min_w_0()
            .flex_1()
            .child(
                div()
                    .size(px(32.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(surface_alpha(self.accent_color(), 0.14))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(kind, 16., self.accent_color())),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(self.heading(title))
                    .child(self.caption(desc)),
            )
    }

    /// Argus 式设置行：左标题描述、右控件。
    pub(super) fn setting_row(&self, kind: Icon, title: &str, desc: &str) -> Div {
        self.setting_row_base().child(self.setting_row_left(kind, title, desc))
    }

    /// 整宽设置卡片：标题行在下、内容（网格等）在下的纵向布局。
    pub(super) fn setting_card(&self, kind: Icon, title: &str, desc: &str) -> Div {
        self.setting_row_base()
            .flex_col()
            .items_stretch()
            .gap_3()
            .child(self.setting_row_left(kind, title, desc))
    }

    pub(super) fn page_title(&self, title: &str, subtitle: &str) -> Div {
        let has_bg = self.has_background_image();
        div()
            .flex()
            .flex_col()
            .gap_1()
            .when(has_bg, |d| {
                d.self_start()
                    .px_3()
                    .py_2()
                    .rounded(px(12.))
                    .bg(surface_alpha(self.background_color(), 0.42))
            })
            .child(
                div()
                    .text_2xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title.to_owned()),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(if has_bg {
                        surface_alpha(self.text_color(), 0.85)
                    } else {
                        self.muted_text_color()
                    })
                    .child(subtitle.to_owned()),
            )
    }
    pub(super) fn title_bar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        use Icon::*;
        let has_bg = self.has_background_image();
        let frame = self.frame_color();
        let base = div().h(px(40.)).flex_shrink_0().flex().items_center();
        let bar = if has_bg {
            // Horizontal fade matching the sidebar's left alpha so the top-left corner is seamless.
            base.bg(gpui::linear_gradient(
                90.0,
                gpui::linear_color_stop(surface_alpha(frame, 0.78), 0.0),
                gpui::linear_color_stop(surface_alpha(frame, 0.14), 1.0),
            ))
        } else {
            base.bg(self.frame_surface())
        };
        bar.child(
            div()
                .window_control_area(WindowControlArea::Drag)
                .flex_1()
                .h_full()
                .pl_3()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(logo_vector::dragon_logo(26.))
                .child("JiaoLong Control-Forge"),
        )
        .children(
            [
                Min,
                if window.is_maximized() { Restore } else { Max },
                Close,
            ]
            .into_iter()
            .enumerate()
            .map(|(i, k)| {
                div()
                    .id(("window-control", i))
                    .w(px(48.))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .hover(|d| {
                        d.bg(if i == 2 {
                            rgb(0xb84545)
                        } else {
                            self.panel_color()
                        })
                    })
                    .child(icon(k, 16., self.text_color()))
                    .on_click(cx.listener(move |_, _, window, _| match i {
                        0 => window.minimize_window(),
                        1 => toggle_window_maximize(window),
                        _ => {
                            if !crate::modules::tray::hide_main_window() {
                                window.remove_window();
                            }
                        }
                    }))
            }),
        )
    }
    pub(super) fn sidebar(
        &mut self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let compact = width < 100.;
        let ui_anim = self.ui_animation_enabled();
        let row_h = if compact { 56.0 } else { 40.0 };
        let items = [
            (Page::Dashboard, Icon::Home, "主页"),
            (Page::Cpu, Icon::Cpu, "中央处理器"),
            (Page::Gpu, Icon::Gpu, "图形处理器"),
            (Page::RyzenSmu, Icon::Chip, "Ryzen SMU"),
            (Page::Fan, Icon::Fan, "风扇"),
            (Page::Battery, Icon::Battery, "电池阈值"),
            (Page::Keyboard, Icon::Keys, "键盘"),
            (Page::Osd, Icon::Display, "OSD"),
            (Page::Appearance, Icon::Color, "外观"),
        ];
        // 计算当前选中项在导航容器中的纵向位置，用于滑动选中标记。
        let mut cursor_y = 0.0;
        let mut selected_y = 0.0;
        for (page, _, _) in items {
            if self.extreme_performance && page != Page::Dashboard {
                continue;
            }
            if page == Page::Appearance {
                cursor_y += 17.0 + 4.0; // my_2 (8 + 8) + 1px 分隔线 + 4px 间距
            }
            if self.page == page {
                selected_y = cursor_y + (row_h - 18.0) * 0.5;
            }
            cursor_y += row_h + 4.0;
        }
        self.motion.note_marker(selected_y);
        let marker_top = self.motion.marker_top(window, ui_anim);
        let mut nav = div()
            .id("navigation")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(marker_top))
                    .w(px(3.))
                    .h(px(18.))
                    .rounded_full()
                    .bg(self.accent_color()),
            );
        let accent = self.accent_color();
        let muted = self.muted_text_color();
        let tinted = self.tinted();
        let panel = self.panel_color();
        // 预先计算各图标的悬停动效倍率，避免按钮闭包占用 &mut self 影响后续布局调用。
        let mut icon_scales = std::collections::HashMap::<String, f32>::new();
        for (page, _, _) in items {
            let key = format!("nav-{page:?}");
            let scale = self.motion.icon_scale(&key, window, ui_anim);
            icon_scales.insert(key, scale);
        }
        icon_scales.insert(
            "nav-Settings".into(),
            self.motion.icon_scale("nav-Settings", window, ui_anim),
        );
        let button = |page: Page, k: Icon, title: &'static str, cx: &mut Context<Self>| {
            let selected = self.page == page;
            let hover_key = format!("nav-{page:?}");
            let icon_scale = icon_scales.get(&hover_key).copied().unwrap_or(1.0);
            let label = if compact {
                match page {
                    Page::Cpu => "CPU",
                    Page::Gpu => "GPU",
                    Page::RyzenSmu => "SMU",
                    Page::Fan => "风扇",
                    Page::Battery => "电池",
                    _ => title,
                }
            } else {
                title
            };
            div()
                .id(format!("nav-{page:?}"))
                .relative()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap_4()
                .h(px(40.))
                .px_4()
                .rounded(px(10.))
                .cursor_pointer()
                .when(compact, |d| {
                    d.h(px(56.))
                        .px_0()
                        .flex_col()
                        .justify_center()
                        .gap_1()
                        .text_size(px(11.))
                })
                .when(selected, |d| d.bg(tinted).font_weight(FontWeight::SEMIBOLD))
                .when(!selected, |d| d.hover(|h| h.bg(panel)))
                .child(
                    div()
                        .w(px(22.))
                        .h(px(22.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(
                            k,
                            18. * icon_scale,
                            if selected { accent } else { muted },
                        )),
                )
                .child(label)
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    this.motion
                        .note_hover((*over).then(|| format!("nav-{page:?}")));
                    cx.notify();
                }))
                .on_click(cx.listener(move |this, _, _, cx| this.select_page(page, cx)))
        };
        for (page, k, title) in items {
            if self.extreme_performance && page != Page::Dashboard {
                continue;
            }
            if page == Page::Appearance {
                nav = nav.child(
                    div()
                        .mx_4()
                        .my_2()
                        .h(px(1.))
                        .flex_shrink_0()
                        .bg(self.border_color()),
                );
            }
            nav = nav.child(button(page, k, title, cx));
        }
        let has_bg = self.has_background_image();
        let frame = self.frame_color();
        let base = div()
            .relative()
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .p_2()
            .gap_2();
        let sidebar = if has_bg {
            base.bg(gpui::linear_gradient(
                90.0,
                gpui::linear_color_stop(surface_alpha(frame, 0.78), 0.0),
                gpui::linear_color_stop(surface_alpha(frame, 0.42), 1.0),
            ))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right(px(-36.))
                    .w(px(36.))
                    .bg(gpui::linear_gradient(
                        90.0,
                        gpui::linear_color_stop(surface_alpha(frame, 0.42), 0.0),
                        gpui::linear_color_stop(surface_alpha(frame, 0.0), 1.0),
                    )),
            )
        } else {
            base.bg(self.frame_surface())
        };
        sidebar
            .child(nav)
            .child(button(Page::Settings, Icon::Settings, "设置", cx))
            .child(self.sidebar_collapse_button(compact, cx))
    }
    /// 侧栏折叠开关：折叠后 rail 固定 68px 仅显示图标，状态持久化到配置。
    fn sidebar_collapse_button(&self, compact: bool, cx: &mut Context<Self>) -> Div {
        let collapsed = self.config.appearance.sidebar_collapsed;
        div().flex_shrink_0().child(
            div()
                .id("toggle-sidebar")
                .flex()
                .items_center()
                .gap_4()
                .h(px(40.))
                .px_4()
                .rounded(px(10.))
                .cursor_pointer()
                .when(compact, |d| {
                    d.h(px(44.))
                        .px_0()
                        .flex_col()
                        .justify_center()
                        .gap_1()
                        .text_size(px(11.))
                })
                .hover(|d| d.bg(self.panel_color()))
                .child(icon(Icon::List, 18., self.muted_text_color()))
                .child(if collapsed { "展开" } else { "收起" })
                .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
        )
    }
    fn meter(&self, label: &'static str, value: Option<f64>, temperature: bool) -> Div {
        let accent = self.accent_color();
        let track = self.border_color();
        let ratio = (value.unwrap_or_default() / if temperature { 110. } else { 100. })
            .clamp(0., 1.) as f32;
        let text = value
            .map(|v| format!("{v:.0}{}", if temperature { "°C" } else { "%" }))
            .unwrap_or_else(|| "—".into());
        self.cell()
            .px_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_1()
            .child(
                div()
                    .relative()
                    .size(px(78.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        canvas(
                            |_, _, _| {},
                            move |bounds, _, window, _| {
                                for (end, color) in [(1., track), (ratio, accent)] {
                                    if end <= 0. {
                                        continue;
                                    }
                                    let mut arc = PathBuilder::stroke(px(5.));
                                    for i in 0..=96 {
                                        let t = std::f32::consts::TAU * end * i as f32 / 96.;
                                        let pos = point(
                                            bounds.center().x + px(34. * t.sin()),
                                            bounds.center().y - px(34. * t.cos()),
                                        );
                                        if i == 0 {
                                            arc.move_to(pos)
                                        } else {
                                            arc.line_to(pos)
                                        }
                                    }
                                    if let Ok(path) = arc.build() {
                                        window.paint_path(path, color);
                                    }
                                }
                            },
                        )
                        .absolute()
                        .size_full(),
                    )
                    .child(
                        div()
                            .text_size(px(17.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(text),
                    ),
            )
            .child(self.caption(label))
    }
    fn trend(
        &self,
        history: &VecDeque<(Option<f64>, Option<f64>)>,
        scale: f64,
        temps: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let a = self.accent_color();
        let b = self.chart_secondary_color();
        let grid = self.border_color();
        let first: Vec<_> = history.iter().map(|v| v.0).collect();
        let second: Vec<_> = history.iter().map(|v| v.1).collect();
        let handle = ScrollHandle::new();
        let bounds = handle.clone();
        let hover = if temps { self.chart_hover } else { None };
        let last = history.len().saturating_sub(1);
        let index = hover
            .map(|r| (r * last as f32).round() as usize)
            .unwrap_or(last);
        let (cpu, gpu) = history.get(index).copied().unwrap_or_default();
        let format = if temps { format_celsius } else { format_rpm };
        let legend = |label: &str, color, value| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().size(px(7.)).rounded_full().bg(color))
                .child(self.caption(label.to_owned()))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(format(value)))
        };
        let graph = div()
            .id(if temps {
                "temperature-plot"
            } else {
                "fan-plot"
            })
            .track_scroll(&handle)
            .w_full()
            .h(px(112.))
            .relative()
            .when(temps, |d| {
                d.on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                    let rect = bounds.bounds();
                    let r = ((event.position.x - rect.left()).as_f32()
                        / rect.size.width.as_f32().max(1.))
                    .clamp(0., 1.);
                    if this.chart_hover != Some(r) {
                        this.chart_hover = Some(r);
                        cx.notify();
                    }
                }))
                .on_hover(cx.listener(|this, over: &bool, _, cx| {
                    if !over {
                        this.chart_hover = None;
                        cx.notify();
                    }
                }))
            })
            .child(
                canvas(
                    |_, _, _| {},
                    move |rect, _, window, _| {
                        let mut lines = PathBuilder::stroke(px(1.));
                        for row in 0..=4 {
                            let y = rect.top() + rect.size.height * (row as f32 / 4.);
                            lines.move_to(point(rect.left(), y));
                            lines.line_to(point(rect.right(), y));
                        }
                        if let Ok(path) = lines.build() {
                            window.paint_path(path, grid);
                        }
                        paint_sparkline(rect, &second, scale, b, window);
                        paint_sparkline(rect, &first, scale, a, window);
                        if hover.is_some() && last > 0 {
                            let x = rect.left() + rect.size.width * (index as f32 / last as f32);
                            let mut cursor = PathBuilder::stroke(px(1.));
                            cursor.move_to(point(x, rect.top()));
                            cursor.line_to(point(x, rect.bottom()));
                            if let Ok(path) = cursor.build() {
                                window.paint_path(path, b);
                            }
                        }
                    },
                )
                .size_full(),
            );
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_4()
                    .child(legend("CPU", a, cpu))
                    .child(legend("GPU", b, gpu)),
            )
            .child(graph)
    }
    pub(super) fn dashboard(&self, available: f32, cx: &mut Context<Self>) -> gpui::AnyElement {
        if self.extreme_performance {
            return self
                .page_title("设备总览", "极致性能模式 · 可在设置中恢复普通模式")
                .into_any_element();
        }
        let t = self.telemetry.as_ref();
        let info = self.system_overview.as_ref();
        let cpu = t.and_then(|v| v.cpu_temperature_c);
        let gpu = t.and_then(|v| v.gpu_temperature_c);
        let mode = t.and_then(|v| v.performance_mode);
        let noise = t
            .and_then(|v| {
                v.cpu_fan_rpm
                    .into_iter()
                    .chain(v.gpu_fan_rpm)
                    .reduce(f64::max)
            })
            .map(|rpm| format!("{} dBA", estimated_noise_db(rpm)))
            .unwrap_or_else(|| "—".into());
        // 主题包可附带 Hero 右侧插图；无插图时保留主题色波浪线装饰。
        let hero_surface = if self.has_background_image() {
            surface_alpha(self.panel_color(), 0.86)
        } else {
            self.panel_color()
        };
        let hero_art = match self.hero_image_path() {
            Some(path) => div()
                .relative()
                .size_full()
                .child(img(path).size_full().object_fit(ObjectFit::Cover))
                // 左侧向卡片底色渐隐，让插图自然融入 Hero 卡。
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .h_full()
                        .w(relative(0.5))
                        .bg(gpui::linear_gradient(
                            90.0,
                            gpui::linear_color_stop(surface_alpha(hero_surface, 0.96), 0.0),
                            gpui::linear_color_stop(surface_alpha(hero_surface, 0.0), 1.0),
                        )),
                )
                .into_any_element(),
            None => self.wave().into_any_element(),
        };
        let hero = self
            .panel()
            .p_5()
            .relative()
            .overflow_hidden()
            .rounded(px(16.))
            .child(
                div()
                    .absolute()
                    .right_0()
                    .top_0()
                    .h_full()
                    .w(relative(0.42))
                    .child(hero_art),
            )
                .child(
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(logo_vector::dragon_logo(64.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_2xl()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(self.hero_title_color())
                                        .child("JiaoLong Control-Forge"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_1()
                                        .text_xs()
                                        .text_color(self.muted_text_color())
                                        .child(
                                            div()
                                                .id("author-link-night")
                                                .text_color(self.accent_color())
                                                .cursor_pointer()
                                                .hover(|d| d.underline())
                                                .on_click(cx.listener(|_, _, _, _| {
                                                    open_url(AUTHOR_GITHUB_URL)
                                                }))
                                                .child("Azurmardraco奈特萨玛"),
                                        )
                                        .child("重构+实验性更新，JiaoLongControl 版权所有原作者")
                                        .child(
                                            div()
                                                .id("author-link-upstream")
                                                .text_color(self.accent_color())
                                                .cursor_pointer()
                                                .hover(|d| d.underline())
                                                .on_click(cx.listener(|_, _, _, _| {
                                                    open_url(UPSTREAM_AUTHOR_GITHUB_URL)
                                                }))
                                                .child("GaoXanSheng"),
                                        ),
                                ),
                        ),
                )
                .child({
                    let status_label = if self.extreme_performance {
                        "极致性能模式"
                    } else if self.telemetry_polling {
                        "实时采样 · 0.5s"
                    } else {
                        "采样已暂停"
                    };
                    let status_dot = if !self.extreme_performance && self.telemetry_polling {
                        self.accent_color()
                    } else {
                        self.muted_text_color()
                    };
                    let pill = |content: Div| {
                        self.cell()
                            .rounded_full()
                            .px_3()
                            .py_1()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .text_xs()
                            .child(content)
                    };
                    div()
                        .relative()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(360.))
                                .max_w(px(560.))
                                .grid()
                                .grid_cols(3)
                                .gap_2()
                                .children(
                                    [
                                        (Icon::Cpu, "CPU 温度", format_celsius(cpu)),
                                        (Icon::Gpu, "GPU 温度", format_celsius(gpu)),
                                        (Icon::Pulse, "当前模式", format_performance_mode(mode)),
                                    ]
                                    .into_iter()
                                    .map(|(k, name, value)| {
                                        // Hero 图标 chip：浅色圆底 + 独立配色（主题包 hero 节可覆盖）。
                                        let chip = match k {
                                            Icon::Cpu => self.hero_cpu_color(),
                                            Icon::Gpu => self.hero_gpu_color(),
                                            _ => self.hero_mode_color(),
                                        };
                                        self.cell()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .when(available > 580., |d| {
                                                d.child(
                                                    div()
                                                        .size(px(34.))
                                                        .rounded_full()
                                                        .bg(surface_alpha(chip, 0.16))
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(icon(k, 18., chip)),
                                                )
                                            })
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .child(self.caption(name))
                                                    .child(
                                                        div()
                                                            .text_lg()
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .child(value),
                                                    ),
                                            )
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(pill(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(div().size(px(7.)).rounded_full().bg(status_dot))
                                        .child(status_label),
                                ))
                                .child(pill(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(self.caption("CPU"))
                                        .child(div().font_weight(FontWeight::SEMIBOLD).child(
                                            format_mhz(t.and_then(|v| v.cpu_frequency_mhz)),
                                        )),
                                ))
                                .child(pill(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(self.caption("电压"))
                                        .child(
                                            div().font_weight(FontWeight::SEMIBOLD).child(
                                                format_volts(t.and_then(|v| v.cpu_voltage_v)),
                                            ),
                                        ),
                                )),
                        )
                });
        let modes = self.panel().child(self.heading("性能模式")).child(
            div().grid().grid_cols(3).gap_2().flex_1().children(
                [
                    (1, Icon::Rocket, "高性能"),
                    (0, Icon::Balance, "平衡"),
                    (2, Icon::Leaf, "静音"),
                ]
                .into_iter()
                .map(|(id, k, title)| {
                    let selected = mode == Some(id);
                    self.cell()
                        .id(format!("mode-{id}"))
                        .px_0()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .min_h(px(104.))
                        .cursor_pointer()
                        .hover(|d| d.bg(self.tinted()))
                        .when(selected, |d| {
                            d.bg(self.tinted())
                                .border_color(self.accent_color())
                                .font_weight(FontWeight::SEMIBOLD)
                        })
                        .child(icon(
                            k,
                            28.,
                            if selected {
                                self.accent_color()
                            } else {
                                self.muted_text_color()
                            },
                        ))
                        .child(title)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.set_performance_mode(id, cx)),
                        )
                }),
            ),
        );
        let meters = self.panel().child(self.heading("核心监控")).child(
            div()
                .grid()
                .grid_cols(if available < 510. { 2 } else { 4 })
                .gap_2()
                .child(self.meter("CPU 使用率", t.and_then(|v| v.cpu_usage_percent), false))
                .child(self.meter("GPU 使用率", t.and_then(|v| v.gpu_usage_percent), false))
                .child(self.meter("CPU 温度", cpu, true))
                .child(self.meter("GPU 温度", gpu, true)),
        );
        let system = self
            .panel()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.heading("系统概览"))
                    .child(
                        div()
                            .id("system-info-refresh")
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap_1()
                            .text_xs()
                            .hover(|d| d.text_color(self.accent_color()))
                            .child(icon(Icon::Refresh, 16., self.muted_text_color()))
                            .child(if self.system_info_loading {
                                "读取中"
                            } else {
                                "刷新"
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.refresh_system_info(cx))),
                    ),
            )
            .children(
                [
                    (
                        Icon::Cpu,
                        gpui::rgba(0x3B82F6FF),
                        "CPU",
                        info.map(|v| &v.cpu_name),
                    ),
                    (
                        Icon::Gpu,
                        gpui::rgba(0x8B5CF6FF),
                        "GPU",
                        info.map(|v| &v.gpu_name),
                    ),
                    (
                        Icon::List,
                        gpui::rgba(0x10B981FF),
                        "内存",
                        info.map(|v| &v.memory_info),
                    ),
                    (
                        Icon::Display,
                        gpui::rgba(0xF59E0BFF),
                        "系统",
                        info.map(|v| &v.os_version),
                    ),
                ]
                .into_iter()
                .map(|(k, tint, name, value)| {
                    self.cell()
                        .px_2()
                        .flex()
                        .gap_2()
                        .items_center()
                        // Argus 式硬件图标块：浅色圆角底 + 彩色线性图标。
                        .child(
                            div()
                                .size(px(26.))
                                .rounded(px(7.))
                                .bg(surface_alpha(tint, 0.16))
                                .flex()
                                .items_center()
                                .justify_center()
                                .flex_shrink_0()
                                .child(icon(k, 15., tint)),
                        )
                        .child(self.caption(name).w(px(30.)).flex_shrink_0())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .child(value.cloned().unwrap_or_else(|| "—".into())),
                        )
                }),
            )
            .when(info.is_none(), |d| {
                d.child(self.caption(self.system_info_message.clone()))
            });
        let fans = self
            .panel()
            .child(self.heading("风扇与噪音"))
            .child(self.trend(&self.fan_history, 6800., false, cx))
            .child(self.caption(format!("噪音估算   {noise}")));
        let temps = self
            .panel()
            .child(self.heading("温度曲线"))
            .child(self.trend(&self.telemetry_history, 110., true, cx))
            .child(self.caption(if self.chart_hover.is_some() {
                "图例显示所选采样值"
            } else {
                "0 – 110 °C   ·   悬停查看读数"
            }));
        // Argus 风格的彩色迷你曲线卡：每个指标独立配色，60 秒滚动窗口。
        let cpu_temp_history = self
            .telemetry_history
            .iter()
            .map(|entry| entry.0)
            .collect::<Vec<_>>();
        let gpu_temp_history = self
            .telemetry_history
            .iter()
            .map(|entry| entry.1)
            .collect::<Vec<_>>();
        let cpu_power_points = self.cpu_power_history.iter().copied().collect::<Vec<_>>();
        let fan_points = self
            .fan_history
            .iter()
            .map(|(cpu, gpu)| match (*cpu, *gpu) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            })
            .collect::<Vec<_>>();
        let gpu_usage_points = self
            .gpu_telemetry_history
            .iter()
            .map(|entry| entry[0])
            .collect::<Vec<_>>();
        let fan_now = t.and_then(|v| {
            v.cpu_fan_rpm
                .into_iter()
                .chain(v.gpu_fan_rpm)
                .reduce(f64::max)
        });
        // Argus 式指标卡：彩点标签 + 右侧量程 + 大数值小单位 + 独立配色曲线。
        let spark_card = |label: &'static str,
                          value: String,
                          unit: &'static str,
                          history: Vec<Option<f64>>,
                          limit: f64,
                          limit_label: &'static str,
                          color: gpui::Rgba| {
            self.cell()
                .px_3()
                .py_2()
                .flex()
                .flex_col()
                .gap_1()
                .min_h(px(96.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(div().size(px(7.)).rounded_full().bg(color))
                                .child(self.caption(label)),
                        )
                        .child(self.caption(limit_label)),
                )
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(3.))
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(value),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(self.muted_text_color())
                                .child(unit),
                        ),
                )
                .child(
                    canvas(
                        move |_, _, _| {},
                        move |rect, _, window, _| {
                            paint_sparkline(rect, &history, limit, color, window)
                        },
                    )
                    .w_full()
                    .flex_1()
                    .min_h(px(18.)),
                )
        };
        let spark_row = div()
            .grid()
            .grid_cols(if available >= 900. {
                5
            } else if available >= 560. {
                3
            } else {
                2
            })
            .gap_2()
            .child(spark_card(
                "CPU 温度",
                cpu.map(|v| format!("{v:.0}"))
                    .unwrap_or_else(|| "—".into()),
                "°C",
                cpu_temp_history,
                110.,
                "110 °C",
                gpui::rgba(0x3B82F6FF),
            ))
            .child(spark_card(
                "GPU 温度",
                gpu.map(|v| format!("{v:.0}"))
                    .unwrap_or_else(|| "—".into()),
                "°C",
                gpu_temp_history,
                110.,
                "110 °C",
                gpui::rgba(0x8B5CF6FF),
            ))
            .child(spark_card(
                "CPU 功率",
                t.and_then(|v| v.cpu_package_power_watts)
                    .map(|v| format!("{v:.1}"))
                    .unwrap_or_else(|| "—".into()),
                "W",
                cpu_power_points,
                150.,
                "150 W",
                gpui::rgba(0xF59E0BFF),
            ))
            .child(spark_card(
                "风扇转速",
                fan_now
                    .map(|rpm| format!("{rpm:.0}"))
                    .unwrap_or_else(|| "—".into()),
                "RPM",
                fan_points,
                6800.,
                "6800 RPM",
                gpui::rgba(0x10B981FF),
            ))
            .child(spark_card(
                "GPU 占用",
                t.and_then(|v| v.gpu_usage_percent)
                    .map(|v| format!("{v:.0}"))
                    .unwrap_or_else(|| "—".into()),
                "%",
                gpu_usage_points,
                100.,
                "100%",
                gpui::rgba(0xEC4899FF),
            ));
        let mut root = div().flex().flex_col().gap_4().w_full().child(hero).child(spark_row).child(
            div()
                .flex()
                .gap_4()
                .when(available < 800., |d| d.flex_col())
                .child(modes.when(available >= 800., |d| d.w(relative(0.40))))
                .child(meters.when(available >= 800., |d| d.flex_1())),
        );
        if available >= 900. {
            root = root.child(
                div()
                    .grid()
                    .grid_cols(3)
                    .gap_4()
                    .child(system)
                    .child(fans)
                    .child(temps),
            );
        } else {
            root = root
                .child(
                    div()
                        .grid()
                        .grid_cols(if available < 640. { 1 } else { 2 })
                        .gap_4()
                        .child(fans)
                        .child(temps),
                )
                .child(system);
        }
        root.into_any_element()
    }

    pub(super) fn battery_page(&mut self, _available: f32, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.page_title(
                "电池充电阈值",
                "宝龙达 BM5235 / IT5570（EC 00.28/00.24/00.23/00.21/00.1F）。读取仅使用 0x92 只读事务；写入 EC 需管理员权限、接通电源并由你手动确认。",
            ))
            .child(self.battery_panel(cx))
            .child(self.power_flag_panel(cx))
            .child(self.caption(format!(
                "就绪。阈值提交并回读确认后即可关闭窗口；原生阈值由 EC 固件维持，退出程序后仍生效。诊断日志：{}",
                crate::modules::diag::logs_dir_display()
            )))
    }

    pub(super) fn battery_panel(&self, cx: &mut Context<Self>) -> Div {
        let status = self.battery.as_ref();
        // 不再以“已读取且版本受支持”作为按钮前置条件：后端仍会做完整版本/状态校验，
        // 未读取时点击会直接得到明确错误提示，而不是按钮无响应。
        let ready = !self.battery_busy;
        let allow_discharge = self.battery_allow_initial_discharge;
        let status_body = match status {
            Some(value) => {
                let ac_text = if value.ac {
                    "已接电源"
                } else {
                    "未接电源"
                };
                let battery_text = match value.os_soc {
                    Some(os_soc) if os_soc != value.soc => {
                        format!("EC {}% · 系统 {}% · {}", value.soc, os_soc, ac_text)
                    }
                    Some(_) => format!("{}% · 系统电量计一致 · {}", value.soc, ac_text),
                    None => format!("EC {}% · 系统读数未知 · {}", value.soc, ac_text),
                };
                let soc_divergence = value.os_soc.filter(|os_soc| {
                    (i16::from(value.soc) - i16::from(*os_soc)).abs() > 5
                });
                let items = vec![
                    (
                        "EC 版本",
                        format!(
                            "{}（{}）",
                            value.version_text(),
                            if value.supported {
                                "已验证列表"
                            } else {
                                "未验证 · 禁止写入"
                            }
                        ),
                    ),
                    ("电量 / 电源", battery_text),
                    (
                        "充电状态",
                        if value.charging {
                            "充电中".to_owned()
                        } else if value.discharging {
                            "放电中".to_owned()
                        } else {
                            "未充电".to_owned()
                        },
                    ),
                    ("EC 策略", value.mode_text()),
                ];
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .grid()
                            .grid_cols(2)
                            .gap_2()
                            .children(items.into_iter().map(|(name, value)| {
                                self.cell()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(self.caption(name))
                                    .child(div().font_weight(FontWeight::SEMIBOLD).child(value))
                            })),
                    )
                    .when_some(soc_divergence, |d, os_soc| {
                        let gap = (i16::from(value.soc) - i16::from(os_soc)).abs();
                        d.child(self.caption(format!(
                            "提示：EC 电量寄存器 {}% 与系统电量计 {}% 相差 {} 个百分点。电池容量重学习 / 老化或原生阈值把电量维持在上限时，两套百分比口径会不同；写入校验要求电源状态一致且 EC 版本 / 模式 / 邮箱自洽，高电量保护取两者较高值。",
                            value.soc, os_soc, gap
                        )))
                    })
            }
            None => div().child(self.caption(
                "尚未读取：点击「读取 EC 状态」仅执行 0x92 只读事务，不写入 EC。",
            )),
        };
        self.panel()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(self.section_label(Icon::Bolt, "电池充电阈值（BM5235 · 实验性）"))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(self.step_button(
                                "battery-export-snapshot",
                                "导出 EC 只读快照",
                                |this, cx| this.export_ec_snapshot(cx),
                                cx,
                            ))
                            .child(self.step_button(
                                "battery-open-logs",
                                "打开日志文件夹",
                                |_this, _cx| crate::modules::diag::open_log_dir(),
                                cx,
                            ))
                            .child(
                                div()
                                    .id("battery-read")
                                    .px_3()
                                    .py_1()
                                    .rounded(px(9.))
                                    .bg(self.sidebar_color())
                                    .border_1()
                                    .border_color(self.border_color())
                                    .when(self.battery_busy, |d| d.opacity(0.45))
                                    .when(!self.battery_busy, |d| {
                                        d.cursor_pointer().hover(|d| d.bg(self.tinted()))
                                    })
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.read_battery_status(cx)),
                                    )
                                    .child("读取 EC 状态（只读）"),
                            ),
                    ),
            )
            .child(self.caption(
                "原生阈值会写入 EC 邮箱，启用后由 EC 固件维持且退出程序仍生效；请接通电源并在电量低于上限时操作。",
            ))
            .child(status_body)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(self.caption("预设"))
                    .child(self.step_button(
                        "battery-preset-60-80",
                        "日常 60 / 80",
                        |this, cx| {
                            if !this.battery_busy {
                                this.battery_low = 60;
                                this.battery_high = 80;
                                cx.notify();
                            }
                        },
                        cx,
                    ))
                    .child(self.step_button(
                        "battery-preset-50-70",
                        "长期插电 50 / 70",
                        |this, cx| {
                            if !this.battery_busy {
                                this.battery_low = 50;
                                this.battery_high = 70;
                                cx.notify();
                            }
                        },
                        cx,
                    ))
                    .child(self.step_button(
                        "battery-preset-40-95",
                        "出行 40 / 95",
                        |this, cx| {
                            if !this.battery_busy {
                                this.battery_low = 40;
                                this.battery_high = 95;
                                cx.notify();
                            }
                        },
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(self.caption(format!("低阈值 {}%", self.battery_low)))
                    .child(self.step_button(
                        "battery-low-minus",
                        "-5",
                        |this, cx| this.adjust_battery_low(-5, cx),
                        cx,
                    ))
                    .child(self.step_button(
                        "battery-low-plus",
                        "+5",
                        |this, cx| this.adjust_battery_low(5, cx),
                        cx,
                    ))
                    .child(self.caption(format!("高阈值 {}%", self.battery_high)))
                    .child(self.step_button(
                        "battery-high-minus",
                        "-5",
                        |this, cx| this.adjust_battery_high(-5, cx),
                        cx,
                    ))
                    .child(self.step_button(
                        "battery-high-plus",
                        "+5",
                        |this, cx| this.adjust_battery_high(5, cx),
                        cx,
                    )),
            )
            .child(
                div()
                    .id("battery-allow-initial-discharge")
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(!self.battery_busy, |d| {
                        d.cursor_pointer().hover(|d| d.opacity(0.86))
                    })
                    .when(self.battery_busy, |d| d.opacity(0.55))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.battery_busy {
                            return;
                        }
                        this.battery_allow_initial_discharge =
                            !this.battery_allow_initial_discharge;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .size(px(16.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(self.border_color())
                            .bg(if allow_discharge {
                                self.accent_color()
                            } else {
                                self.sidebar_color()
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(self.on_accent())
                            .text_xs()
                            .child(if allow_discharge { "✓" } else { "" }),
                    )
                    .child(div().child("允许高电量初始化放电（默认关闭）"))
                    .child(
                        div()
                            .text_color(self.accent_color())
                            .child(if allow_discharge { "已允许" } else { "关闭" }),
                    ),
            )
            .child(self.caption(
                "注意需在低负载下开启，高负载下可能欠电关机；开启后插电时会先消耗电池。默认要求当前电量低于高阈值。",
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("battery-apply")
                            .px_4()
                            .py_2()
                            .rounded(px(9.))
                            .bg(self.accent_color())
                            .text_color(self.on_accent())
                            .when(ready, |d| d.cursor_pointer().hover(|d| d.opacity(0.88)))
                            .when(!ready, |d| d.opacity(0.45))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !this.battery_busy {
                                    this.apply_battery_threshold(cx);
                                }
                            }))
                            .child("启用 / 更新原生阈值"),
                    )
                    .child(
                        div()
                            .id("battery-restore")
                            .px_4()
                            .py_2()
                            .rounded(px(9.))
                            .bg(self.sidebar_color())
                            .border_1()
                            .border_color(self.border_color())
                            .when(ready, |d| d.cursor_pointer().hover(|d| d.bg(self.tinted())))
                            .when(!ready, |d| d.opacity(0.45))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !this.battery_busy {
                                    this.restore_battery_default(cx);
                                }
                            }))
                            .child("恢复默认充电"),
                    ),
            )
            .child(self.caption(self.battery_message.clone()))
    }

    pub(super) fn power_flag_panel(&self, cx: &mut Context<Self>) -> Div {
        let status = self.power_flag.as_ref();
        // 与电池阈值按钮一致：只防重入，不再按旧快照置灰。
        // 后端每次写入前都会重新读取版本、核对邮箱并回读确认，未核对版本会直接拒绝且不发送写入。
        let writable = !self.battery_busy;
        let read_enabled = !self.battery_busy;
        let status_line = match status {
            Some(flag) => format!(
                "bit 4 = {}  ·  0x83C1 = 0x{}",
                flag.bit4_value(),
                flag.raw_hex()
            ),
            None => "bit 4 尚未读取".into(),
        };
        let detail = match status {
            Some(flag) => format!(
                "EC {} · {} · 显示为最近快照",
                flag.version_text(),
                if flag.writable_version {
                    "已核对 F0/03 与 F0/04 写入命令"
                } else {
                    "未核对该版本写入命令，仅允许读取"
                }
            ),
            None => "开启后永久生效，不需要请关闭".into(),
        };
        let action_button = |id: &'static str,
                             label: &'static str,
                             enabled: bool,
                             enabled_bg: bool,
                             cx: &mut Context<Self>,
                             handler: fn(&mut ControlForgeApp, &mut Context<ControlForgeApp>)| {
            div()
                .id(id)
                .px_3()
                .py_1()
                .rounded(px(9.))
                .when(enabled_bg, |d| {
                    d.bg(self.accent_color()).text_color(self.on_accent())
                })
                .when(!enabled_bg, |d| {
                    d.bg(self.sidebar_color())
                        .border_1()
                        .border_color(self.border_color())
                })
                .when(enabled, |d| {
                    d.cursor_pointer().hover(|d| d.opacity(0.88))
                })
                .when(!enabled, |d| d.opacity(0.45))
                .when(enabled, |d| {
                    d.on_click(cx.listener(move |this, _, _, cx| handler(this, cx)))
                })
                .child(label)
        };
        self.panel()
            .gap_3()
            .child(self.section_label(Icon::Bolt, "网络唤醒开关"))
            .child(
                div()
                    .text_color(self.accent_color())
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(status_line),
            )
            .child(self.caption(detail))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(action_button(
                        "flag-read",
                        "读取当前值",
                        read_enabled,
                        false,
                        cx,
                        |this, cx| this.read_power_flag(cx),
                    ))
                    .child(action_button(
                        "flag-off",
                        "关闭网络唤醒",
                        writable,
                        false,
                        cx,
                        |this, cx| this.apply_power_flag(false, cx),
                    ))
                    .child(action_button(
                        "flag-on",
                        "开启网络唤醒",
                        writable,
                        false,
                        cx,
                        |this, cx| this.apply_power_flag(true, cx),
                    )),
            )
            .child(self.caption(
                "执行该关机清位分支。只修改 bit 4，设置后回读确认；bit4=1 代表已开启网络唤醒，bit4=0 代表未开启网络唤醒。",
            ))
            .child(self.caption(self.flag_message.clone()))
    }

    fn wave(&self) -> impl IntoElement {
        let color = Rgba {
            a: 0.24,
            ..self.accent_color()
        };
        canvas(
            |_, _, _| {},
            move |r, _, w, _| {
                let mut lines = PathBuilder::stroke(px(1.));
                for n in 0..18 {
                    let y = n as f32 / 18.;
                    let p = |x: f32, y: f32| {
                        point(r.left() + r.size.width * x, r.top() + r.size.height * y)
                    };
                    lines.move_to(p(0., 1.2));
                    lines.cubic_bezier_to(
                        p(1., 0.12 + y * 0.82),
                        p(0.52, 1.1 - y * 1.55),
                        p(0.52, 0.1 + y * 1.3),
                    );
                }
                if let Ok(path) = lines.build() {
                    w.paint_path(path, color);
                }
            },
        )
        .size_full()
    }
    pub(super) fn switch(&self, on: bool) -> Div {
        div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .p(px(3.))
            .w(px(38.))
            .h(px(22.))
            .rounded_full()
            .bg(if on {
                self.accent_color()
            } else {
                self.muted_text_color()
            })
            .when(on, |d| d.justify_end())
            .child(div().size(px(16.)).rounded_full().bg(if on {
                self.on_accent()
            } else {
                self.sidebar_color()
            }))
    }
    fn cpu_slider(&self, field: CpuField, cx: &mut Context<Self>) -> Div {
        let p = self.active_cpu_profile();
        let (title, value, low, high, step, unit) = match field {
            CpuField::LongPower => ("长期功耗", i32::from(p.long_power_watts), 5, 120, 1, "W"),
            CpuField::ShortPower => ("短期功耗", i32::from(p.short_power_watts), 5, 150, 1, "W"),
            CpuField::TemperatureLimit => (
                "温度上限",
                i32::from(p.temperature_limit_c),
                60,
                105,
                1,
                "°C",
            ),
            CpuField::MaxFrequency => (
                "最高频率",
                p.max_frequency_mhz as i32,
                2000,
                6000,
                100,
                "MHz",
            ),
        };
        let ratio = ((value - low) as f32 / (high - low) as f32).clamp(0., 1.);
        let handle = ScrollHandle::new();
        let hit = handle.clone();
        let change = move |this: &mut Self, x: gpui::Pixels, cx: &mut Context<Self>| {
            let b = hit.bounds();
            let r = ((x - b.left() - px(7.)).as_f32() / (b.size.width.as_f32() - 14.).max(1.))
                .clamp(0., 1.);
            let active = this.active_cpu_profile();
            let current = match field {
                CpuField::LongPower => i32::from(active.long_power_watts),
                CpuField::ShortPower => i32::from(active.short_power_watts),
                CpuField::TemperatureLimit => i32::from(active.temperature_limit_c),
                CpuField::MaxFrequency => active.max_frequency_mhz as i32,
            };
            let delta = (r * ((high - low) / step) as f32).round() as i32 - (current - low) / step;
            if delta != 0 {
                this.adjust_cpu(field, delta, cx);
            }
        };
        let down = change.clone();
        let slider = div()
            .id(format!("cpu-slider-{title}"))
            .track_scroll(&handle)
            .flex_1()
            .cursor_pointer()
            .h(px(28.))
            .px(px(7.))
            .flex()
            .items_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.cpu_drag = Some(field);
                    down(this, event.position.x, cx);
                }),
            )
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                if this.cpu_drag == Some(field) && event.pressed_button == Some(MouseButton::Left) {
                    change(this, event.position.x, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.cpu_drag = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.cpu_drag = None),
            )
            .child(
                div()
                    .w_full()
                    .h(px(4.))
                    .relative()
                    .rounded_full()
                    .bg(self.border_color())
                    .child(
                        div()
                            .h_full()
                            .rounded_full()
                            .w(relative(ratio))
                            .bg(self.accent_color()),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(relative(ratio))
                            .top(px(-5.))
                            .ml(px(-7.))
                            .size(px(14.))
                            .rounded_full()
                            .bg(self.accent_color())
                            .border_2()
                            .border_color(self.panel_color()),
                    ),
            );
        let button = |delta: i32, cx: &mut Context<Self>| {
            div()
                .id(format!("cpu-{title}-{delta}"))
                .size(px(28.))
                .rounded(px(8.))
                .cursor_pointer()
                .flex()
                .justify_center()
                .items_center()
                .bg(self.panel_color())
                .hover(|d| d.bg(self.tinted()))
                .child(if delta > 0 { "+" } else { "−" })
                .on_click(cx.listener(move |this, _, _, cx| this.adjust_cpu(field, delta, cx)))
        };
        self.cell()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div().flex().justify_between().child(title).child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("{value} {unit}")),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(button(-1, cx))
                    .child(slider)
                    .child(button(1, cx)),
            )
    }
    pub(super) fn cpu_page(&self, available: f32, cx: &mut Context<Self>) -> Div {
        let t = self.telemetry.as_ref();
        let turbo = self.active_cpu_profile().turbo_enabled;
        let profiles = div().grid().grid_cols(4).gap_2().children(
            [
                ("default", "默认", Icon::Balance),
                ("performance", "性能", Icon::Rocket),
                ("saving", "节能", Icon::Leaf),
                ("custom", "自定义", Icon::Controls),
            ]
            .into_iter()
            .map(|(key, title, k)| {
                let selected = self.cpu_draft.selected_profile == key;
                self.cell()
                    .id(format!("cpu-profile-{key}"))
                    .px_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .hover(|d| d.bg(self.tinted()))
                    .when(selected, |d| {
                        d.bg(self.tinted()).border_color(self.accent_color())
                    })
                    .child(icon(
                        k,
                        20.,
                        if selected {
                            self.accent_color()
                        } else {
                            self.muted_text_color()
                        },
                    ))
                    .child(title)
                    .on_click(cx.listener(move |this, _, _, cx| this.select_cpu_profile(key, cx)))
            }),
        );
        let actions = div()
            .flex()
            .gap_2()
            .child(
                self.cell()
                    .id("cpu-reset")
                    .cursor_pointer()
                    .hover(|d| d.bg(self.tinted()))
                    .child("重置")
                    .on_click(cx.listener(|this, _, _, cx| this.reset_cpu_profile(cx))),
            )
            .child(div().flex_1())
            .child(
                self.cell()
                    .id("cpu-cancel")
                    .cursor_pointer()
                    .hover(|d| d.bg(self.tinted()))
                    .child("取消")
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_cpu_edits(cx))),
            )
            .child(
                self.cell()
                    .id("cpu-apply")
                    .cursor_pointer()
                    .bg(self.accent_color())
                    .text_color(self.on_accent())
                    .hover(|d| d.opacity(0.85))
                    .child(if self.cpu_applying {
                        "应用中…"
                    } else {
                        "应用"
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.apply_cpu_profile(cx))),
            );
        let controls = self
            .panel()
            .gap_2()
            .child(self.heading("性能配置"))
            .child(profiles)
            .children(
                [
                    CpuField::LongPower,
                    CpuField::ShortPower,
                    CpuField::TemperatureLimit,
                    CpuField::MaxFrequency,
                ]
                .into_iter()
                .map(|f| self.cpu_slider(f, cx)),
            )
            .child(
                self.cell()
                    .id("cpu-turbo")
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(|d| d.bg(self.tinted()))
                    .child("睿频加速")
                    .child(self.switch(turbo))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_cpu_turbo(!turbo, cx))),
            )
            .child(self.config_toggle(
                "cpu-boot-auto-apply",
                "开机自动应用 CPU 配置",
                self.config.startup.advanced_cpu,
                "startup.advanced_cpu",
                cx,
            ))
            .child(actions.mt_2());
        let info = self.system_overview.as_ref();
        let right = div()
            .flex()
            .flex_col()
            .gap_4()
            .min_w_0()
            .child(
                self.panel()
                    .gap_2()
                    .child(self.heading("硬件信息"))
                    .child(
                        self.cell()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                info.map(|v| v.cpu_name.clone())
                                    .unwrap_or_else(|| self.system_info_message.clone()),
                            )
                            .when_some(info, |d, v| {
                                d.child(self.caption(format!("{} 核心", v.cpu_core_count)))
                            }),
                    )
                    .child(
                        self.caption(if self.config.startup.cpu_curve_optimizer_per_core {
                            format!(
                                "曲线优化器 · 逐核配置（{} 核）",
                                self.config.smu.curve_optimizer_per_core.len()
                            )
                        } else {
                            format!(
                                "曲线优化器 · 全核 {:+}",
                                self.config.smu.curve_optimizer_all
                            )
                        }),
                    ),
            )
            .child(
                self.panel().child(self.heading("实时数据")).child(
                    div()
                        .grid()
                        .grid_cols(2)
                        .gap_2()
                        .child(self.meter("CPU 使用率", t.and_then(|v| v.cpu_usage_percent), false))
                        .child(self.meter("CPU 温度", t.and_then(|v| v.cpu_temperature_c), true))
                        .children(
                            [
                                ("当前频率", format_mhz(t.and_then(|v| v.cpu_frequency_mhz))),
                                (
                                    "封装功耗",
                                    format_watts(t.and_then(|v| v.cpu_package_power_watts)),
                                ),
                                ("核心电压", format_volts(t.and_then(|v| v.cpu_voltage_v))),
                                ("风扇转速", format_rpm(t.and_then(|v| v.cpu_fan_rpm))),
                            ]
                            .into_iter()
                            .map(|(name, val)| {
                                self.cell()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(self.caption(name))
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(val),
                                    )
                            }),
                        ),
                ),
            );
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.page_title(
                "中央处理器",
                "调整后点「应用」写入设备，点「取消」恢复已保存的参数。",
            ))
            .child(
                div()
                    .flex()
                    .gap_4()
                    .when(available < 800., |d| d.flex_col())
                    .child(controls.when(available >= 800., |d| d.w(relative(0.55))))
                    .child(right.when(available >= 800., |d| d.flex_1())),
            )
    }
}
