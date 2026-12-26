use super::*;
use crate::{config::SmuConfig, modules::ryzen_smu};
use gpui::Div;

struct Limit {
    key: &'static str,
    label: &'static str,
    unit: &'static str,
    step: i32,
    min: i32,
    max: i32,
    start: i32,
    read: fn(&SmuConfig) -> i32,
    edit: fn(&mut SmuConfig) -> &mut i32,
}

impl Limit {
    fn adjust(&self, config: &mut SmuConfig, delta: i32) {
        let value = (self.edit)(config);
        // Zero represents "keep firmware default". For positive-floored limits,
        // stepping up from zero jumps straight to a safe starting value and
        // stepping down past the safety floor returns cleanly to zero.
        if self.min > 0 {
            if *value == 0 {
                if delta > 0 {
                    *value = self.start.clamp(self.min, self.max);
                }
                return;
            }
            let next = value.saturating_add(delta);
            *value = if next < self.min && delta < 0 {
                0
            } else {
                next.clamp(self.min, self.max)
            };
        } else {
            *value = value.saturating_add(delta).clamp(self.min, self.max);
        }
    }
}

// Keep the control, its display value and the edited field paired.
macro_rules! limit {
    ($field:ident, $key:literal, $label:literal, $unit:literal, $step:expr, $min:expr, $max:expr) => {
        limit!($field, $key, $label, $unit, $step, $min, $max, $min)
    };
    ($field:ident, $key:literal, $label:literal, $unit:literal, $step:expr, $min:expr, $max:expr, $start:expr) => {
        Limit {
            key: $key,
            label: $label,
            unit: $unit,
            step: $step,
            min: $min,
            max: $max,
            start: $start,
            read: |s| s.$field,
            edit: |s| &mut s.$field,
        }
    };
}

