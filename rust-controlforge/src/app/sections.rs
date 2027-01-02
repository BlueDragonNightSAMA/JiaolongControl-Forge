use super::*;
use gpui::Div;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Section {
    Cores,
    Limits,
    Telemetry,
    Graphics,
    Tuning,
    Alerts,
    Layout,
    Preview,
    Startup,
    General,
    Animation,
    Performance,
    FanControls,
    FanCurve,
}
use Section::*;

// Keep the last section per page for the current session only.
#[derive(Default)]
pub(super) struct Selection {
    smu: usize,
    gpu: usize,
    fan: usize,
    osd: usize,
    settings: usize,
}
impl Selection {
    fn menu(
        &self,
        page: Page,
    ) -> Option<(&'static str, &'static [(Section, &'static str)], usize)> {
        Some(match page {
            Page::RyzenSmu => (
                "Ryzen SMU",
                &[
                    (Cores, "核心调节"),
                    (Limits, "功耗与限制"),
                    (Telemetry, "实时监控"),
                ],
                self.smu,
            ),
            Page::Gpu => (
                "图形处理器",
                &[(Graphics, "显卡与频率"), (Tuning, "曲线与偏移")],
                self.gpu,
            ),
            Page::Osd => (
                "OSD 屏幕显示",
                &[
                    (Alerts, "提示内容"),
                    (Layout, "位置与效果"),
                    (Preview, "音量与媒体"),
                ],
                self.osd,
            ),
            Page::Settings => (
                "系统设置",
                &[
                    (Startup, "启动设置"),
                    (General, "常规设置"),
                    (Animation, "动画"),
                    (Performance, "性能模式"),
                ],
                self.settings,
            ),
            Page::Fan => (
                "风扇",
                &[(FanControls, "风扇控制"), (FanCurve, "风扇曲线")],
                self.fan,
            ),
            _ => return None,
        })
    }
    pub(super) fn current(&self, page: Page) -> Option<Section> {
        self.menu(page).map(|(_, items, i)| items[i].0)
    }
    pub(super) fn select(&mut self, page: Page, section: Section) {
        let Some((_, items, _)) = self.menu(page) else {
            return;
        };
        let Some(index) = items.iter().position(|(key, _)| *key == section) else {
            return;
        };
        match page {
            Page::RyzenSmu => self.smu = index,
            Page::Gpu => self.gpu = index,
            Page::Fan => self.fan = index,
            Page::Settings => self.settings = index,
            Page::Osd => self.osd = index,
            _ => {}
        }
    }
}

impl ControlForgeApp {
    pub(super) fn section_bar(
        &self,
        active: Section,
        padding: f32,
        right: f32,
        available: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let page = self.page;
        let (title, items, _) = self.sections.menu(page).unwrap();
        let tabs = div()
            .flex()
            .gap_1()
            .p_1()
            .rounded(px(12.))
            .bg(self.panel_color())
            .children(items.iter().copied().map(|(key, label)| {
                let selected = active == key;
                div()
                    .id(format!("section-{key:?}"))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .flex()
                    .justify_center()
                    .items_center()
                    .px_4()
                    .py_2()
                    .when(available < 500., |d| d.flex_1().px_1())
                    .when(selected, |d| {
                        d.bg(self.tinted())
                            .font_weight(FontWeight::SEMIBOLD)
                            .gap_2()
                            .child(div().size(px(6.)).rounded_full().bg(self.accent_color()))
                    })
                    .when(!selected, |d| {
                        d.text_color(self.muted_text_color())
                            .hover(|h| h.bg(self.sidebar_color()).text_color(self.text_color()))
                    })
                    .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.sections.current(page) != Some(key) {
                                this.motion.note_page_change();
                            }
                            this.sections.select(page, key);
                            if page == Page::Settings && key == General {
                                this.refresh_lock_states(cx);
                            }
                            cx.notify();
                        }))
            }));
        div()
            .flex_shrink_0()
            .flex()
            .justify_center()
            .pt_4()
            .pb_2()
            .pl(gpui::rems(padding / 16.))
            .pr(px(right))
            .child(
                div()
                    .w_full()
                    .max_w(px(1320.))
                    .flex()
                    .gap_2()
                    .when(available >= 500., |d| d.items_center().justify_between())
                    .when(available < 500., |d| d.flex_col())
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(tabs),
            )
    }
    pub(super) fn section_label(&self, kind: Icon, title: &str) -> Div {
        div()
            .flex()
            .gap_2()
            .items_center()
            .child(icon(kind, 18., self.muted_text_color()))
            .child(self.heading(title))
    }
    pub(super) fn section_stack(&self) -> Div {
        div().flex().flex_col().gap_4().min_w_0()
    }
    fn option_grid(&self, available: f32) -> Div {
        div()
            .grid()
            .grid_cols(if available >= 640. { 2 } else { 1 })
            .gap_2()
    }
    fn curve_controls(&self, core: Option<usize>, value: i32, cx: &mut Context<Self>) -> Div {
        let name = core
            .map(|c| format!("核心 {c}"))
            .unwrap_or_else(|| "全核".to_owned());
        let target = core
            .map(SmuInputTarget::CurveCore)
            .unwrap_or(SmuInputTarget::CurveAll);
        let editing = self.is_smu_input_active(target);
        let edit_display = self.smu_input_display(target);
        let edit_focus = self
            .smu_input
            .as_ref()
            .filter(|ed| ed.target == target)
            .map(|ed| ed.focus.clone());
        let step = |delta: i32, cx: &mut Context<Self>| {
            self.step_button(
                &format!("co-{core:?}-{delta}"),
                if delta < 0 { "−" } else { "+" },
                move |this, cx| {
                    if this.is_smu_input_active(target) {
                        this.commit_smu_input(cx);
                    }
                    match core {
                        Some(c) => this.adjust_smu_core(c, delta, cx),
                        None => this.adjust_smu_all(delta, cx),
                    }
                },
                cx,
            )
        };
        let mut input_box = div()
            .id(format!("co-input-{core:?}"))
            .min_w(px(64.))
            .px_2()
            .py_1()
            .rounded(px(8.))
            .border_1()
            .border_color(if editing {
                self.accent_color()
            } else {
                self.border_color()
            })
            .bg(if editing {
                self.tinted()
            } else {
                self.sidebar_color()
            })
            .hover(|d| d.border_color(self.accent_color()))
            .cursor_pointer()
            .text_center()
            .font_weight(FontWeight::SEMIBOLD)
            .text_lg()
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_smu_input(target, value, window, cx);
            }))
            .child(edit_display.unwrap_or_else(|| value.to_string()));
        if let Some(focus) = edit_focus {
            input_box = input_box.track_focus(&focus).on_key_down(cx.listener(
                |this, event: &KeyDownEvent, _, cx| {
                    this.handle_smu_input_key(event, cx);
                },
            ));
        }
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(step(-1, cx))
            .child(input_box)
            .child(step(1, cx))
            .when(editing, |d| {
                d.child(self.step_button(
                    &format!("co-confirm-{core:?}"),
                    "确定",
                    move |this, cx| this.commit_smu_input(cx),
                    cx,
                ))
            })
            .child(self.primary_button(
                &format!("co-apply-{core:?}"),
                &format!("应用到{name}"),
                move |this, cx| match core {
                    Some(c) => this.apply_smu_core(c, cx),
                    None => this.apply_smu_all(cx),
                },
                cx,
            ))
    }
    fn smu_cores(&self, available: f32, cx: &mut Context<Self>) -> Div {
        let smu = &self.config.smu;
        let count = self.smu_core_count.min(smu.curve_optimizer_per_core.len());
        let cols = if available >= 550. && count % 6 == 0 {
            6
        } else if available >= 440. {
            4
        } else {
            3
        };
        let selected = self.selected_core.min(count.saturating_sub(1));
        let cores = div().grid().grid_cols(cols).gap_2().children(
            smu.curve_optimizer_per_core
                .iter()
                .copied()
                .take(count)
                .enumerate()
                .map(|(core, value)| {
                    let active = core == selected;
                    self.cell()
                        .id(("smu-core", core))
                        .px_2()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .when(available < 700., |d| d.py_1())
                        .cursor_pointer()
                        .hover(|h| h.bg(self.tinted()))
                        .when(active, |d| {
                            d.bg(self.tinted()).border_color(self.accent_color())
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(self.caption(format!("核心 {core}")))
                                .when(active, |d| {
                                    d.child(
                                        div().size(px(7.)).bg(self.accent_color()).rounded_full(),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(value.to_string()),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if this
                                .smu_input
                                .as_ref()
                                .is_some_and(|ed| ed.target != SmuInputTarget::CurveCore(core))
                            {
                                this.commit_smu_input(cx);
                            }
                            if this.selected_core == core {
                                this.open_smu_input(
                                    SmuInputTarget::CurveCore(core),
                                    value,
                                    window,
                                    cx,
                                );
                            } else {
                                this.selected_core = core;
                                cx.notify();
                            }
                        }))
                }),
        );
        self.section_stack()
            .child(self.smu_mini_telemetry(available))
            .child(
                self.panel()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(self.section_label(Icon::Chip, "全核调节"))
                            .child(self.caption("对所有核心使用同一个偏移值")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .id("smu-all-boot-toggle")
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .px_3()
                                    .py_1()
                                    .rounded(px(9.))
                                    .border_1()
                                    .border_color(if self.config.startup.smu_curve_all {
                                        self.accent_color()
                                    } else {
                                        self.border_color()
                                    })
                                    .bg(if self.config.startup.smu_curve_all {
                                        self.tinted()
                                    } else {
                                        self.sidebar_color()
                                    })
                                    .cursor_pointer()
                                    .child(self.caption("开机"))
                                    .child(self.switch(self.config.startup.smu_curve_all))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_config_bool("startup.smu_curve_all", cx)
                                    })),
                            )
                            .child(self.curve_controls(None, smu.curve_optimizer_all, cx)),
                    ),
            )
            .child(
                self.panel()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(self.section_label(Icon::Cpu, "分核心调节"))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        div()
                                            .id("smu-per-core-boot-toggle")
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .px_3()
                                            .py_1()
                                            .rounded(px(9.))
                                            .border_1()
                                            .border_color(if self.config.startup.smu_curve_per_core
                                            {
                                                self.accent_color()
                                            } else {
                                                self.border_color()
                                            })
                                            .bg(if self.config.startup.smu_curve_per_core {
                                                self.tinted()
                                            } else {
                                                self.sidebar_color()
                                            })
                                            .cursor_pointer()
                                            .child(self.caption("开机应用分核"))
                                            .child(
                                                self.switch(self.config.startup.smu_curve_per_core),
                                            )
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.toggle_config_bool(
                                                    "startup.smu_curve_per_core",
                                                    cx,
                                                )
                                            })),
                                    )
                                    .child(self.caption(format!("{count} 个物理核心"))),
                            ),
                    )
                    .child(cores)
                    .when(count > 0, |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(self.heading(&format!("已选核心 {selected}")))
                                        .child(self.caption("点击上方卡片切换核心")),
                                )
                                .child(self.curve_controls(
                                    Some(selected),
                                    smu.curve_optimizer_per_core[selected],
                                    cx,
                                )),
                        )
                    })
                    .when(count == 0, |d| {
                        d.child(self.caption("未检测到可调节的物理核心"))
                    }),
            )
            .child(
                self.caption(
                    "偏移范围 −100 至 +100，负值表示降压（低于 −30 属激进降压，可能死机或重启）。点击数值可直接键盘输入（Enter 确认，Esc 取消），点击应用后写入设备。",
                ),
            )
    }
    pub(super) fn smu_mini_telemetry(&self, available: f32) -> Div {
        let t = self.telemetry.as_ref();
        let power_history = self.cpu_power_history.iter().copied().collect::<Vec<_>>();
        let temp_history = self
            .telemetry_history
            .iter()
            .map(|v| v.0)
            .collect::<Vec<_>>();
        let accent = self.accent_color();
        let secondary = self.chart_secondary_color();
        let metric_cell = |label: &'static str, value: String| {
            self.cell()
                .px_3()
                .py_2()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(self.caption(label))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(value))
        };
        let spark_cell = |label: &'static str,
                          value: String,
                          history: Vec<Option<f64>>,
                          limit: f64,
                          color: gpui::Rgba| {
            self.cell()
                .px_3()
                .py_2()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .flex_shrink_0()
                        .child(self.caption(label))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(value)),
                )
                .child(
                    canvas(
                        |_, _, _| {},
                        move |rect, _, window, _| {
                            paint_sparkline(rect, &history, limit, color, window)
                        },
                    )
                    .flex_1()
                    .min_w(px(56.))
                    .h(px(28.)),
                )
        };
        self.panel().py_2().gap_2().child(
            div()
                .grid()
                .grid_cols(if available >= 760. {
                    5
                } else if available >= 520. {
                    3
                } else {
                    2
                })
                .gap_2()
                .child(metric_cell(
                    "频率",
                    format_mhz(t.and_then(|v| v.cpu_frequency_mhz)),
                ))
                .child(metric_cell(
                    "使用率",
                    format_percent(t.and_then(|v| v.cpu_usage_percent)),
                ))
                .child(metric_cell(
                    "电压",
                    format_volts(t.and_then(|v| v.cpu_voltage_v)),
                ))
                .child(spark_cell(
                    "封装功耗",
                    format_watts(t.and_then(|v| v.cpu_package_power_watts)),
                    power_history,
                    150.,
                    accent,
                ))
                .child(spark_cell(
                    "CPU 温度",
                    format_celsius(t.and_then(|v| v.cpu_temperature_c)),
                    temp_history,
                    110.,
                    secondary,
                )),
        )
    }

    fn pawnio_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.pawnio_installed != Some(false) {
            return None;
        }
        let warn = rgb(0xF59E0B);
        Some(
            self.panel()
                .py_3()
                .border_1()
                .border_color(warn)
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .px_2()
                                        .py(px(2.))
                                        .rounded_full()
                                        .bg(warn)
                                        .text_color(rgb(0x121212))
                                        .text_size(px(10.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child("缺少驱动"),
                                )
                                .child(self.heading("未检测到 PawnIO 驱动")),
                        )
                        .child(self.caption(
                            "未安装时：SMU 功耗/电流/温度/电压调节、Curve Optimizer 全核与分核降压均不可用。安装后请重启软件。",
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            div()
                                .id("smu-pawnio-download")
                                .px_3()
                                .py_2()
                                .rounded(px(9.))
                                .bg(warn)
                                .text_color(rgb(0x121212))
                                .font_weight(FontWeight::SEMIBOLD)
                                .cursor_pointer()
                                .hover(|d| d.opacity(0.88))
                                .on_click(cx.listener(|_, _, _, _| open_url(PAWNIO_DOWNLOAD_URL)))
                                .child("下载 PawnIO"),
                        )
                        .child(self.step_button(
                            "smu-pawnio-recheck",
                            "重新检测",
                            Self::check_pawnio_installed,
                            cx,
                        )),
                ),
        )
    }

    pub(super) fn ryzen_smu_page(&self, available: f32, cx: &mut Context<Self>) -> Div {
        let banner = self.pawnio_banner(cx);
        match self.sections.current(Page::RyzenSmu) {
            Some(Cores) => {
                let mut stack = self.section_stack();
                if let Some(b) = banner {
                    stack = stack.child(b);
                }
                return stack.child(self.smu_cores(available, cx));
            }
            Some(Limits) => {
                let mut stack = self.section_stack();
                if let Some(b) = banner {
                    stack = stack.child(b);
                }
                return stack
                    .child(self.smu_mini_telemetry(available))
                    .child(self.smu_limits(available, cx));
            }
            _ => {}
        }
        let t = self.telemetry.as_ref();
        let cpu = self.cpu_power_history.iter().copied().collect::<Vec<_>>();
        let temp = self
            .telemetry_history
            .iter()
            .map(|v| v.0)
            .collect::<Vec<_>>();
        let color = self.accent_color();
        self.section_stack()
            .child(
                div()
                    .grid()
                    .grid_cols(3)
                    .gap_2()
                    .child(
                        self.parameter_tile(
                            "频率",
                            format_mhz(t.and_then(|v| v.cpu_frequency_mhz)),
                        ),
                    )
                    .child(self.parameter_tile(
                        "使用率",
                        format_percent(t.and_then(|v| v.cpu_usage_percent)),
                    ))
                    .child(
                        self.parameter_tile("电压", format_volts(t.and_then(|v| v.cpu_voltage_v))),
                    ),
            )
            .child(
                self.option_grid(available).gap_4().children(
                    [
                        (
                            "封装功耗",
                            format_watts(t.and_then(|v| v.cpu_package_power_watts)),
                            cpu,
                            150.,
                            "0–150 W",
                        ),
                        (
                            "CPU 温度",
                            format_celsius(t.and_then(|v| v.cpu_temperature_c)),
                            temp,
                            110.,
                            "0–110 °C",
                        ),
                    ]
                    .into_iter()
                    .map(|(label, value, history, limit, range)| {
                        let grid = self.border_color();
                        self.panel()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(self.heading(label))
                                    .child(self.caption(range)),
                            )
                            .child(
                                div()
                                    .text_2xl()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(value),
                            )
                            .child(
                                canvas(
                                    |_, _, _| {},
                                    move |rect, _, window, _| {
                                        let mut lines = PathBuilder::stroke(px(1.));
                                        for n in 0..=4 {
                                            let y = rect.top() + rect.size.height * (n as f32 / 4.);
                                            lines.move_to(point(rect.left(), y));
                                            lines.line_to(point(rect.right(), y));
                                        }
                                        if let Ok(path) = lines.build() {
                                            window.paint_path(path, grid);
                                        }
                                        paint_sparkline(rect, &history, limit, color, window)
                                    },
                                )
                                .w_full()
                                .h(px(160.)),
                            )
                    }),
                ),
            )
            .child(self.caption(self.telemetry_message.clone()))
    }
    fn toggle_group(
        &self,
        available: f32,
        kind: Icon,
        title: &str,
        items: &[(&'static str, &'static str, bool)],
        cx: &mut Context<Self>,
    ) -> Div {
        self.panel()
            .gap_2()
            .child(self.section_label(kind, title))
            .child(
                self.option_grid(available).children(
                    items
                        .iter()
                        .copied()
                        .map(|(key, label, on)| self.config_toggle(key, label, on, key, cx)),
                ),
            )
    }
    pub(super) fn osd_page(&self, available: f32, cx: &mut Context<Self>) -> Div {
        let o = &self.config.osd;
        let mut page =
            self.section_stack().child(
                self.panel()
                    .py_2()
                    .flex_row()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .id("osd-enabled")
                            .flex()
                            .items_center()
                            .gap_4()
                            .cursor_pointer()
                            .child(self.switch(o.enabled))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(self.heading("启用屏幕提示"))
                                    .when(!o.enabled, |d| {
                                        d.child(self.caption("已关闭，以下子选项暂不生效"))
                                    }),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_config_bool("osd.enabled", cx)
                            })),
                    )
                    .child(self.step_button(
                        "osd-preview-window",
                        "预览浮窗",
                        Self::show_osd_preview,
                        cx,
                    )),
            );
        let group = |d: Div, enabled: bool| d.when(!enabled, |d| d.opacity(0.45));
        match self.sections.current(Page::Osd) {
            Some(Alerts) => page
                .child(group(
                    self.toggle_group(
                        available,
                        Icon::Keys,
                        "键盘与触摸板",
                        &[
                            ("osd.show_lock_keys", "大写与数字锁定", o.show_lock_keys),
                            (
                                "osd.show_keyboard_backlight",
                                "键盘背光档位",
                                o.show_keyboard_backlight,
                            ),
                            ("osd.show_fn_lock", "功能键锁定", o.show_fn_lock),
                            ("osd.show_touchpad", "触摸板锁定", o.show_touchpad),
                        ],
                        cx,
                    ),
                    o.enabled,
                ))
                .child(group(
                    self.toggle_group(
                        available,
                        Icon::Pulse,
                        "性能模式",
                        &[
                            (
                                "osd.show_performance_mode",
                                "模式切换",
                                o.show_performance_mode,
                            ),
                            (
                                "osd.show_perf_telemetry",
                                "附带温度 / 风扇 / 电量",
                                o.show_perf_telemetry,
                            ),
                        ],
                        cx,
                    ),
                    o.enabled,
                ))
                .child(group(
                    self.toggle_group(
                        available,
                        Icon::Display,
                        "声音与媒体",
                        &[
                            ("osd.show_volume", "音量指示", o.show_volume),
                            ("osd.show_media", "媒体播放提示", o.show_media),
                            (
                                "osd.suppress_native_volume_osd",
                                "隐藏 Windows 音量弹窗",
                                o.suppress_native_volume_osd,
                            ),
                        ],
                        cx,
                    ),
                    o.enabled,
                )),
            Some(Layout) => {
                let style_panel = self
                    .panel()
                    .gap_2()
                    .child(self.section_label(Icon::Color, "浮窗样式"))
                    .child(
                        self.option_grid(available).children(
                            OsdStyle::ALL.into_iter().map(|style| {
                                let selected = o.style == style;
                                let id = match style {
                                    OsdStyle::Ribbon => "osd-style-ribbon",
                                    OsdStyle::Capsule => "osd-style-capsule",
                                    OsdStyle::SmoothPill => "osd-style-smooth-pill",
                                };
                                self.cell()
                                    .id(id)
                                    .cursor_pointer()
                                    .hover(|d| d.bg(self.tinted()))
                                    .when(selected, |d| {
                                        d.bg(self.tinted()).border_color(self.accent_color())
                                    })
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(self.heading(style.label()))
                                            .when(selected, |d| {
                                                d.child(
                                                    div()
                                                        .text_color(self.accent_color())
                                                        .child("✓"),
                                                )
                                            }),
                                    )
                                    .child(self.caption(style.description()))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_osd_style(style, cx)
                                    }))
                            }),
                        ),
                    )
                    .child(self.caption(
                        "灵动胶囊采用亚克力半透明质感；Smooth 胶囊参考 fursonek/Smooth 的玻璃层级（底色 tint + 顶部高光 + 亮边描边），配色随系统深浅色即时切换；三类样式均支持「附带温度 / 风扇 / 电量」扩展信息 chip 行。位置、缩放、不透明度与时长沿用下方设置。",
                    ));
                let mut position = self
                    .panel()
                    .gap_2()
                    .child(self.section_label(Icon::Display, "浮窗位置"))
                    .child(
                        div().grid().grid_cols(3).gap_2().children(
                            [
                                ("TopCenter", "顶部居中"),
                                ("BottomCenter", "底部居中"),
                                ("Custom", "自定义位置"),
                            ]
                            .into_iter()
                            .map(|(key, label)| {
                                self.cell()
                                    .id(format!("osd-{key}"))
                                    .px_1()
                                    .text_center()
                                    .cursor_pointer()
                                    .hover(|d| d.bg(self.tinted()))
                                    .when(o.position == key, |d| {
                                        d.bg(self.tinted()).border_color(self.accent_color())
                                    })
                                    .child(label)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_osd_position(key, cx)
                                    }))
                            }),
                        ),
                    );
                if o.position == "Custom" {
                    position = position.child(
                        self.option_grid(available)
                            .child(self.osd_value_row(
                                "custom_x",
                                "水平位置",
                                format!("{}%", o.custom_x),
                                1,
                                cx,
                            ))
                            .child(self.osd_value_row(
                                "custom_y",
                                "垂直位置",
                                format!("{}%", o.custom_y),
                                1,
                                cx,
                            )),
                    );
                }
                page = page.child(style_panel).child(position);
                page.child(
                    self.panel()
                        .gap_2()
                        .child(self.section_label(Icon::Controls, "大小与时间"))
                        .child(
                            self.option_grid(available)
                                .child(self.osd_value_row(
                                    "opacity",
                                    "不透明度",
                                    format!("{}%", o.opacity),
                                    5,
                                    cx,
                                ))
                                .child(self.osd_value_row(
                                    "scale",
                                    "浮窗缩放",
                                    format!("{}%", o.scale),
                                    5,
                                    cx,
                                ))
                                .child(self.osd_value_row(
                                    "animation_ms",
                                    "出入场动画",
                                    format!("{} ms", o.animation_ms),
                                    20,
                                    cx,
                                ))
                                .child(self.osd_value_row(
                                    "duration_ms",
                                    "显示时长",
                                    format!("{} ms", o.duration_ms),
                                    100,
                                    cx,
                                ))
                                .child(self.osd_value_row(
                                    "poll_interval_ms",
                                    "状态轮询间隔",
                                    format!("{} ms", o.poll_interval_ms),
                                    100,
                                    cx,
                                )),
                        ),
                )
            }
            _ => page
                .child(
                    self.panel()
                        .child(self.section_label(Icon::Controls, "系统音量"))
                        .child(
                            self.osd_volume
                                .map(|(v, m)| format!("{v}%{}", if m { " · 已静音" } else { "" }))
                                .unwrap_or_else(|| "正在读取音量…".into()),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .flex_wrap()
                                .child(self.step_button(
                                    "volume-down",
                                    "音量 −5",
                                    |this, cx| this.set_osd_volume(-5, cx),
                                    cx,
                                ))
                                .child(self.step_button(
                                    "volume-up",
                                    "音量 +5",
                                    |this, cx| this.set_osd_volume(5, cx),
                                    cx,
                                ))
                                .child(self.step_button(
                                    "mute",
                                    "切换静音",
                                    Self::toggle_osd_mute,
                                    cx,
                                )),
                        ),
                )
                .child(
                    self.panel()
                        .child(self.section_label(Icon::Display, "媒体播放"))
                        .child(self.media_session_message.clone())
                        .child(
                            div().flex().flex_wrap().gap_2().children(
                                [
                                    ("prev", "上一曲"),
                                    ("playpause", "播放 / 暂停"),
                                    ("next", "下一曲"),
                                ]
                                .into_iter()
                                .map(|(cmd, label)| {
                                    self.step_button(
                                        cmd,
                                        label,
                                        move |this, cx| {
                                            this.run_hardware_action(
                                                label,
                                                move || {
                                                    crate::modules::oem::send_media_command(cmd)
                                                },
                                                cx,
                                            )
                                        },
                                        cx,
                                    )
                                }),
                            ),
                        ),
                ),
        }
    }
    /// 「设置 → 常规设置」页签：原独立的「常规设置」页（设备快捷开关）合并至此。
    pub(super) fn general_settings_body(&self, available: f32, cx: &mut Context<Self>) -> Div {
        let lock_items = [
            (LockKey::Caps, "大写键锁定"),
            (LockKey::Num, "数字键锁定"),
            (LockKey::Fn, "功能键锁定"),
            (LockKey::Touchpad, "触摸板锁定"),
        ];
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                self.panel()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(self.section_label(Icon::Keys, "锁定控制"))
                            .child(self.step_button(
                                "refresh-lock-states",
                                if self.lock_states_loading {
                                    "读取中…"
                                } else {
                                    "刷新状态"
                                },
                                Self::refresh_lock_states,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .grid()
                            .grid_cols(if available >= 800. { 4 } else { 2 })
                            .gap_2()
                            .children(lock_items.into_iter().enumerate().map(
                                |(index, (key, label))| {
                                    let status = match self.lock_states[index] {
                                        Some(true) => "已开启",
                                        Some(false) => "已关闭",
                                        None if self.lock_states_loading => "读取中…",
                                        None => "未知",
                                    };
                                    div()
                                        .id(format!("lock-control-{index}"))
                                        .px_3()
                                        .py_2()
                                        .rounded(px(9.))
                                        .border_1()
                                        .border_color(self.border_color())
                                        .bg(self.sidebar_color())
                                        .cursor_pointer()
                                        .when(self.hardware_action_pending, |this| {
                                            this.opacity(0.5)
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.toggle_lock(key, cx)
                                        }))
                                        .flex()
                                        .flex_col()
                                        .gap_2()
                                        .hover(|d| d.bg(self.tinted()))
                                        .child(label)
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .child(self.caption(status))
                                                .when_some(self.lock_states[index], |d, on| {
                                                    d.child(self.switch(on))
                                                }),
                                        )
                                },
                            )),
                    ),
            )
            .child(
                self.panel()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .child(self.heading("机身 Logo 灯"))
                    .child({
                        let logo_is_on = self.logo_light == Some(true);
                        let logo_is_off = self.logo_light == Some(false);
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(self.caption(match self.logo_light {
                                Some(true) => "当前：已开启",
                                Some(false) => "当前：已关闭",
                                None => "当前：未知",
                            }))
                            .child(
                                div()
                                    .id("logo-light-on")
                                    .px_4()
                                    .py_2()
                                    .rounded(px(9.))
                                    .cursor_pointer()
                                    .when(logo_is_on, |d| {
                                        d.bg(self.accent_color()).text_color(self.on_accent())
                                    })
                                    .when(!logo_is_on, |d| {
                                        d.border_1()
                                            .border_color(self.border_color())
                                            .bg(self.sidebar_color())
                                            .hover(|h| h.bg(self.tinted()))
                                    })
                                    .when(self.hardware_action_pending, |this| this.opacity(0.5))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.logo_light = Some(true);
                                        this.run_hardware_action(
                                            "开启 Logo 灯",
                                            || crate::modules::oem::set_logo_light(true),
                                            cx,
                                        )
                                    }))
                                    .child("开启"),
                            )
                            .child(
                                div()
                                    .id("logo-light-off")
                                    .px_4()
                                    .py_2()
                                    .rounded(px(9.))
                                    .cursor_pointer()
                                    .when(logo_is_off, |d| {
                                        d.bg(self.accent_color()).text_color(self.on_accent())
                                    })
                                    .when(!logo_is_off, |d| {
                                        d.border_1()
                                            .border_color(self.border_color())
                                            .bg(self.sidebar_color())
                                            .hover(|h| h.bg(self.tinted()))
                                    })
                                    .when(self.hardware_action_pending, |this| this.opacity(0.5))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.logo_light = Some(false);
                                        this.run_hardware_action(
                                            "关闭 Logo 灯",
                                            || crate::modules::oem::set_logo_light(false),
                                            cx,
                                        )
                                    }))
                                    .child("关闭"),
                            )
                    }),
            )
            .child(
                self.panel()
                    .gap_2()
                    .child(self.heading("控制偏好"))
                    .child(
                        div()
                            .grid()
                            .grid_cols(if available >= 650. { 2 } else { 1 })
                            .gap_2()
                            .child(self.config_toggle(
                                "general-merge-fan-curves",
                                "合并 CPU / GPU 风扇曲线",
                                self.config.fan.merge_curves,
                                "fan.merge_curves",
                                cx,
                            ))
                            .child(self.config_toggle(
                                "general-cpu-per-core-optimizer",
                                "CPU 页面使用分核心偏移",
                                self.config.startup.cpu_curve_optimizer_per_core,
                                "startup.cpu_curve_optimizer_per_core",
                                cx,
                            )),
                    )
                    .child(self.caption("合并后，自动风扇控制会使用同一条温度曲线。")),
            )
    }

    /// 动画设置：窗口过渡、入口淡入与界面动效，默认跟随 Windows「动画效果」。
    pub(super) fn animation_settings_body(&self, _available: f32, cx: &mut Context<Self>) -> Div {
        let sys = motion::windows_animations_enabled();
        let win_on = self.window_transition_enabled();
        let ui_on = self.ui_animation_enabled();
        let entry_on = self.entry_fade_enabled();
        let win_follow = self.config.animation.window_transition.is_none();
        let ui_follow = self.config.animation.ui_animation.is_none();
        let toggle_row = |kind: Icon,
                          title: &'static str,
                          desc: &'static str,
                          action: &'static str,
                          on: bool,
                          follow: bool,
                          cx: &mut Context<Self>| {
            self.setting_row(kind, title, desc)
                .id(action)
                .cursor_pointer()
                .hover(|d| d.opacity(0.92))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(self.caption(if follow {
                            "跟随 Windows（开）"
                        } else if on {
                            "开"
                        } else {
                            "关"
                        }))
                        .child(self.switch(on)),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_config_bool(action, cx);
                    cx.notify();
                }))
        };
        let mut body = self
            .section_stack()
            .child(
                self.panel()
                    .child(self.section_label(Icon::Pulse, "动画"))
                    .child(self.caption(format!(
                        "Windows「动画效果」当前为{}；窗口过渡与界面动画默认跟随系统设置，修改后立即生效。",
                        if sys { "开启" } else { "关闭" }
                    ))),
            )
            .child(toggle_row(
                Icon::Display,
                "窗口过渡动画",
                "窗口显示、隐藏、最小化与还原时的淡入淡出。跟随 Windows 的「动画效果」设置。",
                "animation.window_transition",
                win_on,
                win_follow,
                cx,
            ))
            .child(toggle_row(
                Icon::Rocket,
                "入口淡入",
                "从托盘图标、全局快捷键或开机恢复等入口打开控制台时淡入；关闭时直接显示，系统卡顿时也能尽快看到。仅在窗口过渡动画开启时生效。",
                "animation.entry_fade",
                entry_on,
                false,
                cx,
            ))
            .child(toggle_row(
                Icon::Color,
                "界面动画",
                "页面和弹窗的过渡、侧栏选中标记滑动，以及图标的悬停动效。默认跟随 Windows 的「动画效果」设置。",
                "animation.ui_animation",
                ui_on,
                ui_follow,
                cx,
            ));
        if !win_follow || !ui_follow {
            let mut resets = div().flex().flex_wrap().gap_2();
            if !win_follow {
                resets = resets.child(
                    div()
                        .id("animation-window-follow-system")
                        .px_3()
                        .py_1p5()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(self.border_color())
                        .bg(self.sidebar_color())
                        .cursor_pointer()
                        .hover(|d| d.bg(self.tinted()))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_config_bool("animation.window_follow_system", cx);
                            cx.notify();
                        }))
                        .child(self.caption("窗口过渡：恢复跟随系统")),
                );
            }
            if !ui_follow {
                resets = resets.child(
                    div()
                        .id("animation-ui-follow-system")
                        .px_3()
                        .py_1p5()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(self.border_color())
                        .bg(self.sidebar_color())
                        .cursor_pointer()
                        .hover(|d| d.bg(self.tinted()))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_config_bool("animation.ui_follow_system", cx);
                            cx.notify();
                        }))
                        .child(self.caption("界面动画：恢复跟随系统")),
                );
            }
            body = body.child(resets);
        }
        body
    }

    pub(super) fn settings_page(&self, available: f32, cx: &mut Context<Self>) -> Div {
        let s = &self.config.startup;
        let release_url = self.latest_release_url.clone();
        let update_card = self
            .panel()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(self.section_label(Icon::Bell, "软件更新"))
                    .child(self.caption(format!("当前版本 v{APP_VERSION}"))),
            )
            .child(self.caption(self.update_status.clone()))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .id("settings-check-update")
                            .px_4()
                            .py_2()
                            .rounded(px(9.))
                            .bg(self.accent_color())
                            .text_color(self.on_accent())
                            .cursor_pointer()
                            .when(self.update_checking, |d| d.opacity(0.5))
                            .hover(|d| d.opacity(0.88))
                            .on_click(cx.listener(|this, _, _, cx| this.check_app_update(true, cx)))
                            .child(if self.update_checking {
                                "检查中…"
                            } else {
                                "检查更新"
                            }),
                    )
                    .child(
                        div()
                            .id("settings-open-releases")
                            .px_4()
                            .py_2()
                            .rounded(px(9.))
                            .border_1()
                            .border_color(self.border_color())
                            .bg(self.sidebar_color())
                            .cursor_pointer()
                            .hover(|d| d.bg(self.tinted()))
                            .on_click(cx.listener(move |_, _, _, _| open_url(&release_url)))
                            .child("打开 GitHub 发布页"),
                    ),
            );
        let author_card = self
            .panel()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(logo_vector::dragon_logo(46.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(self.heading("Azurmardraco奈特萨玛"))
                            .child(self.caption("Forge重构更新")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .id("settings-open-bilibili")
                            .px_4()
                            .py_2()
                            .rounded(px(9.))
                            .bg(self.accent_color())
                            .text_color(self.on_accent())
                            .cursor_pointer()
                            .hover(|d| d.opacity(0.88))
                            .on_click(cx.listener(|_, _, _, _| open_url(AUTHOR_BILIBILI_URL)))
                            .child("哔哩哔哩空间"),
                    )
                    .child(
                        div()
                            .id("settings-open-github-author")
                            .px_4()
                            .py_2()
                            .rounded(px(9.))
                            .border_1()
                            .border_color(self.border_color())
                            .bg(self.sidebar_color())
                            .cursor_pointer()
                            .hover(|d| d.bg(self.tinted()))
                            .on_click(cx.listener(|_, _, _, _| open_url(AUTHOR_GITHUB_URL)))
                            .child("GitHub 主页"),
                    )
                    .child(
                        div()
                            .id("settings-open-qq-group")
                            .px_4()
                            .py_2()
                            .rounded(px(9.))
                            .border_1()
                            .border_color(self.border_color())
                            .bg(self.sidebar_color())
                            .cursor_pointer()
                            .hover(|d| d.bg(self.tinted()))
                            .on_click(cx.listener(|_, _, _, _| open_url(COMMUNITY_QQ_GROUP_URL)))
                            .child("QQ 群"),
                    ),
            );
        let upstream_author_card = self
            .panel()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        img(brand::upstream_avatar_path())
                            .w(px(46.))
                            .h(px(46.))
                            .flex_shrink_0()
                            .rounded_full()
                            .border_1()
                            .border_color(self.border_color())
                            .object_fit(ObjectFit::Cover),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(self.heading("GaoXanSheng（高旭生）"))
                            .child(self.caption("JiaoLong Control 原作者")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .id("settings-open-github-upstream")
                            .px_4()
                            .py_2()
                            .rounded(px(9.))
                            .border_1()
                            .border_color(self.border_color())
                            .bg(self.sidebar_color())
                            .cursor_pointer()
                            .hover(|d| d.bg(self.tinted()))
                            .on_click(
                                cx.listener(|_, _, _, _| open_url(UPSTREAM_AUTHOR_GITHUB_URL)),
                            )
                            .child("GitHub 主页"),
                    )
                    .child(
                        div()
                            .id("settings-open-qq-group-upstream")
                            .px_4()
                            .py_2()
                            .rounded(px(9.))
                            .border_1()
                            .border_color(self.border_color())
                            .bg(self.sidebar_color())
                            .cursor_pointer()
                            .hover(|d| d.bg(self.tinted()))
                            .on_click(cx.listener(|_, _, _, _| open_url(COMMUNITY_QQ_GROUP_URL)))
                            .child("QQ 群"),
                    ),
            );
        // 电池阈值原作者致谢卡片（合并自上游 v0.2.3）。
        let battery_author_card = self
            .panel()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        img(brand::battery_author_avatar_path())
                            .w(px(46.))
                            .h(px(46.))
                            .flex_shrink_0()
                            .rounded_full()
                            .border_1()
                            .border_color(self.border_color())
                            .object_fit(ObjectFit::Cover),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(self.heading("哦啵啵啵oo"))
                            .child(self.caption("蛟龙 16 Pro 电池电量阈值控制作者")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .id("settings-open-bilibili-battery")
                            .px_4()
                            .py_2()
                            .rounded(px(9.))
                            .bg(self.accent_color())
                            .text_color(self.on_accent())
                            .cursor_pointer()
                            .hover(|d| d.opacity(0.88))
                            .on_click(
                                cx.listener(|_, _, _, _| open_url(BATTERY_AUTHOR_BILIBILI_URL)),
                            )
                            .child("哔哩哔哩空间"),
                    )
                    .child(
                        div()
                            .id("settings-open-github-battery")
                            .px_4()
                            .py_2()
                            .rounded(px(9.))
                            .border_1()
                            .border_color(self.border_color())
                            .bg(self.sidebar_color())
                            .cursor_pointer()
                            .hover(|d| d.bg(self.tinted()))
                            .on_click(
                                cx.listener(|_, _, _, _| open_url(BATTERY_AUTHOR_GITHUB_URL)),
                            )
                            .child("GitHub 主页"),
                    )
                    .child(
                        div()
                            .id("settings-open-repo-battery")
                            .px_4()
                            .py_2()
                            .rounded(px(9.))
                            .border_1()
                            .border_color(self.border_color())
                            .bg(self.sidebar_color())
                            .cursor_pointer()
                            .hover(|d| d.bg(self.tinted()))
                            .on_click(cx.listener(|_, _, _, _| open_url(BATTERY_AUTHOR_REPO_URL)))
                            .child("原项目仓库"),
                    ),
            );
        let body = match self.sections.current(Page::Settings) {
            Some(Startup) => self
                .section_stack()
                .child(self.toggle_group(
                    available,
                    Icon::Rocket,
                    "开机行为",
                    &[
                        ("startup.auto_start", "开机自动启动", s.auto_start),
                        ("startup.boot_minimized", "开机后最小化", s.boot_minimized),
                    ],
                    cx,
                ))
                .child(self.toggle_group(
                    available,
                    Icon::Controls,
                    "启动时自动应用",
                    &[
                        ("startup.advanced_cpu", "CPU 参数", s.advanced_cpu),
                        ("startup.advanced_gpu", "GPU 参数", s.advanced_gpu),
                        ("startup.smu_curve_all", "SMU 全核偏移", s.smu_curve_all),
                        (
                            "startup.smu_curve_per_core",
                            "SMU 分核心偏移",
                            s.smu_curve_per_core,
                        ),
                        ("startup.advanced_fan", "高级风扇控制", s.advanced_fan),
                        ("startup.keyboard_gradient", "键盘渐变", s.keyboard_gradient),
                    ],
                    cx,
                ))
                .child(self.toggle_group(
                    available,
                    Icon::Chip,
                    "参数来源",
                    &[
                        (
                            "startup.cpu_curve_optimizer_per_core",
                            "CPU 页面使用分核心偏移",
                            s.cpu_curve_optimizer_per_core,
                        ),
                        (
                            "startup.gpu_use_advanced_offsets",
                            "GPU 启动时使用高级偏移",
                            s.gpu_use_advanced_offsets,
                        ),
                    ],
                    cx,
                )),
            Some(General) => self.general_settings_body(available, cx),
            Some(Animation) => self.animation_settings_body(available, cx),
            Some(Performance) => self
                .panel()
                .child(self.section_label(Icon::Bolt, "极致性能模式"))
                .child(self.caption(
                    "极速启动并自动应用已启用的 CPU、GPU、SMU 与风扇曲线配置；随后关闭界面遥测、背景图、OSD 与媒体监听，在后台低占用休眠，同时保持自动风扇控制持续运行。",
                ))
                .child(
                    self.cell()
                        .id("toggle-extreme-performance")
                        .flex()
                        .justify_between()
                        .items_center()
                        .cursor_pointer()
                        .child(if self.extreme_performance {
                            "已开启（后台低占用运行）"
                        } else {
                            "已关闭"
                        })
                        .child(self.switch(self.extreme_performance))
                        .on_click(
                            cx.listener(|this, _, _, cx| this.toggle_extreme_performance(cx)),
                        ))
                .child(self.caption(
                    "开启后从托盘恢复控制台窗口时会自动关闭极致性能模式并恢复完整遥测；关闭该选项则允许在保持极致模式的情况下查看控制台。",
                ))
                .child(
                    self.cell()
                        .id("toggle-close-extreme-on-window-show")
                        .flex()
                        .justify_between()
                        .items_center()
                        .cursor_pointer()
                        .child(if self.config.tray.disable_extreme_on_show {
                            "打开控制台窗口时自动关闭极致性能模式：已开启"
                        } else {
                            "打开控制台窗口时自动关闭极致性能模式：已关闭"
                        })
                        .child(self.switch(self.config.tray.disable_extreme_on_show))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.config.tray.disable_extreme_on_show =
                                !this.config.tray.disable_extreme_on_show;
                            this.notice = Some(if this.config.tray.disable_extreme_on_show {
                                "打开控制台窗口时自动关闭极致性能模式已开启".into()
                            } else {
                                "打开控制台窗口将保持极致性能模式".into()
                            });
                            let _ = this.config.save();
                            cx.notify();
                        })))
                .child(self.caption(
                    "关闭后托盘悬浮提示与右键菜单不再显示温度/功耗/风扇数据，也不再刷新托盘图标文字；极致性能模式下的托盘低频硬件采样将完全停止，托盘菜单操作仍可正常使用。",
                ))
                .child(
                    self.cell()
                        .id("toggle-tray-icon-data")
                        .flex()
                        .justify_between()
                        .items_center()
                        .cursor_pointer()
                        .child(if self.config.tray.show_icon_data {
                            "托盘图标数据显示：已开启"
                        } else {
                            "托盘图标数据显示：已关闭（最低开销）"
                        })
                        .child(self.switch(self.config.tray.show_icon_data))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.config.tray.show_icon_data = !this.config.tray.show_icon_data;
                            this.notice = Some(if this.config.tray.show_icon_data {
                                "托盘图标数据显示已开启".into()
                            } else {
                                "托盘图标数据显示已关闭：停止托盘数据刷新与低频采样".into()
                            });
                            let _ = this.config.save();
                            this.apply_tray_icon_data_setting();
                            cx.notify();
                        })))
                .child(
                    self.cell()
                        .id("toggle-debug-logging")
                        .flex()
                        .justify_between()
                        .items_center()
                        .cursor_pointer()
                        .child(if self.config.debug_logging {
                            "调试日志：已开启"
                        } else {
                            "调试日志：已关闭"
                        })
                        .child(self.switch(self.config.debug_logging))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.config.debug_logging = !this.config.debug_logging;
                            this.notice = Some(if this.config.debug_logging {
                                "调试日志已开启，操作记录将写入程序目录".into()
                            } else {
                                "调试日志已关闭".into()
                            });
                            let _ = this.config.save();
                            cx.notify();
                        })),
                ),
            _ => self.section_stack(),
        };
        self.section_stack()
            .child(body)
            .child(update_card)
            .child(author_card)
            .child(upstream_author_card)
            .child(battery_author_card)
    }
}