const LIMITS: [Limit; 15] = [
    limit!(
        stapm_limit,
        "StapmLimit",
        "长期功耗 · STAPM",
        "W",
        5,
        ryzen_smu::MIN_POWER_W,
        ryzen_smu::MAX_POWER_W
    ),
    limit!(
        fast_limit,
        "FastLimit",
        "瞬时功耗 · Fast",
        "W",
        5,
        ryzen_smu::MIN_POWER_W,
        ryzen_smu::MAX_POWER_W
    ),
    limit!(
        slow_limit,
        "SlowLimit",
        "持续功耗 · Slow",
        "W",
        5,
        ryzen_smu::MIN_POWER_W,
        ryzen_smu::MAX_POWER_W
    ),
    limit!(
        stapm_time,
        "StapmTime",
        "STAPM 时间窗口",
        "s",
        10,
        ryzen_smu::MIN_TIME_S,
        ryzen_smu::MAX_TIME_S
    ),
    limit!(
        ppt_limit_rsmu,
        "PptLimitRsmu",
        "PPT 限制 · RSMU",
        "W",
        5,
        ryzen_smu::MIN_POWER_W,
        ryzen_smu::MAX_POWER_W
    ),
    limit!(
        slow_time,
        "SlowTime",
        "Slow 时间窗口",
        "s",
        10,
        ryzen_smu::MIN_TIME_S,
        ryzen_smu::MAX_TIME_S
    ),
    limit!(
        vrm_current_mp1,
        "VrmCurrentMp1",
        "持续电流 · VRM MP1",
        "mA",
        1000,
        ryzen_smu::MIN_CURRENT_MA,
        ryzen_smu::MAX_CURRENT_MA
    ),
    limit!(
        edc_limit_mp1,
        "EdcLimitMp1",
        "峰值电流 · EDC MP1",
        "mA",
        1000,
        ryzen_smu::MIN_CURRENT_MA,
        ryzen_smu::MAX_CURRENT_MA
    ),
    limit!(
        temp_limit_mp1,
        "TempLimitMp1",
        "温度上限 · MP1",
        "°C",
        1,
        ryzen_smu::MIN_TEMP_C,
        ryzen_smu::MAX_TEMP_C
    ),
    limit!(
        vrm_current_rsmu,
        "VrmCurrentRsmu",
        "持续电流 · VRM RSMU",
        "mA",
        1000,
        ryzen_smu::MIN_CURRENT_MA,
        ryzen_smu::MAX_CURRENT_MA
    ),
    limit!(
        edc_limit_rsmu,
        "EdcLimitRsmu",
        "峰值电流 · EDC RSMU",
        "mA",
        1000,
        ryzen_smu::MIN_CURRENT_MA,
        ryzen_smu::MAX_CURRENT_MA
    ),
    limit!(
        temp_limit_rsmu,
        "TempLimitRsmu",
        "温度上限 · RSMU",
        "°C",
        1,
        ryzen_smu::MIN_TEMP_C,
        ryzen_smu::MAX_TEMP_C
    ),
    limit!(
        pbo_scalar,
        "PboScalar",
        "PBO 倍率",
        "×",
        1,
        ryzen_smu::MIN_PBO_SCALAR,
        ryzen_smu::MAX_PBO_SCALAR
    ),
    limit!(
        oc_clk,
        "OcClk",
        "核心频率偏移",
        "MHz",
        25,
        ryzen_smu::MIN_OC_CLK_MHZ,
        ryzen_smu::MAX_OC_CLK_MHZ
    ),
    limit!(
        oc_volt,
        "OcVolt",
        "核心电压",
        "mV",
        5,
        ryzen_smu::MIN_OC_VOLT_MV,
        ryzen_smu::MAX_OC_VOLT_MV,
        ryzen_smu::DEFAULT_START_OC_VOLT_MV
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_editor_keeps_similar_channels_and_core_offsets_independent() {
        let mut smu = SmuConfig {
            vrm_current_mp1: 120000,
            vrm_current_rsmu: 110000,
            curve_optimizer_per_core: vec![-5, 0],
            ..Default::default()
        };
        let current = &LIMITS[9];
        current.adjust(&mut smu, current.step);
        assert_eq!(smu.vrm_current_rsmu, 111000);
        assert_eq!(smu.vrm_current_mp1, 120000);
        assert_eq!(smu.curve_optimizer_per_core, [-5, 0]);
    }

    #[test]
    fn limits_keep_zero_defaults_and_jump_to_safe_floors() {
        let mut smu = SmuConfig::default();
        for item in &LIMITS {
            item.adjust(&mut smu, -item.step);
        }
        assert_eq!(smu.oc_clk, -25);
        assert_eq!(smu.stapm_limit, 0);
        assert_eq!(smu.oc_volt, 0);
        assert_eq!(smu.temp_limit_mp1, 0);
        assert_eq!(smu.vrm_current_mp1, 0);

        let power = &LIMITS[0];
        power.adjust(&mut smu, power.step);
        assert_eq!(smu.stapm_limit, ryzen_smu::MIN_POWER_W);
        power.adjust(&mut smu, -power.step);
        assert_eq!(smu.stapm_limit, 0);

        let volt = &LIMITS[14];
        volt.adjust(&mut smu, volt.step);
        assert_eq!(smu.oc_volt, ryzen_smu::DEFAULT_START_OC_VOLT_MV);
        smu.oc_volt = ryzen_smu::MIN_OC_VOLT_MV;
        volt.adjust(&mut smu, -volt.step);
        assert_eq!(smu.oc_volt, 0);

        let temp = &LIMITS[8];
        temp.adjust(&mut smu, 1);
        assert_eq!(smu.temp_limit_mp1, ryzen_smu::MIN_TEMP_C);
        temp.adjust(&mut smu, -1);
        assert_eq!(smu.temp_limit_mp1, 0);
        smu.temp_limit_mp1 = ryzen_smu::MAX_TEMP_C;
        temp.adjust(&mut smu, 1);
        assert_eq!(smu.temp_limit_mp1, ryzen_smu::MAX_TEMP_C);

        assert!(ryzen_smu::validate_power_and_oc_parameters(
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        )
        .is_ok());
        assert!(ryzen_smu::validate_power_and_oc_parameters(
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5
        )
        .is_err());
        assert!(ryzen_smu::validate_power_and_oc_parameters(
            5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        )
        .is_err());
        assert!(ryzen_smu::validate_power_and_oc_parameters(
            0, 0, 0, 0, 0, 0, 1000, 0, 0, 0, 0, 0, 0, 0, 0
        )
        .is_err());
        assert!(ryzen_smu::validate_power_and_oc_parameters(
            60, 0, 0, 0, 0, 0, 0, 0, 0, 0, 95, 0, 0, 0, 1050
        )
        .is_ok());
        let mut smu = SmuConfig::default();
        assert!(!smu.is_boot_item("StapmLimit"));
        assert!(smu.toggle_boot_item("StapmLimit"));
        assert!(smu.is_boot_item("StapmLimit"));
        assert!(!smu.toggle_boot_item("StapmLimit"));
        assert!(!smu.is_boot_item("StapmLimit"));
    }
}

impl ControlForgeApp {
    pub(super) fn limit_editor(&self, available: f32, cx: &mut Context<Self>) -> Div {
        let item = &LIMITS[self.selected_limit];
        let value = (item.read)(&self.config.smu);
        let boot_enabled = self.config.smu.is_boot_item(item.key);
        let hint = if item.min > 0 {
            format!(
                "保持默认不写入固件 · 安全范围 {}–{} {}",
                item.min, item.max, item.unit
            )
        } else {
            format!(
                "保持默认不写入固件 · 范围 {}–{} {}",
                item.min, item.max, item.unit
            )
        };
        let step = |delta: i32, cx: &mut Context<Self>| {
            self.step_button(
                &format!("limit-{}-{delta}", self.selected_limit),
                if delta < 0 { "−" } else { "+" },
                move |this, cx| {
                    item.adjust(&mut this.config.smu, delta);
                    if let Err(error) = this.config.save() {
                        this.notice = Some(format!("保存参数失败：{error}"));
                    }
                    cx.notify();
                },
                cx,
            )
        };
        let controls = div()
            .flex()
            .gap_2()
            .items_center()
            .child(step(-item.step, cx))
            .child(
                div()
                    .w_24()
                    .text_center()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if value == 0 {
                        "保持默认".to_owned()
                    } else {
                        format!("{value} {}", item.unit)
                    }),
            )
            .child(step(item.step, cx))
            .when(value != 0, |d| {
                d.child(self.step_button(
                    &format!("limit-reset-{}", self.selected_limit),
                    "设为默认",
                    move |this, cx| {
                        *(item.edit)(&mut this.config.smu) = 0;
                        if let Err(error) = this.config.save() {
                            this.notice = Some(format!("保存参数失败：{error}"));
                        }
                        cx.notify();
                    },
                    cx,
                ))
            });
        self.panel()
            .py_2()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_2()
            .flex_wrap()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(self.heading(item.label))
                    .when(available >= 630., |d| d.child(self.caption(hint))),
            )
            .child(controls)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id(format!("limit-boot-{}", self.selected_limit))
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_3()
                            .py_1()
                            .rounded(px(9.))
                            .border_1()
                            .border_color(if boot_enabled {
                                self.accent_color()
                            } else {
                                self.border_color()
                            })
                            .bg(if boot_enabled {
                                self.tinted()
                            } else {
                                self.sidebar_color()
                            })
                            .cursor_pointer()
                            .child(self.caption("开机"))
                            .child(self.switch(boot_enabled))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let enabled = this.config.smu.toggle_boot_item(item.key);
                                this.notice = Some(match this.config.save() {
                                    Ok(()) => format!(
                                        "{}：已{}开机自动应用",
                                        item.label,
                                        if enabled { "开启" } else { "关闭" }
                                    ),
                                    Err(error) => format!("保存参数失败：{error}"),
                                });
                                cx.notify();
                            })),
                    )
                    .child(self.primary_button(
                        "smu-settings-apply",
                        "应用已设置项目",
                        Self::apply_smu_settings,
                        cx,
                    )),
            )
    }

    pub(super) fn smu_limits(&self, available: f32, cx: &mut Context<Self>) -> Div {
        let cols = if available >= 786. {
            3
        } else if available >= 540. {
            2
        } else {
            1
        };
        let groups = [
            (Icon::Bolt, "功耗与时间", 0..6),
            (Icon::Pulse, "电流与温度", 6..12),
            (Icon::Rocket, "频率与超频", 12..LIMITS.len()),
        ];
        let mut page = self.section_stack();
        for (kind, title, range) in groups {
            let cards = range.map(|index| {
                let item = &LIMITS[index];
                let value = (item.read)(&self.config.smu);
                let selected = index == self.selected_limit;
                let boot_enabled = self.config.smu.is_boot_item(item.key);
                let inline_step = |delta: i32, cx: &mut Context<Self>| {
                    div()
                        .id(format!("limit-inline-{index}-{delta}"))
                        .w(px(24.))
                        .h(px(24.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(self.border_color())
                        .bg(self.panel_color())
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|d| d.bg(self.accent_color()).text_color(self.on_accent()))
                        .child(if delta < 0 { "−" } else { "+" })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            item.adjust(&mut this.config.smu, delta);
                            if let Err(error) = this.config.save() {
                                this.notice = Some(format!("保存参数失败：{error}"));
                            }
                            cx.notify();
                        }))
                };
                self.cell()
                    .id(("limit", index))
                    .px_2()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .cursor_pointer()
                    .hover(|d| d.bg(self.tinted()))
                    .when(selected, |d| {
                        d.bg(self.tinted()).border_color(self.accent_color())
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .min_w_0()
                            .child(self.caption(item.label))
                            .when(boot_enabled, |d| {
                                d.child(
                                    div()
                                        .flex_shrink_0()
                                        .px_1()
                                        .rounded(px(4.))
                                        .bg(self.tinted())
                                        .border_1()
                                        .border_color(self.accent_color())
                                        .text_size(px(10.))
                                        .text_color(self.accent_color())
                                        .child("开机"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .flex_shrink_0()
                            .when(selected, |d| d.child(inline_step(-item.step, cx)))
                            .child(
                                div()
                                    .min_w(px(52.))
                                    .text_right()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .when(value == 0, |d| d.text_color(self.muted_text_color()))
                                    .child(if value == 0 {
                                        "默认".to_owned()
                                    } else {
                                        format!("{value} {}", item.unit)
                                    }),
                            )
                            .when(selected, |d| d.child(inline_step(item.step, cx))),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_limit = index;
                        cx.notify();
                    }))
            });
            page = page.child(
                self.panel()
                    .gap_2()
                    .child(self.section_label(kind, title))
                    .child(div().grid().grid_cols(cols).gap_2().children(cards)),
            );
        }
        page.child(self.caption(
            "「默认」项目不会写入固件；电压/功耗/电流设有安全下限防止误操作死机。应用需要 PawnIO 驱动，不包含全核和分核心偏移。",
        ))
    }
}
