mod backdrop;
mod brand;
mod limits;
mod logo_vector;
mod native_dialogs;
mod osd;
mod sections;
mod theme;
mod ui;
use osd::{OsdInteraction, OsdOverlay};
use crate::config::{
    AppConfig, BackdropMaterial, BackgroundTint, CpuConfig, CpuProfile, FanPoint, PerformanceMode,
};
use crate::modules::system_info::{
    query_overview, SystemOverview, TelemetrySampler, TelemetrySnapshot,
};
pub(crate) use brand::ensure_brand_assets;
use gpui::{
    canvas, div, img, point, prelude::*, px, rgb, AppContext, Bounds, Context, FocusHandle,
    FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ObjectFit, PathBuilder, Render, ScrollHandle, SharedString, Size,
    Subscription, Window, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions,
};
use sections::Section;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use ui::{icon, ui_font, Icon};

pub(crate) const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO_RELEASES_API: &str =
    "https://api.github.com/repos/BlueDragonNightSAMA/JiaolongControl-Forge/releases/latest";
const REPO_RELEASES_URL: &str =
    "https://github.com/BlueDragonNightSAMA/JiaolongControl-Forge/releases";
const AUTHOR_GITHUB_URL: &str = "https://github.com/BlueDragonNightSAMA";
const AUTHOR_BILIBILI_URL: &str = "https://space.bilibili.com/168162766";
const COMMUNITY_QQ_GROUP_URL: &str = "https://qm.qq.com/q/4ase4LoAJi";
const PAWNIO_DOWNLOAD_URL: &str = "https://pawnio.eu/";
const UPSTREAM_AUTHOR_GITHUB_URL: &str = "https://github.com/GaoXanSheng";
// 电池阈值原作者（合并自上游 v0.2.3 的致谢卡片）。
const BATTERY_AUTHOR_GITHUB_URL: &str = "https://github.com/Zcodeoooo";
const BATTERY_AUTHOR_REPO_URL: &str =
    "https://github.com/Zcodeoooo/JiaoLong16Pro-Battery-threshold";
const BATTERY_AUTHOR_BILIBILI_URL: &str = "https://space.bilibili.com/129467893";

#[derive(Clone)]
struct SpecialNotification {
    badge: String,
    title: String,
    body: String,
    url: Option<String>,
    is_update: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Page {
    Dashboard,
    Cpu,
    Gpu,
    RyzenSmu,
    Fan,
    Battery,
    Keyboard,
    Osd,
    General,
    Settings,
    Appearance,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SmuInputTarget {
    Limit(usize),
    CurveAll,
    CurveCore(usize),
}

#[derive(Clone)]
struct SmuNumberEditor {
    target: SmuInputTarget,
    buffer: String,
    replace_on_type: bool,
    focus: FocusHandle,
}

#[derive(Clone)]
struct FanNodeEditor {
    index: usize,
    focus_rpm: bool,
    temp_input: String,
    rpm_input: String,
    min_temp: u8,
    max_temp: u8,
    focus: FocusHandle,
}

#[derive(Debug, Clone, Copy)]
enum LockKey {
    Caps,
    Num,
    Fn,
    Touchpad,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CpuField {
    LongPower,
    ShortPower,
    TemperatureLimit,
    MaxFrequency,
}

pub struct ControlForgeApp {
    page: Page,
    cpu_drag: Option<CpuField>,
    sections: sections::Selection,
    page_scrolls: HashMap<(Page, Option<Section>), ScrollHandle>,
    selected_limit: usize,
    selected_core: usize,
    selected_node: usize,
    chart_hover: Option<f32>,
    window_bounds_subscription: Option<Subscription>,
    /// 由 GPUI `Window::observe_window_visibility` 维护：最小化/隐藏时跳过
    /// 无意义的 UI 重绘通知并降低遥测轮询频率，内存状态与托盘快照照常更新。
    window_visible: bool,
    _visibility_subscription: Option<Subscription>,
    config: AppConfig,
    theme_packs: Vec<theme::ThemePack>,
    cpu_draft: CpuConfig,
    extreme_performance: bool,
    notice: Option<String>,
    last_notice: Option<String>,
    notification_toast: Option<String>,
    notification_toast_opacity: f32,
    notification_generation: u64,
    notification_history: VecDeque<(u64, String)>,
    unread_notifications: usize,
    special_notification: Option<SpecialNotification>,
    pawnio_installed: Option<bool>,
    update_checking: bool,
    update_status: String,
    latest_release_url: String,
    notification_center_open: bool,
    notification_scroll: ScrollHandle,
    native_dialog_open: bool,
    system_overview: Option<SystemOverview>,
    system_info_loading: bool,
    system_info_message: String,
    telemetry: Option<TelemetrySnapshot>,
    telemetry_loading: bool,
    telemetry_polling: bool,
    telemetry_history: VecDeque<(Option<f64>, Option<f64>)>,
    fan_history: VecDeque<(Option<f64>, Option<f64>)>,
    cpu_power_history: VecDeque<Option<f64>>,
    gpu_telemetry_history: VecDeque<[Option<f64>; 6]>,
    telemetry_history_at: Option<std::time::Instant>,
    telemetry_sampler: TelemetrySampler,
    telemetry_message: String,
    system_theme_light: bool,
    cpu_applying: bool,
    fan_control_pending: bool,
    hardware_action_pending: bool,
    lock_states: [Option<bool>; 4],
    lock_states_loading: bool,
    logo_light: Option<bool>,
    gpu_mode_selected: Option<u8>,
    selected_kb_color: Option<String>,
    selected_kb_brightness: Option<u8>,
    osd_volume: Option<(u8, bool)>,
    osd_polling: bool,
    osd_last_locks: Option<(bool, bool)>,
    osd_last_performance: Option<u8>,
    osd_last_extra_locks: Option<(Option<bool>, Option<bool>)>,
    media_session: Option<crate::modules::media_session::MediaSessionSnapshot>,
    media_session_message: String,
    media_session_polling: bool,
    media_session_loading: bool,
    last_media_key: Option<String>,
    keyboard_hook_listening: bool,
    keyboard_hook_last_lock: Option<(
        crate::modules::keyboard_hook::KeyboardEvent,
        std::time::Instant,
    )>,
    hotkey_listening: bool,
    hotkey_capture: Option<(crate::modules::hotkeys::HotkeyEvent, gpui::FocusHandle)>,
    /// 本次录制是否为「追加绑定」模式（同一功能可绑多个组合键）。
    hotkey_capture_append: bool,
    theme_menu_open: bool,
    /// 外观页「背景质感」「背景色调」下拉是否展开（互斥）。
    material_menu_open: bool,
    tint_menu_open: bool,
    /// 上次应用到窗口的（实际材质, 深色），用于在渲染时检测变化并即时切换。
    applied_backdrop: Option<(BackdropMaterial, bool)>,
    gpu_device_info: Option<String>,
    gpu_devices: Vec<String>,
    gpu_devices_loading: bool,
    gpu_clock_ranges: crate::modules::system_info::GpuClockRanges,
    gpu_curve_status: Option<crate::modules::nvapi::GpuCurveStatus>,
    gpu_curve_loading: bool,
    gpu_curve_message: String,
    fan_curve_gpu_selected: bool,
    fan_curve_dragging: Option<usize>,
    fan_node_editor: Option<FanNodeEditor>,
    smu_input: Option<SmuNumberEditor>,
    smu_core_count: usize,
    battery: Option<crate::modules::battery::BatteryStatus>,
    battery_low: u8,
    battery_high: u8,
    battery_allow_initial_discharge: bool,
    battery_message: String,
    battery_busy: bool,
    power_flag: Option<crate::modules::battery::PowerFlagStatus>,
    flag_message: String,
}

impl Drop for ControlForgeApp {
    fn drop(&mut self) {
        EXTREME_TRAY_TELEMETRY_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
        crate::modules::tray::remove_icon();
        let _ = crate::modules::fan_control::stop();
        let _ = crate::modules::keyboard_gradient::stop();
        crate::modules::keyboard_hook::stop();
        crate::modules::hotkeys::stop();
    }
}

/// 极致性能模式下托盘低频采样线程的启停标志。
static EXTREME_TRAY_TELEMETRY_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

impl ControlForgeApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>, mode_override: Option<bool>) -> Self {
        let mut config = AppConfig::load();
        config.startup.auto_start = crate::modules::autostart::is_enabled();
        // 已移除的内置壁纸预设迁移：保留用户当前配色，把旧预设壁纸转为显式背景图。
        const REMOVED_PRESETS: [(&str, &str); 4] = [
            ("minimal", "bg_minimal.jpg"),
            ("watermark", "bg_watermark.jpg"),
            ("crimson", "bg_watermark.jpg"),
            ("monochrome", "bg_minimal.jpg"),
        ];
        if let Some((_, bg_file)) = REMOVED_PRESETS
            .iter()
            .find(|(key, _)| *key == config.appearance.preset)
        {
            if config.appearance.background_image.is_none() {
                let path = brand::assets_dir().join(bg_file);
                if path.is_file() {
                    config.appearance.background_image = Some(path);
                }
            }
            config.appearance.preset = "custom".into();
        }
        // Win11 深色盘微调迁移：旧默认值 → 对齐 Argus 卡片观感的新盘。
        if config.appearance.preset == "win11"
            && config.appearance.background_color.eq_ignore_ascii_case("#202020")
            && config.appearance.panel_color.eq_ignore_ascii_case("#2B2B2B")
            && config.appearance.sidebar_color.eq_ignore_ascii_case("#1B1B1B")
        {
            config.appearance.background_color = "#1E1E1E".into();
            config.appearance.sidebar_color = "#1A1A1A".into();
            config.appearance.panel_color = "#2A2A2A".into();
        }
        crate::modules::tray::set_menu_options(&config.tray.menu_items);
        crate::modules::tray::set_icon_data_enabled(config.tray.show_icon_data);
        theme::ensure_theme_template();
        let theme_packs = theme::load_theme_packs();
        let extreme_performance =
            mode_override.unwrap_or(config.performance_mode == PerformanceMode::Extreme);
        let gpu_device_index = config.gpu.selected_device_index;
        if mode_override == Some(true) {
            config.performance_mode = PerformanceMode::Extreme;
        }

        let mut app = Self {
            page: Page::Dashboard,
            cpu_drag: None,
            sections: Default::default(),
            page_scrolls: Default::default(),
            selected_limit: 0,
            selected_core: 0,
            selected_node: 0,
            chart_hover: None,
            window_bounds_subscription: None,
            window_visible: window.is_visible(),
            _visibility_subscription: None,
            config,
            theme_packs,
            cpu_draft: CpuConfig::default(),
            extreme_performance,
            notice: None,
            last_notice: None,
            notification_toast: None,
            notification_toast_opacity: 1.0,
            notification_generation: 0,
            notification_history: load_notification_history(),
            unread_notifications: 0,
            special_notification: Some(SpecialNotification {
                badge: "置顶 · 更新".into(),
                title: format!("当前版本 v{APP_VERSION}"),
                body: "点击前往 GitHub 查看项目发布与更新日志。".into(),
                url: Some(REPO_RELEASES_URL.into()),
                is_update: false,
            }),
            pawnio_installed: None,
            update_checking: false,
            update_status: format!("当前版本 v{APP_VERSION} · 可手动检查 GitHub 最新版本"),
            latest_release_url: REPO_RELEASES_URL.into(),
            notification_center_open: false,
            notification_scroll: ScrollHandle::new(),
            native_dialog_open: false,
            system_overview: None,
            system_info_loading: false,
            system_info_message: "点击刷新，读取 CPU、GPU、Windows 和内存信息".into(),
            telemetry: None,
            telemetry_loading: false,
            telemetry_polling: false,
            telemetry_history: VecDeque::with_capacity(120),
            fan_history: VecDeque::with_capacity(120),
            cpu_power_history: VecDeque::with_capacity(120),
            gpu_telemetry_history: VecDeque::with_capacity(120),
            telemetry_history_at: None,
            telemetry_sampler: TelemetrySampler::new(gpu_device_index),
            telemetry_message: "正在启动实时硬件采样…".into(),
            system_theme_light: !extreme_performance
                && crate::modules::system_info::system_prefers_light_theme(),
            cpu_applying: false,
            fan_control_pending: false,
            hardware_action_pending: false,
            lock_states: [None; 4],
            lock_states_loading: false,
            logo_light: None,
            gpu_mode_selected: None,
            selected_kb_color: None,
            selected_kb_brightness: None,
            osd_volume: None,
            osd_polling: false,
            osd_last_locks: None,
            osd_last_performance: None,
            osd_last_extra_locks: None,
            media_session: None,
            media_session_message: "正在等待系统媒体会话…".into(),
            media_session_polling: false,
            media_session_loading: false,
            last_media_key: None,
            keyboard_hook_listening: false,
            keyboard_hook_last_lock: None,
            hotkey_listening: false,
            hotkey_capture: None,
            hotkey_capture_append: false,
            theme_menu_open: false,
            material_menu_open: false,
            tint_menu_open: false,
            applied_backdrop: None,
            gpu_device_info: None,
            gpu_devices: Vec::new(),
            gpu_devices_loading: false,
            gpu_clock_ranges: Default::default(),
            gpu_curve_status: None,
            gpu_curve_loading: false,
            gpu_curve_message: "点击读取显卡 V/F 曲线与当前偏移".into(),
            fan_curve_gpu_selected: false,
            fan_curve_dragging: None,
            fan_node_editor: None,
            smu_input: None,
            smu_core_count: crate::modules::ryzen_smu::detect_core_count(),
            battery: None,
            battery_low: 60,
            battery_high: 80,
            battery_allow_initial_discharge: false,
            battery_message: "尚未读取 EC 电池状态；点击「读取 EC 状态」仅执行只读事务。".into(),
            battery_busy: false,
            power_flag: None,
            flag_message: "bit 4 尚未读取；点击「读取当前值」查询 EC 0x83C1。".into(),
        };
        app.cpu_draft = app.config.cpu.clone();
        if app.config.smu.curve_optimizer_per_core.len() < app.smu_core_count {
            app.config
                .smu
                .curve_optimizer_per_core
                .resize(app.smu_core_count, 0);
        }
        #[cfg(feature = "visual-tests")]
        if std::env::args().any(|arg| arg == "--render-ui") {
            return app;
        }
        app.window_bounds_subscription =
            Some(cx.observe_window_bounds(window, |this, window, _cx| {
                let bounds = window.bounds();
                let width = bounds.size.width.as_f32().round() as u32;
                let height = bounds.size.height.as_f32().round() as u32;
                if width >= 640
                    && height >= 480
                    && (this.config.appearance.window_width != width
                        || this.config.appearance.window_height != height)
                {
                    this.config.appearance.window_width = width;
                    this.config.appearance.window_height = height;
                    let _ = this.config.save();
                }
            }));
        // Always apply configured startup options (CPU/GPU/SMU/auto fan curve),
        // including in extreme performance mode — that's its primary purpose.
        app.apply_startup_options(cx);
        std::thread::spawn(crate::modules::autostart::sync_if_enabled);
        if app.config.startup.keyboard_gradient {
            let _ = crate::modules::keyboard_gradient::start((138, 43, 226));
        }
        let boot_mode = std::env::args().any(|arg| arg.eq_ignore_ascii_case("--boot"));
        let start_in_tray = boot_mode && (app.config.startup.boot_minimized || extreme_performance);
        if !extreme_performance {
            app.start_telemetry_polling(cx);
            app.start_osd_polling(cx);
            app.start_media_session_polling(cx);
            app.start_keyboard_hook(cx);
            app.refresh_system_info(cx);
            if !start_in_tray {
                app.check_app_update(false, cx);
            }
            app.check_pawnio_installed(cx);
        } else {
            app.telemetry_message = "极致性能模式：后台低占用运行，自动风扇控制保持开启".into();
            crate::modules::tray::update_snapshot(crate::modules::tray::TraySnapshot {
                extreme: true,
                ..Default::default()
            });
            app.start_extreme_tray_telemetry();
        }
        let weak = cx.weak_entity();
        app._visibility_subscription = Some(window.observe_window_visibility(
            move |visibility, _, cx| {
                let visible = visibility.is_visible();
                let _ = weak.update(cx, |this, _| this.window_visible = visible);
            },
        ));
        app.start_tray_command_poll(cx);
        // 全局功能快捷键：独立消息窗口线程，空闲时阻塞在 GetMessageW，零轮询开销。
        app.start_hotkey_listener(cx);
        {
            let bindings = app.hotkey_bindings_raw();
            std::thread::spawn(move || {
                for label in crate::modules::hotkeys::apply_bindings(&bindings) {
                    crate::modules::diag::log_line(
                        "hotkeys",
                        &format!("热键注册失败（可能与其他程序冲突）：{label}"),
                    );
                }
            });
        }
        app
    }

    /// 极致性能模式下保留托盘所需的低频采样（每 2 秒一次，仅温度/功耗/风扇/模式）。
    /// 托盘数据显示关闭或退出极致模式时，采样线程会真正退出，不留下常驻轮询。
    fn start_extreme_tray_telemetry(&self) {
        use std::sync::atomic::Ordering;
        static THREAD_RUNNING: std::sync::Mutex<bool> = std::sync::Mutex::new(false);
        let wants_samples = self.config.tray.show_icon_data
            && crate::modules::tray::icon_data_enabled();
        EXTREME_TRAY_TELEMETRY_ACTIVE.store(wants_samples, Ordering::SeqCst);
        if !wants_samples {
            return;
        }
        {
            let Ok(mut running) = THREAD_RUNNING.lock() else {
                return;
            };
            if *running {
                return;
            }
            *running = true;
        }
        let gpu_index = self.config.gpu.selected_device_index;
        let _ = std::thread::Builder::new()
            .name("jiaolong-tray-telemetry".into())
            .spawn(move || {
                crate::modules::diag::log_line("tray", "极致性能模式托盘采样线程启动");
                let mut sampler =
                    crate::modules::system_info::TrayTelemetrySampler::new(gpu_index);
                loop {
                    while EXTREME_TRAY_TELEMETRY_ACTIVE.load(Ordering::SeqCst)
                        && crate::modules::tray::icon_data_enabled()
                    {
                        let snapshot = sampler.sample();
                        crate::modules::tray::update_snapshot(tray_snapshot_from(
                            Some(&snapshot),
                            true,
                        ));
                        // 2 秒一次低频采样；关闭极致模式或托盘数据显示时尽快让出。
                        for _ in 0..20 {
                            if !EXTREME_TRAY_TELEMETRY_ACTIVE.load(Ordering::SeqCst)
                                || !crate::modules::tray::icon_data_enabled()
                            {
                                break;
                            }
                            std::thread::sleep(std::time::Duration::from_millis(100));
                        }
                    }
                    // 在锁内确认是否需要退出，避免与新的启动请求发生竞态。
                    let Ok(mut running) = THREAD_RUNNING.lock() else {
                        break;
                    };
                    if EXTREME_TRAY_TELEMETRY_ACTIVE.load(Ordering::SeqCst)
                        && crate::modules::tray::icon_data_enabled()
                    {
                        continue;
                    }
                    *running = false;
                    EXTREME_TRAY_TELEMETRY_ACTIVE.store(false, Ordering::SeqCst);
                    break;
                }
                crate::modules::diag::log_line("tray", "极致性能模式托盘采样线程已退出");
            });
    }

    /// 应用「托盘图标数据显示」开关：同步托盘状态、按需启停极致模式采样线程。
    fn apply_tray_icon_data_setting(&mut self) {
        crate::modules::tray::set_icon_data_enabled(self.config.tray.show_icon_data);
        if !self.config.tray.show_icon_data {
            EXTREME_TRAY_TELEMETRY_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
        } else if self.extreme_performance {
            self.start_extreme_tray_telemetry();
        } else if let Some(telemetry) = self.telemetry.as_ref() {
            crate::modules::tray::update_snapshot(tray_snapshot_from(
                Some(telemetry),
                self.extreme_performance,
            ));
        }
    }

    /// 低频检查托盘“极致性能模式”开关请求（约 700ms 一次，仅读取一个原子变量）。
    /// 在极致性能模式下也保持运行，确保能从托盘关闭该模式并恢复遥测。
    fn start_tray_command_poll(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(700))
                .await;
            let pending_extreme = crate::modules::tray::take_extreme_toggle_request();
            let pending_restore = crate::modules::tray::take_window_restore_request();
            if pending_extreme.is_none() && !pending_restore {
                continue;
            }
            let _ = this.update(cx, |this, cx| {
                if let Some(target) = pending_extreme {
                    if this.extreme_performance != target {
                        this.toggle_extreme_performance(cx);
                    }
                }
                if pending_restore
                    && this.extreme_performance
                    && this.config.tray.disable_extreme_on_show
                {
                    crate::modules::diag::log_line(
                        "tray",
                        "从托盘恢复控制台窗口，按设置自动关闭极致性能模式",
                    );
                    this.toggle_extreme_performance(cx);
                    this.notice = Some("已打开控制台并自动关闭极致性能模式".into());
                }
            });
        })
        .detach();
    }

    /// 从配置提取当前热键绑定（跳过未绑定的条目）。
    fn hotkey_bindings_raw(
        &self,
    ) -> Vec<(u8, u16, crate::modules::hotkeys::HotkeyEvent)> {
        self.config
            .hotkeys
            .iter()
            .filter(|binding| binding.key != 0)
            .filter_map(|binding| {
                crate::modules::hotkeys::HotkeyEvent::parse(&binding.action)
                    .map(|event| (binding.modifiers, binding.key, event))
            })
            .collect()
    }

    /// 某个功能的全部绑定展示文本；未绑定时为空。
    fn hotkey_binding_chips(
        &self,
        event: crate::modules::hotkeys::HotkeyEvent,
    ) -> Vec<(String, u8, u16)> {
        let id = event.id();
        self.config
            .hotkeys
            .iter()
            .filter(|binding| binding.action == id && binding.key != 0)
            .map(|binding| {
                (
                    crate::modules::hotkeys::binding_display(binding.modifiers, binding.key),
                    binding.modifiers,
                    binding.key,
                )
            })
            .collect()
    }

    /// 全局热键事件流：事件驱动，无热键按下时零开销。
    fn start_hotkey_listener(&mut self, cx: &mut Context<Self>) {
        if self.hotkey_listening {
            return;
        }
        self.hotkey_listening = true;
        let mut events = crate::modules::hotkeys::start();
        cx.spawn(async move |this, cx| {
            use futures::StreamExt;

            while let Some(event) = events.next().await {
                let _ = this.update(cx, |this, cx| this.handle_hotkey_event(event, cx));
            }
        })
        .detach();
    }

    fn handle_hotkey_event(
        &mut self,
        event: crate::modules::hotkeys::HotkeyEvent,
        cx: &mut Context<Self>,
    ) {
        use crate::modules::hotkeys::HotkeyEvent;

        match event {
            HotkeyEvent::ToggleExtreme => self.toggle_extreme_performance(cx),
            HotkeyEvent::CyclePerformanceMode => {
                let mode = self
                    .telemetry
                    .as_ref()
                    .and_then(|snapshot| snapshot.performance_mode)
                    .unwrap_or(0);
                let next = match mode {
                    0..=1 => mode + 1,
                    2 => 0,
                    _ => 1,
                };
                self.set_performance_mode(next, cx);
            }
            HotkeyEvent::KeyboardBrightnessUp => {
                let level = self
                    .selected_kb_brightness
                    .unwrap_or(1)
                    .saturating_add(1)
                    .min(3);
                self.apply_keyboard_brightness(level, cx);
            }
            HotkeyEvent::KeyboardBrightnessDown => {
                let level = self.selected_kb_brightness.unwrap_or(1).saturating_sub(1);
                self.apply_keyboard_brightness(level, cx);
            }
            HotkeyEvent::ToggleMainWindow => {
                if self.window_visible {
                    crate::modules::tray::hide_main_window();
                    self.notice = Some("已隐藏到托盘，可用快捷键或托盘图标恢复".into());
                } else {
                    crate::modules::tray::restore_main_window();
                    self.notice = Some("已从托盘恢复主窗口".into());
                }
                cx.notify();
            }
            HotkeyEvent::ToggleMute => {
                let (sender, receiver) = futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let result = crate::modules::audio::get_volume().and_then(|state| {
                        crate::modules::audio::set_mute(!state.muted).map(|_| state.muted)
                    });
                    let _ = sender.send(result);
                });
                cx.spawn(async move |this, cx| {
                    let result = receiver
                        .await
                        .unwrap_or_else(|_| Err("静音任务中断".into()));
                    let _ = this.update(cx, |this, cx| {
                        this.notice = Some(match result {
                            Ok(was_muted) => {
                                if was_muted {
                                    "已取消静音".into()
                                } else {
                                    "已静音".into()
                                }
                            }
                            Err(error) => error,
                        });
                        cx.notify();
                    });
                })
                .detach();
            }
        }
    }

    /// 应用键盘背光档位：键盘页按钮与全局快捷键共用同一路径（含 OSD 反馈）。
    fn apply_keyboard_brightness(&mut self, level: u8, cx: &mut Context<Self>) {
        self.selected_kb_brightness = Some(level);
        if self.config.osd.enabled && self.config.osd.show_keyboard_backlight {
            self.show_osd_keyboard(level, cx);
        }
        self.run_hardware_action(
            "调整键盘灯亮度",
            move || crate::modules::oem::set_keyboard_brightness(level),
            cx,
        );
    }

    fn begin_hotkey_capture(
        &mut self,
        event: crate::modules::hotkeys::HotkeyEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let append = self
            .config
            .hotkeys
            .iter()
            .any(|binding| binding.action == event.id() && binding.key != 0);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.hotkey_capture = Some((event, focus));
        self.hotkey_capture_append = append;
        self.notice = Some(if append {
            "请按下新的组合键（将为该功能追加绑定，需包含 Ctrl/Alt/Win），Esc 取消".into()
        } else {
            "请按下新的组合键（需包含 Ctrl/Alt/Win），Esc 取消".into()
        });
        cx.notify();
    }

    /// 录制模式下的按键拦截：返回 true 表示事件已消费。
    fn handle_hotkey_capture_key(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        use crate::modules::hotkeys::{
            binding_display, modifiers_usable, vk_from_key_name, MOD_ALT, MOD_CONTROL, MOD_SHIFT,
            MOD_WIN,
        };

        let Some((target, _)) = self.hotkey_capture.as_ref() else {
            return false;
        };
        let target = *target;
        let key_name = event.keystroke.key.as_str();
        if key_name == "escape" {
            self.hotkey_capture = None;
            self.notice = Some("已取消快捷键设置".into());
            cx.notify();
            return true;
        }
        // 纯修饰键按下：等待完整组合。
        if matches!(
            key_name,
            "" | "shift" | "control" | "alt" | "platform" | "super" | "function"
        ) {
            return true;
        }
        let modifiers = &event.keystroke.modifiers;
        let mut mods = 0u8;
        if modifiers.control {
            mods |= MOD_CONTROL;
        }
        if modifiers.alt {
            mods |= MOD_ALT;
        }
        if modifiers.shift {
            mods |= MOD_SHIFT;
        }
        if modifiers.platform {
            mods |= MOD_WIN;
        }
        let Some(vk) = vk_from_key_name(key_name) else {
            self.hotkey_capture = None;
            self.notice =
                Some("暂不支持该按键，请使用字母、数字、方向键或 F1-F12".into());
            cx.notify();
            return true;
        };
        if !modifiers_usable(mods) {
            self.notice =
                Some("组合键需至少包含 Ctrl、Alt 或 Win，避免影响正常输入；请重新按下".into());
            cx.notify();
            return true;
        }
        let action_id = target.id().to_owned();
        // 冲突检查：组合键已分配给其他功能时拒绝，避免静默抢占。
        if let Some(conflict) = self.config.hotkeys.iter().find(|binding| {
            binding.key == vk
                && binding.modifiers == mods
                && binding.action != action_id
        }) {
            let label = crate::modules::hotkeys::HotkeyEvent::parse(&conflict.action)
                .map(|e| e.label())
                .unwrap_or("其他功能");
            self.hotkey_capture = None;
            self.notice = Some(format!(
                "{} 已分配给「{}」，请先在对应行清除绑定或换一个组合键",
                binding_display(mods, vk),
                label
            ));
            cx.notify();
            return true;
        }
        let duplicate = self
            .config
            .hotkeys
            .iter()
            .any(|binding| binding.action == action_id && binding.modifiers == mods && binding.key == vk);
        if duplicate {
            self.hotkey_capture = None;
            self.notice = Some(format!("{} 已绑定此功能", binding_display(mods, vk)));
            cx.notify();
            return true;
        }
        if !self.hotkey_capture_append {
            self.config
                .hotkeys
                .retain(|binding| binding.action != action_id);
        }
        if self
            .config
            .hotkeys
            .iter()
            .filter(|binding| binding.key != 0)
            .count()
            >= crate::modules::hotkeys::MAX_BINDINGS
        {
            self.hotkey_capture = None;
            self.notice = Some(format!(
                "快捷键数量已达上限（{} 个），请先清除部分绑定再添加",
                crate::modules::hotkeys::MAX_BINDINGS
            ));
            cx.notify();
            return true;
        }
        self.config.hotkeys.push(crate::config::HotkeyBinding {
            action: action_id,
            modifiers: mods,
            key: vk,
        });
        self.hotkey_capture = None;
        let save_result = self.config.save();
        let bindings = self.hotkey_bindings_raw();
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(crate::modules::hotkeys::apply_bindings(&bindings));
        });
        cx.spawn(async move |this, cx| {
            let failures = receiver.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                let saved = match save_result {
                    Ok(()) => "快捷键已更新".to_owned(),
                    Err(error) => format!("快捷键已更新，但保存配置失败：{error}"),
                };
                this.notice = Some(if failures.is_empty() {
                    saved
                } else {
                    format!(
                        "{}；但 {} 与其他程序冲突，未生效",
                        saved,
                        failures.join("、")
                    )
                });
                cx.notify();
            });
        })
        .detach();
        self.notice = Some(format!("已记录 {}", binding_display(mods, vk)));
        cx.notify();
        true
    }

    /// 保存后重新注册热键（供清除绑定等入口使用）。
    fn apply_hotkey_bindings(&mut self, cx: &mut Context<Self>) {
        let bindings = self.hotkey_bindings_raw();
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(crate::modules::hotkeys::apply_bindings(&bindings));
        });
        cx.spawn(async move |this, cx| {
            let failures = receiver.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                this.notice = Some(if failures.is_empty() {
                    "快捷键设置已保存".into()
                } else {
                    format!("快捷键已保存；{} 与其他程序冲突，未生效", failures.join("、"))
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn check_pawnio_installed(&mut self, cx: &mut Context<Self>) {
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(crate::modules::ryzen_smu::is_pawnio_installed());
        });
        cx.spawn(async move |this, cx| {
            let Ok(installed) = receiver.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                let was_missing = this.pawnio_installed == Some(false);
                this.pawnio_installed = Some(installed);
                if !installed && !was_missing {
                    if !this.notification_center_open {
                        this.unread_notifications = this.unread_notifications.saturating_add(1);
                    }
                    this.notice = Some(
                        "未检测到 PawnIO 驱动：Ryzen SMU 与 Curve Optimizer 调节暂不可用，请点击通知中心重要提示下载安装"
                            .into(),
                    );
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn check_app_update(&mut self, manual: bool, cx: &mut Context<Self>) {
        if self.update_checking {
            return;
        }
        self.update_checking = true;
        if manual {
            self.update_status = "正在连接 GitHub 检查最新版本…".into();
            self.notice = Some("正在检查软件更新…".into());
        }
        cx.notify();
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let result = fetch_latest_app_release();
            let _ = sender.send(result);
        });
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("检查更新任务意外中断".into()));
            let _ = this.update(cx, |this, cx| {
                this.update_checking = false;
                match result {
                    Ok(Some(release)) => {
                        let is_newer = is_newer_version(APP_VERSION, &release.tag);
                        this.latest_release_url = release.url.clone();
                        if is_newer {
                            let summary = if release.summary.is_empty() {
                                "点击前往 GitHub 下载最新版本。".to_owned()
                            } else {
                                release.summary
                            };
                            this.special_notification = Some(SpecialNotification {
                                badge: "新版本".into(),
                                title: format!("发现新版本 {}", release.tag),
                                body: summary,
                                url: Some(release.url),
                                is_update: true,
                            });
                            this.update_status =
                                format!("发现新版本 {}（当前 v{APP_VERSION}）", release.tag);
                            if !this.notification_center_open {
                                this.unread_notifications =
                                    this.unread_notifications.saturating_add(1);
                            }
                            this.notice =
                                Some(format!("发现新版本 {}，已置顶显示在通知中心", release.tag));
                        } else {
                            this.special_notification = Some(SpecialNotification {
                                badge: "置顶 · 更新".into(),
                                title: format!("已是最新版本 v{APP_VERSION}"),
                                body: format!("GitHub 最新发布：{} · 点击查看发布页", release.tag),
                                url: Some(release.url),
                                is_update: false,
                            });
                            this.update_status = format!(
                                "当前已是最新版本 v{APP_VERSION}（GitHub 最新：{}）",
                                release.tag
                            );
                            if manual {
                                this.notice = Some(format!("当前已是最新版本 v{APP_VERSION}"));
                            }
                        }
                    }
                    Ok(None) => {
                        this.update_status =
                            format!("当前版本 v{APP_VERSION} · GitHub 暂无已发布的 Release");
                        if manual {
                            this.notice = Some("GitHub 暂无已发布的 Release 版本".into());
                        }
                    }
                    Err(error) => {
                        this.update_status = format!("检查更新失败：{error}");
                        if manual {
                            this.notice = Some(format!("检查更新失败：{error}"));
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_startup_options(&mut self, cx: &mut Context<Self>) {
        let startup = self.config.startup.clone();
        let cpu_profile = self.active_cpu_profile().clone();
        let fan_config = self.config.fan.clone();
        let smu_config = self.config.smu.clone();
        let smu_all = smu_config.curve_optimizer_all;
        let smu_per_core = smu_config.curve_optimizer_per_core.clone();
        let gpu_core = self.config.gpu.core_clock_mhz;
        let gpu_memory = self.config.gpu.memory_clock_mhz;
        let gpu_index = self.config.gpu.selected_device_index;
        let gpu_core_offset = self.config.gpu.core_clock_offset_mhz;
        let gpu_memory_offset = self.config.gpu.memory_clock_offset_mhz;
        if !(startup.advanced_fan
            || startup.advanced_cpu
            || startup.advanced_gpu
            || startup.smu_curve_all
            || startup.smu_curve_per_core
            || !smu_config.boot_apply_items.is_empty())
        {
            return;
        }
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let mut failures = Vec::new();
                    if startup.advanced_fan {
                        if let Err(error) = crate::modules::fan_control::start(fan_config) {
                            failures.push(format!("风扇: {error}"));
                        }
                    }
                    if startup.advanced_cpu {
                        for (label, result) in [
                            (
                                "CPU 长期功耗",
                                crate::modules::oem::set_cpu_power(2, cpu_profile.long_power_watts),
                            ),
                            (
                                "CPU 短期功耗",
                                crate::modules::oem::set_cpu_power(
                                    3,
                                    cpu_profile.short_power_watts,
                                ),
                            ),
                            (
                                "CPU 温度墙",
                                crate::modules::oem::set_cpu_power(
                                    4,
                                    cpu_profile.temperature_limit_c,
                                ),
                            ),
                            (
                                "CPU 最高频率",
                                crate::modules::oem::set_cpu_max_frequency(
                                    cpu_profile.max_frequency_mhz,
                                ),
                            ),
                            (
                                "CPU 睿频",
                                crate::modules::oem::set_turbo(cpu_profile.turbo_enabled),
                            ),
                        ] {
                            if let Err(error) = result {
                                failures.push(format!("{label}: {error}"));
                            }
                        }
                    }
                    if startup.advanced_gpu {
                        if startup.gpu_use_advanced_offsets {
                            if gpu_core_offset != 0 || gpu_memory_offset != 0 {
                                if let Err(error) = crate::modules::nvapi::apply_gpu_offsets(
                                    gpu_index,
                                    gpu_core_offset,
                                    gpu_memory_offset,
                                ) {
                                    failures.push(format!("GPU 高级偏移: {error}"));
                                }
                            }
                        } else {
                            if gpu_core > 0 {
                                if let Err(error) = crate::modules::nvidia_control::lock_gpu_clock(
                                    gpu_index, gpu_core, None,
                                ) {
                                    failures.push(format!("GPU 核心频率: {error}"));
                                }
                            }
                            if gpu_memory > 0 {
                                if let Err(error) =
                                    crate::modules::nvidia_control::lock_memory_clock(
                                        gpu_index, gpu_memory, None,
                                    )
                                {
                                    failures.push(format!("GPU 显存频率: {error}"));
                                }
                            }
                        }
                    }
                    if startup.smu_curve_all {
                        if let Err(error) =
                            crate::modules::ryzen_smu::set_curve_optimizer_all(smu_all)
                        {
                            failures.push(format!("SMU 全核: {error}"));
                        }
                    }
                    if startup.smu_curve_per_core {
                        for (core, value) in smu_per_core.into_iter().enumerate() {
                            if let Err(error) =
                                crate::modules::ryzen_smu::set_curve_optimizer_per_core(
                                    core as u32,
                                    value,
                                )
                            {
                                failures.push(format!("SMU 核心 {core}: {error}"));
                            }
                        }
                    }
                    if !smu_config.boot_apply_items.is_empty() {
                        let pick = |key: &str, value: i32| {
                            if smu_config.is_boot_item(key) {
                                value
                            } else {
                                0
                            }
                        };
                        let params = [
                            pick("StapmLimit", smu_config.stapm_limit),
                            pick("StapmTime", smu_config.stapm_time),
                            pick("FastLimit", smu_config.fast_limit),
                            pick("SlowLimit", smu_config.slow_limit),
                            pick("SlowTime", smu_config.slow_time),
                            pick("PptLimitRsmu", smu_config.ppt_limit_rsmu),
                            pick("VrmCurrentMp1", smu_config.vrm_current_mp1),
                            pick("VrmCurrentRsmu", smu_config.vrm_current_rsmu),
                            pick("EdcLimitMp1", smu_config.edc_limit_mp1),
                            pick("EdcLimitRsmu", smu_config.edc_limit_rsmu),
                            pick("TempLimitMp1", smu_config.temp_limit_mp1),
                            pick("TempLimitRsmu", smu_config.temp_limit_rsmu),
                            pick("PboScalar", smu_config.pbo_scalar),
                            pick("OcClk", smu_config.oc_clk),
                            pick("OcVolt", smu_config.oc_volt),
                        ];
                        if params.iter().any(|value| *value != 0) {
                            if let Err(error) =
                                crate::modules::ryzen_smu::set_power_and_oc_parameters(
                                    params[0], params[1], params[2], params[3], params[4],
                                    params[5], params[6], params[7], params[8], params[9],
                                    params[10], params[11], params[12], params[13], params[14],
                                )
                            {
                                failures.push(format!("SMU 参数: {error}"));
                            }
                        }
                    }
                    failures
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if !result.is_empty() {
                    this.notice = Some(format!("启动设置部分失败：{}", result.join("；")));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn select_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.notification_center_open = false;
        self.cpu_drag = None;
        self.chart_hover = None;
        if page == Page::Gpu && self.gpu_devices.is_empty() && !self.gpu_devices_loading {
            self.refresh_gpu_device_info(cx);
        }
        if page == Page::General {
            self.refresh_lock_states(cx);
        }
        if page == Page::Osd {
            self.refresh_osd_volume(cx);
        }
        if matches!(
            page,
            Page::Dashboard | Page::Cpu | Page::Gpu | Page::RyzenSmu | Page::Fan
        ) {
            self.start_telemetry_polling(cx);
        } else {
            self.telemetry_sampler.stop();
        }
        cx.notify();
    }

    fn refresh_osd_volume(&mut self, cx: &mut Context<Self>) {
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(crate::modules::audio::get_volume());
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(volume)) = receiver.await {
                let _ = this.update(cx, |this, cx| {
                    this.osd_volume = Some((volume.volume_percent, volume.muted));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn start_osd_polling(&mut self, cx: &mut Context<Self>) {
        if self.osd_polling {
            return;
        }
        self.osd_polling = true;
        cx.spawn(async move |this, cx| {
            let mut reader = crate::modules::oem::OsdReader::default();
            loop {
                let Ok(delay) = this.update(cx, |this, _| {
                    this.config.osd.poll_interval_ms.clamp(500, 5000)
                }) else {
                    break;
                };
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(delay.into()))
                    .await;
                let Ok((active, enabled)) = this.update(cx, |this, _| {
                    if this.extreme_performance {
                        this.osd_polling = false;
                    }
                    (this.osd_polling, this.config.osd.enabled)
                }) else {
                    break;
                };
                if !active {
                    break;
                }
                if !enabled {
                    reader = Default::default();
                    continue;
                }
                let (next_reader, status) = cx
                    .background_executor()
                    .spawn(async move {
                        let status = reader.read();
                        (reader, status)
                    })
                    .await;
                reader = next_reader;
                if this
                    .update(cx, |this, cx| {
                        if this.extreme_performance || !this.config.osd.enabled {
                            return;
                        }
                        let mut changed = false;
                        if let Some(state) = status {
                            if let Some(mode) = state.mode {
                                changed |= this.config.osd.show_performance_mode
                                    && this.osd_last_performance.is_some_and(|v| v != mode);
                                this.osd_last_performance = Some(mode);
                            }
                            let (prev_fn, prev_pad) = this.osd_last_extra_locks.unwrap_or_default();
                            changed |= this.config.osd.show_fn_lock
                                && prev_fn.zip(state.fn_lock).is_some_and(|(a, b)| a != b);
                            changed |= this.config.osd.show_touchpad
                                && prev_pad.zip(state.touchpad).is_some_and(|(a, b)| a != b);
                            this.osd_last_extra_locks =
                                Some((state.fn_lock.or(prev_fn), state.touchpad.or(prev_pad)));
                        }
                        if changed {
                            this.show_osd_preview(cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn start_media_session_polling(&mut self, cx: &mut Context<Self>) {
        if self.media_session_polling {
            return;
        }
        self.media_session_polling = true;
        cx.spawn(async move |this, cx| {
            let mut watcher: Option<crate::modules::media_session::MediaSessionWatcher> = None;
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(500))
                    .await;
                let Ok((keep_alive, need_watcher)) = this.update(cx, |this, _| {
                    if this.extreme_performance {
                        this.media_session_polling = false;
                        this.media_session_loading = false;
                        return (false, false);
                    }
                    let needed = (this.config.osd.enabled && this.config.osd.show_media)
                        || this.page == Page::Osd;
                    (true, needed)
                }) else {
                    break;
                };
                if !keep_alive {
                    break;
                }
                if !need_watcher {
                    watcher = None;
                    continue;
                }
                if watcher.is_none() {
                    watcher = Some(crate::modules::media_session::MediaSessionWatcher::start());
                }
                let update = watcher.as_ref().and_then(|w| w.try_next());
                let Some(update) = update else {
                    continue;
                };
                let keep_running = this
                    .update(cx, |this, cx| {
                        if this.extreme_performance {
                            this.media_session_polling = false;
                            return false;
                        }
                        match update {
                            crate::modules::media_session::MediaUpdate::Session(Some(session)) => {
                                let key = format!(
                                    "{}|{}|{}",
                                    session.title, session.artist, session.source_app_id
                                );
                                let changed = this.last_media_key.as_ref() != Some(&key);
                                this.last_media_key = Some(key);
                                this.media_session_message = format!(
                                    "{} · {} · {}",
                                    session.title,
                                    if session.artist.is_empty() {
                                        "未知艺术家"
                                    } else {
                                        session.artist.as_str()
                                    },
                                    if session.playing {
                                        "正在播放"
                                    } else {
                                        "已暂停"
                                    }
                                );
                                this.media_session = Some(session.clone());
                                if changed
                                    && session.playing
                                    && this.config.osd.enabled
                                    && this.config.osd.show_media
                                {
                                    let artist = if session.artist.is_empty() {
                                        "正在播放".to_owned()
                                    } else {
                                        session.artist.clone()
                                    };
                                    this.show_osd_media(
                                        session.title.clone(),
                                        artist,
                                        session.playing,
                                        session.position_ms,
                                        session.duration_ms,
                                        Some(session.sampled_at),
                                        cx,
                                    );
                                }
                            }
                            crate::modules::media_session::MediaUpdate::Session(None) => {
                                this.media_session = None;
                                this.last_media_key = None;
                                this.media_session_message = "当前没有可显示的媒体会话".into();
                            }
                            crate::modules::media_session::MediaUpdate::Error(error) => {
                                this.media_session_message = error;
                            }
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep_running {
                    break;
                }
            }
        })
        .detach();
    }

    fn start_keyboard_hook(&mut self, cx: &mut Context<Self>) {
        let monitoring = !self.extreme_performance;
        crate::modules::keyboard_hook::set_monitoring(monitoring);
        crate::modules::keyboard_hook::set_volume_suppression(
            monitoring && self.config.osd.enabled && self.config.osd.suppress_native_volume_osd,
        );
        if self.keyboard_hook_listening {
            return;
        }
        self.keyboard_hook_listening = true;
        let mut events = crate::modules::keyboard_hook::start();
        cx.spawn(async move |this, cx| {
            use futures::StreamExt;

            while let Some(event) = events.next().await {
                let (monitoring, enabled, suppress_volume) = this
                    .update(cx, |this, _| {
                        (
                            !this.extreme_performance,
                            this.config.osd.enabled,
                            this.config.osd.suppress_native_volume_osd,
                        )
                    })
                    .unwrap_or((false, false, false));
                if !monitoring || !enabled {
                    continue;
                }

                match event {
                    crate::modules::keyboard_hook::KeyboardEvent::VolumeUp
                    | crate::modules::keyboard_hook::KeyboardEvent::VolumeDown
                    | crate::modules::keyboard_hook::KeyboardEvent::VolumeMute => {
                        if suppress_volume {
                            let _ = this.update(cx, |this, cx| match event {
                                crate::modules::keyboard_hook::KeyboardEvent::VolumeUp => {
                                    this.set_osd_volume(2, cx)
                                }
                                crate::modules::keyboard_hook::KeyboardEvent::VolumeDown => {
                                    this.set_osd_volume(-2, cx)
                                }
                                crate::modules::keyboard_hook::KeyboardEvent::VolumeMute => {
                                    this.toggle_osd_mute(cx)
                                }
                                _ => {}
                            });
                            continue;
                        }

                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(120))
                            .await;
                        let (sender, receiver) = futures::channel::oneshot::channel();
                        std::thread::spawn(move || {
                            let _ = sender.send(crate::modules::audio::get_volume());
                        });
                        if let Ok(Ok(volume)) = receiver.await {
                            let _ = this.update(cx, |this, cx| {
                                if this.extreme_performance
                                    || !this.config.osd.enabled
                                    || !this.config.osd.show_volume
                                {
                                    return;
                                }
                                this.osd_volume = Some((volume.volume_percent, volume.muted));
                                this.show_osd_volume(volume.volume_percent, volume.muted, cx);
                                cx.notify();
                            });
                        }
                    }
                    lock_event => {
                        let is_lock = matches!(
                            lock_event,
                            crate::modules::keyboard_hook::KeyboardEvent::CapsLock
                                | crate::modules::keyboard_hook::KeyboardEvent::NumLock
                                | crate::modules::keyboard_hook::KeyboardEvent::ScrollLock
                        );
                        if !is_lock {
                            continue;
                        }
                        let debounce = this
                            .update(cx, |this, _| {
                                let now = std::time::Instant::now();
                                if this.keyboard_hook_last_lock.is_some_and(
                                    |(last_event, last_at)| {
                                        last_event == lock_event
                                            && now.duration_since(last_at)
                                                < std::time::Duration::from_millis(300)
                                    },
                                ) {
                                    false
                                } else {
                                    this.keyboard_hook_last_lock = Some((lock_event, now));
                                    true
                                }
                            })
                            .unwrap_or(false);
                        if !debounce {
                            continue;
                        }
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(120))
                            .await;
                        let _ = this.update(cx, |this, cx| {
                            if this.extreme_performance
                                || !this.config.osd.enabled
                                || !this.config.osd.show_lock_keys
                            {
                                return;
                            }
                            let (title, index) = match lock_event {
                                crate::modules::keyboard_hook::KeyboardEvent::CapsLock => {
                                    ("大写锁定", Some(0))
                                }
                                crate::modules::keyboard_hook::KeyboardEvent::NumLock => {
                                    ("数字锁定", Some(1))
                                }
                                crate::modules::keyboard_hook::KeyboardEvent::ScrollLock => {
                                    ("滚动锁定", None)
                                }
                                _ => return,
                            };
                            let Some(is_on) =
                                crate::modules::keyboard_hook::current_lock_state(lock_event)
                            else {
                                return;
                            };
                            if let Some(index) = index {
                                this.lock_states[index] = Some(is_on);
                            }
                            let caps = crate::modules::keyboard_hook::current_lock_state(
                                crate::modules::keyboard_hook::KeyboardEvent::CapsLock,
                            );
                            let num = crate::modules::keyboard_hook::current_lock_state(
                                crate::modules::keyboard_hook::KeyboardEvent::NumLock,
                            );
                            if let (Some(caps), Some(num)) = (caps, num) {
                                this.osd_last_locks = Some((caps, num));
                            }
                            this.show_osd_message(
                                format!("{title} · {}", if is_on { "已开启" } else { "已关闭" }),
                                this.config.osd.duration_ms,
                                cx,
                            );
                            cx.notify();
                        });
                    }
                }
            }
        })
        .detach();
    }

    fn set_osd_volume(&mut self, delta: i32, cx: &mut Context<Self>) {
        let current = self.osd_volume.map(|value| value.0).unwrap_or(50);
        let target = (current as i32 + delta).clamp(0, 100) as u8;
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let result = crate::modules::audio::set_volume(target)
                .and_then(|_| crate::modules::audio::get_volume());
            let _ = sender.send(result);
        });
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("音量操作任务中断".into()));
            let _ = this.update(cx, |this, cx| {
                this.notice = Some(match result {
                    Ok(volume) => {
                        this.osd_volume = Some((volume.volume_percent, volume.muted));
                        let message = format!(
                            "系统音量：{}%{}",
                            volume.volume_percent,
                            if volume.muted { "（静音）" } else { "" }
                        );
                        if this.config.osd.enabled && this.config.osd.show_volume {
                            this.show_osd_volume(volume.volume_percent, volume.muted, cx);
                        }
                        message
                    }
                    Err(error) => error,
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn refresh_gpu_clock_ranges(&mut self, index: u32, cx: &mut Context<Self>) {
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(crate::modules::system_info::query_gpu_clock_ranges(index));
        });
        cx.spawn(async move |this, cx| {
            let Ok(ranges) = receiver.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if this.config.gpu.selected_device_index != index {
                    return;
                }
                this.gpu_clock_ranges = ranges;
                if ranges.detected {
                    let mut changed = false;
                    if this.config.gpu.core_clock_mhz > ranges.core_max_mhz {
                        this.config.gpu.core_clock_mhz = ranges.core_max_mhz;
                        changed = true;
                    }
                    if this.config.gpu.memory_clock_mhz > ranges.memory_max_mhz {
                        this.config.gpu.memory_clock_mhz = ranges.memory_max_mhz;
                        changed = true;
                    }
                    if changed {
                        let _ = this.config.save();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn refresh_gpu_device_info(&mut self, cx: &mut Context<Self>) {
        if self.gpu_devices_loading {
            return;
        }
        self.gpu_devices_loading = true;
        let selected = self.config.gpu.selected_device_index;
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let devices = crate::modules::nvidia_control::device_summaries();
            let gpu_mode = crate::modules::oem::get_oem_value(9)
                .ok()
                .filter(|v| *v <= 1);
            let driver_date = crate::modules::wmi::query_nvidia_driver_date()
                .ok()
                .flatten();
            let ranges = crate::modules::system_info::query_gpu_clock_ranges(selected);
            let _ = sender.send((devices, gpu_mode, driver_date, ranges));
        });
        cx.spawn(async move |this, cx| {
            let (result, gpu_mode, driver_date, ranges) = receiver.await.unwrap_or_else(|_| {
                (
                    Err("GPU 信息查询任务中断".into()),
                    None,
                    None,
                    Default::default(),
                )
            });
            let _ = this.update(cx, |this, cx| {
                this.gpu_devices_loading = false;
                if gpu_mode.is_some() {
                    this.gpu_mode_selected = gpu_mode;
                }
                this.notice = Some(match result {
                    Ok(devices) => {
                        let mut info = devices
                            .iter()
                            .enumerate()
                            .map(|(index, device)| format!("GPU {index}: {device}"))
                            .collect::<Vec<_>>()
                            .join("\n");
                        if let Some(date) = driver_date {
                            info.push_str(&format!("\nNVIDIA 驱动日期：{date}"));
                        }
                        this.gpu_device_info = Some(info);
                        this.gpu_devices = devices;
                        if !this.gpu_devices.is_empty()
                            && this.config.gpu.selected_device_index as usize
                                >= this.gpu_devices.len()
                        {
                            this.config.gpu.selected_device_index = 0;
                            this.telemetry_sampler.set_gpu_index(0);
                            let _ = this.config.save();
                            this.refresh_gpu_clock_ranges(0, cx);
                        } else {
                            this.gpu_clock_ranges = ranges;
                            if ranges.detected {
                                let mut changed = false;
                                if this.config.gpu.core_clock_mhz > ranges.core_max_mhz {
                                    this.config.gpu.core_clock_mhz = ranges.core_max_mhz;
                                    changed = true;
                                }
                                if this.config.gpu.memory_clock_mhz > ranges.memory_max_mhz {
                                    this.config.gpu.memory_clock_mhz = ranges.memory_max_mhz;
                                    changed = true;
                                }
                                if changed {
                                    let _ = this.config.save();
                                }
                            }
                        }
                        "NVIDIA 设备信息已读取".into()
                    }
                    Err(error) => error,
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn refresh_gpu_curve_status(&mut self, cx: &mut Context<Self>) {
        if self.gpu_curve_loading {
            return;
        }
        self.gpu_curve_loading = true;
        self.gpu_curve_message = "正在通过 NVAPI 读取 V/F 曲线…".into();
        cx.notify();
        let (sender, receiver) = futures::channel::oneshot::channel();
        let gpu_index = self.config.gpu.selected_device_index;
        std::thread::spawn(move || {
            let _ = sender.send(crate::modules::nvapi::get_gpu_curve_status(gpu_index));
        });
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("NVAPI 曲线读取任务中断".into()));
            let _ = this.update(cx, |this, cx| {
                this.gpu_curve_loading = false;
                match result {
                    Ok(status) => {
                        this.gpu_curve_message = if status.supported {
                            format!("{} · V/F 曲线可用", status.gpu_name)
                        } else {
                            format!(
                                "{} · {}",
                                status.gpu_name,
                                status.reason.as_deref().unwrap_or("V/F 曲线不可用")
                            )
                        };
                        this.gpu_curve_status = Some(status);
                    }
                    Err(error) => {
                        this.gpu_curve_message = error;
                        this.gpu_curve_status = None;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_gpu_tuning_action(
        &mut self,
        label: &str,
        action: impl FnOnce() -> Result<(), String> + Send + 'static,
        reset_offsets_on_success: bool,
        cx: &mut Context<Self>,
    ) {
        if self.hardware_action_pending {
            return;
        }
        self.hardware_action_pending = true;
        self.notice = Some(format!("正在执行：{label}…"));
        cx.notify();
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(action());
        });
        let label = label.to_owned();
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("GPU 调校任务意外结束".into()));
            let _ = this.update(cx, |this, cx| {
                this.hardware_action_pending = false;
                this.notice = Some(match result {
                    Ok(()) => {
                        if reset_offsets_on_success {
                            this.config.gpu.core_clock_offset_mhz = 0;
                            this.config.gpu.memory_clock_offset_mhz = 0;
                        }
                        match this.config.save() {
                            Ok(()) => format!("{label}：已应用并保存设置"),
                            Err(error) => format!("{label}：硬件已应用，但保存配置失败：{error}"),
                        }
                    }
                    Err(error) => format!("{label}失败：{error}"),
                });
                this.refresh_gpu_curve_status(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_gpu_offsets(&mut self, cx: &mut Context<Self>) {
        let core_offset = self.config.gpu.core_clock_offset_mhz;
        let memory_offset = self.config.gpu.memory_clock_offset_mhz;
        let gpu_index = self.config.gpu.selected_device_index;
        self.run_gpu_tuning_action(
            "应用 GPU 核心/显存偏移",
            move || crate::modules::nvapi::apply_gpu_offsets(gpu_index, core_offset, memory_offset),
            false,
            cx,
        );
    }

    fn reset_gpu_curve(&mut self, cx: &mut Context<Self>) {
        let gpu_index = self.config.gpu.selected_device_index;
        self.run_gpu_tuning_action(
            "重置 GPU V/F 曲线与偏移",
            move || crate::modules::nvapi::reset_gpu_curve(gpu_index),
            true,
            cx,
        );
    }

    fn toggle_osd_mute(&mut self, cx: &mut Context<Self>) {
        let muted = self.osd_volume.map(|value| value.1).unwrap_or(false);
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let result = crate::modules::audio::set_mute(!muted)
                .and_then(|_| crate::modules::audio::get_volume());
            let _ = sender.send(result);
        });
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("静音操作任务中断".into()));
            let _ = this.update(cx, |this, cx| {
                this.notice = Some(match result {
                    Ok(volume) => {
                        this.osd_volume = Some((volume.volume_percent, volume.muted));
                        let message = if volume.muted {
                            "系统已静音".into()
                        } else {
                            "已取消静音".into()
                        };
                        if this.config.osd.enabled && this.config.osd.show_volume {
                            this.show_osd_volume(volume.volume_percent, volume.muted, cx);
                        }
                        message
                    }
                    Err(error) => error,
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn show_osd_preview(&mut self, cx: &mut Context<Self>) {
        if !self.config.osd.enabled {
            self.notice = Some("请先启用 OSD 屏幕显示".into());
            cx.notify();
            return;
        }
        if self.config.osd.show_media {
            if let Some(session) = &self.media_session {
                self.show_osd_media(
                    session.title.clone(),
                    session.artist.clone(),
                    session.playing,
                    session.position_ms,
                    session.duration_ms,
                    Some(session.sampled_at),
                    cx,
                );
                return;
            }
        }
        if let Some((caps, num)) = self.osd_last_locks {
            self.show_osd_message(
                format!(
                    "锁定键 · Caps {} · Num {}",
                    if caps { "开" } else { "关" },
                    if num { "开" } else { "关" }
                ),
                self.config.osd.duration_ms,
                cx,
            );
            return;
        }
        if let Some(mode) = self.osd_last_performance {
            self.show_osd_message(
                format!("性能模式 · {}", format_performance_mode(Some(mode))),
                self.config.osd.duration_ms,
                cx,
            );
            return;
        }
        if let Some((volume, muted)) = self.osd_volume {
            self.show_osd_volume(volume, muted, cx);
            return;
        }
        self.show_osd_message(
            "JiaoLongControl OSD".into(),
            self.config.osd.duration_ms,
            cx,
        );
    }

    fn show_osd_message(&self, message: String, duration_ms: u32, cx: &mut Context<Self>) {
        self.show_osd_content(
            "JiaoLongControl".into(),
            message,
            OsdInteraction::None,
            duration_ms,
            cx,
        );
    }

    fn show_osd_volume(&self, volume: u8, muted: bool, cx: &mut Context<Self>) {
        self.show_osd_content(
            "音量".into(),
            if muted {
                format!("{volume}% · 已静音")
            } else {
                format!("{volume}%")
            },
            OsdInteraction::Volume {
                percent: volume,
                muted,
            },
            self.config.osd.duration_ms,
            cx,
        );
    }

    fn show_osd_media(
        &self,
        title: String,
        artist: String,
        playing: bool,
        position_ms: Option<u64>,
        duration_ms: Option<u64>,
        sampled_at: Option<std::time::Instant>,
        cx: &mut Context<Self>,
    ) {
        self.show_osd_content(
            title,
            if artist.is_empty() {
                "正在播放".into()
            } else {
                artist
            },
            OsdInteraction::Media {
                playing,
                position_ms,
                duration_ms,
                sampled_at,
            },
            self.config.osd.duration_ms,
            cx,
        );
    }

    fn show_osd_keyboard(&self, level: u8, cx: &mut Context<Self>) {
        self.show_osd_content(
            "键盘背光".into(),
            format!("档位 {} / 3", level.min(3)),
            OsdInteraction::Keyboard {
                level: level.min(3),
            },
            self.config.osd.duration_ms,
            cx,
        );
    }

    fn show_osd_content(
        &self,
        title: String,
        subtitle: String,
        interaction: OsdInteraction,
        duration_ms: u32,
        cx: &mut Context<Self>,
    ) {
        let scale = self.config.osd.scale.clamp(60, 200) as f32 / 100.0;
        let window_size = Size::new(px(492.0 * scale), px(108.0 * scale));
        let bounds = cx
            .primary_display()
            .map(|display| {
                let visible = display.visible_bounds();
                let left = visible.origin.x.as_f32();
                let top = visible.origin.y.as_f32();
                let width = visible.size.width.as_f32();
                let height = visible.size.height.as_f32();
                let window_width = window_size.width.as_f32();
                let window_height = window_size.height.as_f32();
                let max_x = (width - window_width).max(0.0);
                let max_y = (height - window_height).max(0.0);
                let (x, y) = match self.config.osd.position.as_str() {
                    "BottomCenter" => (
                        left + ((width - window_width) / 2.0).max(0.0),
                        top + max_y - 28.0,
                    ),
                    "Custom" => (
                        left + max_x * self.config.osd.custom_x.min(100) as f32 / 100.0,
                        top + max_y * self.config.osd.custom_y.min(100) as f32 / 100.0,
                    ),
                    _ => (left + ((width - window_width) / 2.0).max(0.0), top + 28.0),
                };
                Bounds::new(point(px(x), px(y)), window_size)
            })
            .unwrap_or_else(|| Bounds::centered(None, window_size, cx));
        let accent = match interaction {
            OsdInteraction::Volume { .. } => 0x3B82F6,
            OsdInteraction::Keyboard { .. } => 0x8A2BE2,
            OsdInteraction::Media { .. } => 0x22D3EE,
            OsdInteraction::None => 0x34D399,
        };
        let opacity = self.config.osd.opacity;
        let animation_ms = self.config.osd.animation_ms.clamp(120, 3000);
        let hold_ms = duration_ms.clamp(500, 10_000);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                focus: false,
                show: true,
                kind: WindowKind::PopUp,
                is_movable: false,
                is_resizable: false,
                is_minimizable: false,
                window_background: WindowBackgroundAppearance::Transparent,
                // Lock unfocused popup OSD to ~60 FPS so center-expand and fade stay smooth.
                inactive_frame_interval: Some(std::time::Duration::from_millis(16)),
                ..Default::default()
            },
            move |window, cx| {
                osd::strip_osd_window_chrome(window);
                cx.new(|_| OsdOverlay {
                    title,
                    subtitle,
                    interaction,
                    accent,
                    opacity,
                    scale,
                    started_at: std::time::Instant::now(),
                    anim_duration: std::time::Duration::from_millis(u64::from(animation_ms)),
                    hold_duration: std::time::Duration::from_millis(u64::from(hold_ms)),
                    closing: false,
                    dragging_volume: false,
                })
            },
        )
        .detach();
    }

    fn start_telemetry_polling(&mut self, cx: &mut Context<Self>) {
        if self.extreme_performance {
            return;
        }
        self.telemetry_sampler.start();
        if self.telemetry_polling {
            return;
        }
        self.telemetry_polling = true;
        self.telemetry_loading = true;
        self.telemetry_message = "正在启动常驻硬件采样器…".into();
        cx.notify();
        cx.spawn(async move |this, cx| loop {
            let poll_ms = this
                .update(cx, |this, _| if this.window_visible { 100 } else { 250 })
                .unwrap_or(100);
            cx.background_executor()
                .timer(std::time::Duration::from_millis(poll_ms))
                .await;
            let keep_polling = this
                .update(cx, |this, cx| {
                    if this.extreme_performance
                        || !matches!(
                            this.page,
                            Page::Dashboard | Page::Cpu | Page::Gpu | Page::RyzenSmu | Page::Fan
                        )
                    {
                        this.telemetry_polling = false;
                        return false;
                    }
                    if let Some(result) = this.telemetry_sampler.try_next() {
                        this.telemetry_loading = false;
                        match result {
                            Ok(telemetry) => {
                                if let Some(light) = telemetry.system_theme_light {
                                    this.system_theme_light = light;
                                }
                                let should_record = this
                                    .telemetry_history_at
                                    .is_none_or(|last| last.elapsed().as_secs_f32() >= 0.5);
                                if should_record {
                                    if this.fan_history.len() == 120 {
                                        this.fan_history.pop_front();
                                    }
                                    this.fan_history
                                        .push_back((telemetry.cpu_fan_rpm, telemetry.gpu_fan_rpm));
                                    this.telemetry_history.push_back((
                                        telemetry.cpu_temperature_c,
                                        telemetry.gpu_temperature_c,
                                    ));
                                    this.gpu_telemetry_history.push_back([
                                        telemetry.gpu_usage_percent,
                                        telemetry.gpu_memory_usage_percent,
                                        telemetry.gpu_core_clock_mhz,
                                        telemetry.gpu_memory_clock_mhz,
                                        telemetry.gpu_temperature_c,
                                        telemetry.gpu_fan_percent,
                                    ]);
                                    this.cpu_power_history
                                        .push_back(telemetry.cpu_package_power_watts);
                                    this.telemetry_history_at = Some(std::time::Instant::now());
                                    if this.telemetry_history.len() > 120 {
                                        this.telemetry_history.pop_front();
                                    }
                                    if this.gpu_telemetry_history.len() > 120 {
                                        this.gpu_telemetry_history.pop_front();
                                    }
                                    if this.cpu_power_history.len() > 120 {
                                        this.cpu_power_history.pop_front();
                                    }
                                }
                                this.telemetry = Some(telemetry);
                                this.telemetry_message =
                                    "实时采样中 · 温度曲线约每 0.5 秒记录一次".into();
                                crate::modules::tray::update_snapshot(tray_snapshot_from(
                                    this.telemetry.as_ref(),
                                    this.extreme_performance,
                                ));
                            }
                            Err(error) => this.telemetry_message = error,
                        }
                        // 窗口不可见时不请求 UI 重绘；托盘快照与内存状态仍照常更新。
                        if this.window_visible {
                            cx.notify();
                        }
                    }
                    true
                })
                .unwrap_or(false);
            if !keep_polling {
                break;
            }
        })
        .detach();
    }

    fn refresh_system_info(&mut self, cx: &mut Context<Self>) {
        if self.system_info_loading {
            return;
        }
        self.system_info_loading = true;
        self.system_info_message = "正在读取系统信息…".into();
        cx.notify();
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(query_overview());
        });
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("系统信息查询任务意外结束".into()));
            let _ = this.update(cx, |this, cx| {
                this.system_info_loading = false;
                match result {
                    Ok(overview) => {
                        this.system_overview = Some(overview);
                        this.system_info_message = "系统信息已更新".into();
                    }
                    Err(error) => this.system_info_message = error,
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn active_cpu_profile(&self) -> &CpuProfile {
        match self.cpu_draft.selected_profile.as_str() {
            "performance" => &self.cpu_draft.performance,
            "saving" => &self.cpu_draft.saving,
            "custom" => &self.cpu_draft.custom,
            _ => &self.cpu_draft.default,
        }
    }

    fn adjust_cpu(&mut self, field: CpuField, delta: i32, cx: &mut Context<Self>) {
        let profile = match self.cpu_draft.selected_profile.as_str() {
            "performance" => &mut self.cpu_draft.performance,
            "saving" => &mut self.cpu_draft.saving,
            "custom" => &mut self.cpu_draft.custom,
            _ => &mut self.cpu_draft.default,
        };
        match field {
            CpuField::LongPower => {
                profile.long_power_watts =
                    (i32::from(profile.long_power_watts) + delta).clamp(5, 120) as u8;
            }
            CpuField::ShortPower => {
                profile.short_power_watts =
                    (i32::from(profile.short_power_watts) + delta).clamp(5, 150) as u8;
            }
            CpuField::TemperatureLimit => {
                profile.temperature_limit_c =
                    (i32::from(profile.temperature_limit_c) + delta).clamp(60, 105) as u8;
            }
            CpuField::MaxFrequency => {
                profile.max_frequency_mhz = (i64::from(profile.max_frequency_mhz)
                    + i64::from(delta) * 100)
                    .clamp(2000, 6000) as u32;
            }
        }
        self.notice = Some("CPU 参数已暂存；点击应用保存，或取消放弃修改".into());
        cx.notify();
    }

    fn select_cpu_profile(&mut self, profile: &str, cx: &mut Context<Self>) {
        self.cpu_draft.selected_profile = profile.into();
        self.notice = Some("CPU 档位已暂存".into());
        cx.notify();
    }

    fn reset_cpu_profile(&mut self, cx: &mut Context<Self>) {
        let selected = self.cpu_draft.selected_profile.clone();
        let defaults = match selected.as_str() {
            "performance" => CpuProfile {
                long_power_watts: 65,
                short_power_watts: 90,
                temperature_limit_c: 95,
                max_frequency_mhz: 4700,
                turbo_enabled: true,
            },
            "saving" => CpuProfile {
                long_power_watts: 30,
                short_power_watts: 45,
                temperature_limit_c: 85,
                max_frequency_mhz: 3800,
                turbo_enabled: true,
            },
            "custom" => CpuProfile {
                long_power_watts: 45,
                short_power_watts: 55,
                temperature_limit_c: 95,
                max_frequency_mhz: 4800,
                turbo_enabled: true,
            },
            _ => CpuProfile {
                long_power_watts: 45,
                short_power_watts: 65,
                temperature_limit_c: 90,
                max_frequency_mhz: 4400,
                turbo_enabled: true,
            },
        };
        let profile = match selected.as_str() {
            "performance" => &mut self.cpu_draft.performance,
            "saving" => &mut self.cpu_draft.saving,
            "custom" => &mut self.cpu_draft.custom,
            _ => &mut self.cpu_draft.default,
        };
        *profile = defaults;
        self.notice = Some("当前 CPU 档位已恢复默认值（暂存中）".into());
        cx.notify();
    }

    fn cancel_cpu_edits(&mut self, cx: &mut Context<Self>) {
        self.cpu_draft = self.config.cpu.clone();
        self.notice = Some("已取消 CPU 修改，恢复到上次保存的内容".into());
        cx.notify();
    }

    fn set_cpu_turbo(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let profile = match self.cpu_draft.selected_profile.as_str() {
            "performance" => &mut self.cpu_draft.performance,
            "saving" => &mut self.cpu_draft.saving,
            "custom" => &mut self.cpu_draft.custom,
            _ => &mut self.cpu_draft.default,
        };
        profile.turbo_enabled = enabled;
        self.notice = Some("睿频设置已暂存".into());
        cx.notify();
    }

    fn apply_cpu_profile(&mut self, cx: &mut Context<Self>) {
        if self.cpu_applying {
            return;
        }
        let profile = self.active_cpu_profile().clone();
        let draft = self.cpu_draft.clone();
        let optimizer_per_core = self.config.startup.cpu_curve_optimizer_per_core;
        let optimizer_all = self.config.smu.curve_optimizer_all;
        let optimizer_cores = self.config.smu.curve_optimizer_per_core.clone();
        self.cpu_applying = true;
        self.notice = Some("正在应用 CPU 设置…".into());
        cx.notify();
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let mut failures = Vec::new();
            for (label, result) in [
                (
                    "长期功耗",
                    crate::modules::oem::set_cpu_power(2, profile.long_power_watts),
                ),
                (
                    "短期功耗",
                    crate::modules::oem::set_cpu_power(3, profile.short_power_watts),
                ),
                (
                    "温度墙",
                    crate::modules::oem::set_cpu_power(4, profile.temperature_limit_c),
                ),
                (
                    "最高频率",
                    crate::modules::oem::set_cpu_max_frequency(profile.max_frequency_mhz),
                ),
                (
                    "睿频",
                    crate::modules::oem::set_turbo(profile.turbo_enabled),
                ),
            ] {
                if let Err(error) = result {
                    failures.push(format!("{label}: {error}"));
                }
            }
            if optimizer_per_core {
                for (core, value) in optimizer_cores.into_iter().enumerate() {
                    if let Err(error) =
                        crate::modules::ryzen_smu::set_curve_optimizer_per_core(core as u32, value)
                    {
                        failures.push(format!("核心 {core} Curve Optimizer: {error}"));
                    }
                }
            } else if let Err(error) =
                crate::modules::ryzen_smu::set_curve_optimizer_all(optimizer_all)
            {
                failures.push(format!("全核 Curve Optimizer: {error}"));
            }
            let _ = sender.send(failures);
        });
        cx.spawn(async move |this, cx| {
            let failures = receiver
                .await
                .unwrap_or_else(|_| vec!["应用任务中断".into()]);
            let _ = this.update(cx, |this, cx| {
                this.cpu_applying = false;
                this.config.cpu = draft;
                let save_result = this.config.save();
                this.cpu_draft = this.config.cpu.clone();
                this.notice = Some(if let Err(error) = save_result {
                    format!("CPU 设置已尝试应用，但配置保存失败：{error}")
                } else if failures.is_empty() {
                    "CPU 配置已应用并保存".into()
                } else {
                    format!("配置已保存，部分硬件设置失败：{}", failures.join("；"))
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn set_performance_mode(&mut self, mode: u8, cx: &mut Context<Self>) {
        self.notice = Some("正在切换设备性能模式…".into());
        cx.notify();
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(crate::modules::oem::set_performance_mode(mode));
        });
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("切换任务意外结束".into()));
            let _ = this.update(cx, |this, cx| {
                this.notice = Some(match result {
                    Ok(()) => {
                        this.telemetry_sampler.start();
                        format!("已请求切换为{}", format_performance_mode(Some(mode)))
                    }
                    Err(error) => error,
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn set_max_fan(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.fan_control_pending {
            return;
        }
        self.fan_control_pending = true;
        self.notice = Some(if enabled {
            "正在请求设备启用最高转速…".into()
        } else {
            "正在请求设备恢复自动转速…".into()
        });
        cx.notify();
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let result = crate::modules::fan_control::stop()
                .and_then(|()| crate::modules::oem::set_max_fan(enabled));
            let _ = sender.send(result);
        });
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("风扇操作任务意外结束".into()));
            let _ = this.update(cx, |this, cx| {
                this.fan_control_pending = false;
                this.notice = Some(match result {
                    Ok(()) => {
                        this.telemetry_sampler.start();
                        if enabled {
                            "设备已接受最高转速请求".into()
                        } else {
                            "设备已接受恢复自动转速请求".into()
                        }
                    }
                    Err(error) => error,
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn fan_page(&mut self, available: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let telemetry = self.telemetry.as_ref();
        let max_fan = telemetry.and_then(|value| value.max_fan_enabled);
        let manual_speed = self.config.fan.manual_speed_rpm;
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .grid()
                    .grid_cols(if available >= 780. { 4 } else { 2 })
                    .gap_2()
                    .child(self.parameter_tile(
                        "CPU 风扇",
                        format_rpm(telemetry.and_then(|value| value.cpu_fan_rpm)),
                    ))
                    .child(self.parameter_tile(
                        "GPU 风扇",
                        format_rpm(telemetry.and_then(|value| value.gpu_fan_rpm)),
                    ))
                    .child(
                        self.parameter_tile(
                            "最高转速",
                            max_fan
                                .map(|enabled| if enabled { "已开启" } else { "已关闭" })
                                .unwrap_or("无法读取"),
                        ),
                    )
                    .child(self.parameter_tile("手动目标转速", format!("{manual_speed} RPM"))),
            )
            .child(
                self.panel()
                    .gap_2()
                    .child(self.section_label(Icon::Fan, "手动转速"))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                div()
                                    .id("manual-fan-speed-down")
                                    .px_3()
                                    .py_2()
                                    .rounded(px(9.))
                                    .border_1()
                                    .border_color(self.border_color())
                                    .bg(self.sidebar_color())
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.config.fan.manual_speed_rpm =
                                            this.config.fan.manual_speed_rpm.saturating_sub(100);
                                        cx.notify();
                                    }))
                                    .child("− 100 RPM"),
                            )
                            .child(
                                div()
                                    .id("manual-fan-speed-up")
                                    .px_3()
                                    .py_2()
                                    .rounded(px(9.))
                                    .border_1()
                                    .border_color(self.border_color())
                                    .bg(self.sidebar_color())
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.config.fan.manual_speed_rpm =
                                            (this.config.fan.manual_speed_rpm + 100).min(6800);
                                        cx.notify();
                                    }))
                                    .child("+ 100 RPM"),
                            )
                            .child(
                                div()
                                    .id("manual-fan-speed-apply")
                                    .px_3()
                                    .py_2()
                                    .rounded(px(9.))
                                    .bg(self.accent_color())
                                    .text_color(self.on_accent())
                                    .cursor_pointer()
                                    .when(self.hardware_action_pending, |this| this.opacity(0.5))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let speed = this.config.fan.manual_speed_rpm;
                                        let config = this.config.fan.clone();
                                        let app_config = this.config.clone();
                                        this.run_hardware_action(
                                            "应用手动风扇转速",
                                            move || {
                                                app_config.save()?;
                                                crate::modules::fan_control::set_manual_speed(
                                                    speed, config,
                                                )
                                            },
                                            cx,
                                        );
                                    }))
                                    .child("应用手动转速"),
                            )
                            .child(
                                div()
                                    .id("manual-fan-release")
                                    .px_3()
                                    .py_2()
                                    .rounded(px(9.))
                                    .border_1()
                                    .border_color(self.border_color())
                                    .bg(self.sidebar_color())
                                    .cursor_pointer()
                                    .when(self.hardware_action_pending, |this| this.opacity(0.5))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.run_hardware_action(
                                            "释放手动风扇转速",
                                            crate::modules::fan_control::stop,
                                            cx,
                                        )
                                    }))
                                    .child("恢复自动控制"),
                            ),
                    ),
            )
            .child(
                self.panel()
                    .flex_row()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .child(self.section_label(Icon::Bolt, "最高转速"))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                div()
                                    .id("fan-max-on")
                                    .px_4()
                                    .py_2()
                                    .rounded(px(9.))
                                    .bg(self.sidebar_color())
                                    .hover(|d| d.bg(self.tinted()))
                                    .cursor_pointer()
                                    .when(self.fan_control_pending, |this| this.opacity(0.5))
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.set_max_fan(true, cx)),
                                    )
                                    .child("开启"),
                            )
                            .child(
                                div()
                                    .id("fan-max-off")
                                    .px_4()
                                    .py_2()
                                    .rounded(px(9.))
                                    .border_1()
                                    .border_color(self.border_color())
                                    .bg(self.sidebar_color())
                                    .cursor_pointer()
                                    .when(self.fan_control_pending, |this| this.opacity(0.5))
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.set_max_fan(false, cx)),
                                    )
                                    .child("恢复设备控制"),
                            ),
                    ),
            )
            .child(
                self.panel()
                    .flex_row()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .child(self.section_label(Icon::Curve, "自动风扇控制"))
                    .child(self.step_button(
                        "open-curve",
                        "编辑风扇曲线",
                        |this, cx| {
                            this.sections.select(Page::Fan, Section::FanCurve);
                            cx.notify();
                        },
                        cx,
                    )),
            )
    }

    fn run_hardware_action<F>(&mut self, label: &str, action: F, cx: &mut Context<Self>)
    where
        F: FnOnce() -> Result<(), String> + Send + 'static,
    {
        if self.hardware_action_pending {
            return;
        }
        self.hardware_action_pending = true;
        self.notice = Some(format!("正在执行：{label}…"));
        cx.notify();
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(action());
        });
        let label = label.to_owned();
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("设备操作任务意外结束".into()));
            let _ = this.update(cx, |this, cx| {
                this.hardware_action_pending = false;
                this.notice = Some(match result {
                    Ok(()) => format!("{label}：设备已接受请求"),
                    Err(error) => format!("{label}失败：{error}"),
                });
                if this.page == Page::General {
                    this.refresh_lock_states(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn refresh_lock_states(&mut self, cx: &mut Context<Self>) {
        if self.lock_states_loading {
            return;
        }
        // Immediately reflect Windows Caps/Num lock states without waiting for WMI.
        if let Some((caps, num)) = crate::modules::keyboard_hook::current_lock_states() {
            self.lock_states[0] = Some(caps);
            self.lock_states[1] = Some(num);
        }
        self.lock_states_loading = true;
        cx.notify();
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let result = crate::modules::oem::get_general_states();
            let _ = sender.send(result);
        });
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("锁定状态读取任务意外结束".into()));
            let _ = this.update(cx, |this, cx| {
                this.lock_states_loading = false;
                if let Some((caps, num)) = crate::modules::keyboard_hook::current_lock_states() {
                    this.lock_states[0] = Some(caps);
                    this.lock_states[1] = Some(num);
                }
                match result {
                    Ok((fn_lock, touchpad, logo_light)) => {
                        this.lock_states[2] = fn_lock;
                        this.lock_states[3] = touchpad;
                        this.logo_light = logo_light;
                    }
                    Err(error) => {
                        this.notice = Some(format!("读取固件开关状态失败：{error}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_lock(&mut self, key: LockKey, cx: &mut Context<Self>) {
        let index = match key {
            LockKey::Caps => 0,
            LockKey::Num => 1,
            LockKey::Fn => 2,
            LockKey::Touchpad => 3,
        };
        let Some(enabled) = self.lock_states[index].map(|value| !value) else {
            self.notice = Some("当前状态未知，正在重新读取；请稍后再试".into());
            self.refresh_lock_states(cx);
            cx.notify();
            return;
        };
        let (label, action): (&str, Box<dyn FnOnce() -> Result<(), String> + Send>) = match key {
            LockKey::Caps => (
                "切换大写键锁定",
                Box::new(|| crate::modules::oem::tap_windows_lock_key(0x14)),
            ),
            LockKey::Num => (
                "切换数字键锁定",
                Box::new(|| crate::modules::oem::tap_windows_lock_key(0x90)),
            ),
            LockKey::Fn => (
                "切换功能键锁定",
                Box::new(move || crate::modules::oem::set_lock_state(11, enabled)),
            ),
            LockKey::Touchpad => (
                "切换触摸板锁定",
                Box::new(move || crate::modules::oem::set_lock_state(12, enabled)),
            ),
        };
        self.run_hardware_action(label, action, cx);
    }

    fn adjust_fan_point(
        &mut self,
        index: usize,
        temperature_delta: i16,
        speed_delta: i16,
        cx: &mut Context<Self>,
    ) {
        let curve = if self.fan_curve_gpu_selected {
            &mut self.config.fan.gpu_curve
        } else {
            &mut self.config.fan.cpu_curve
        };
        if index >= curve.len() {
            return;
        }
        let min_temperature = if index == 0 {
            40
        } else {
            curve[index - 1].temperature_c.saturating_add(1) as i16
        };
        let max_temperature = if index + 1 == curve.len() {
            105
        } else {
            curve[index + 1].temperature_c.saturating_sub(1) as i16
        };
        let point = &mut curve[index];
        point.temperature_c = (i16::from(point.temperature_c) + temperature_delta)
            .clamp(min_temperature, max_temperature) as u8;
        point.speed_rpm =
            (i32::from(point.speed_rpm) + i32::from(speed_delta)).clamp(0, 6800) as u16;
        cx.notify();
    }

    fn add_fan_point(&mut self, cx: &mut Context<Self>) {
        let curve = if self.fan_curve_gpu_selected {
            &mut self.config.fan.gpu_curve
        } else {
            &mut self.config.fan.cpu_curve
        };
        let next_temperature = curve
            .last()
            .map(|point| point.temperature_c.saturating_add(5).min(105));
        if curve.len() >= 20
            || next_temperature.is_none_or(|temperature| {
                temperature <= curve.last().map_or(0, |point| point.temperature_c)
            })
        {
            self.notice = Some("曲线节点已达温度范围或节点数量上限".into());
            cx.notify();
            return;
        }
        let previous_speed = curve.last().map_or(1500, |point| point.speed_rpm);
        curve.push(FanPoint {
            temperature_c: next_temperature.unwrap_or(105),
            speed_rpm: previous_speed.saturating_add(500).min(6800),
        });
        self.selected_node = curve.len() - 1;
        cx.notify();
    }

    fn remove_fan_point(&mut self, index: usize, cx: &mut Context<Self>) {
        let curve = if self.fan_curve_gpu_selected {
            &mut self.config.fan.gpu_curve
        } else {
            &mut self.config.fan.cpu_curve
        };
        if curve.len() <= 2 || index >= curve.len() {
            self.notice = Some("风扇曲线至少保留两个节点".into());
        } else {
            curve.remove(index);
            self.selected_node = index.min(curve.len() - 1);
        }
        cx.notify();
    }

    fn reset_fan_curve(&mut self, cx: &mut Context<Self>) {
        self.selected_node = 0;
        let defaults = crate::config::FanConfig::default();
        if self.fan_curve_gpu_selected {
            self.config.fan.gpu_curve = defaults.gpu_curve;
        } else {
            self.config.fan.cpu_curve = defaults.cpu_curve;
        }
        self.notice = Some("当前风扇曲线已恢复原版默认点".into());
        cx.notify();
    }

    fn drag_fan_point_to(
        &mut self,
        index: usize,
        pointer_x: f32,
        pointer_y: f32,
        plot: (f32, f32, f32, f32),
        cx: &mut Context<Self>,
    ) {
        let (left, top, width, height) = plot;
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        let curve = if self.fan_curve_gpu_selected {
            &mut self.config.fan.gpu_curve
        } else {
            &mut self.config.fan.cpu_curve
        };
        if index >= curve.len() {
            return;
        }
        let low = if index == 0 {
            40
        } else {
            curve[index - 1].temperature_c as i16 + 1
        };
        let high = if index + 1 == curve.len() {
            105
        } else {
            curve[index + 1].temperature_c as i16 - 1
        }
        .max(low);
        let temperature =
            (40.0 + ((pointer_x - left) / width).clamp(0.0, 1.0) * 65.0).round() as i16;
        let rpm = ((1.0 - ((pointer_y - top) / height).clamp(0.0, 1.0)) * 6800.0).round() as u16;
        curve[index].temperature_c = temperature.clamp(low, high) as u8;
        curve[index].speed_rpm = rpm;
        cx.notify();
    }

    fn save_fan_config(&mut self, cx: &mut Context<Self>) {
        self.notice = Some(match self.config.save() {
            Ok(()) => {
                crate::modules::fan_control::update_config(self.config.fan.clone());
                "风扇曲线已保存".into()
            }
            Err(error) => format!("保存风扇曲线失败：{error}"),
        });
        cx.notify();
    }

    fn open_fan_node_editor(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let curve = if self.fan_curve_gpu_selected {
            &self.config.fan.gpu_curve
        } else {
            &self.config.fan.cpu_curve
        };
        let Some(point) = curve.get(index) else {
            return;
        };
        let min_temp = if index == 0 {
            40
        } else {
            curve[index - 1].temperature_c.saturating_add(1).max(40)
        };
        let max_temp = if index + 1 == curve.len() {
            105
        } else {
            curve[index + 1].temperature_c.saturating_sub(1).min(105)
        }
        .max(min_temp);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.fan_curve_dragging = None;
        self.selected_node = index;
        self.fan_node_editor = Some(FanNodeEditor {
            index,
            focus_rpm: false,
            temp_input: point.temperature_c.to_string(),
            rpm_input: point.speed_rpm.to_string(),
            min_temp,
            max_temp,
            focus,
        });
        cx.notify();
    }

    fn apply_fan_node_editor(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.fan_node_editor.take() else {
            return;
        };
        let curve = if self.fan_curve_gpu_selected {
            &mut self.config.fan.gpu_curve
        } else {
            &mut self.config.fan.cpu_curve
        };
        let Some(point) = curve.get_mut(editor.index) else {
            cx.notify();
            return;
        };
        let temp = editor
            .temp_input
            .parse::<i32>()
            .unwrap_or(i32::from(point.temperature_c))
            .clamp(i32::from(editor.min_temp), i32::from(editor.max_temp)) as u8;
        let rpm = editor
            .rpm_input
            .parse::<i32>()
            .unwrap_or(i32::from(point.speed_rpm))
            .clamp(0, 6800) as u16;
        point.temperature_c = temp;
        point.speed_rpm = rpm;
        self.notice = Some(format!(
            "节点 {} 已更新为 {} °C / {} RPM（点击「保存曲线」写入配置）",
            editor.index + 1,
            temp,
            rpm
        ));
        cx.notify();
    }

    fn step_fan_node_editor(&mut self, is_rpm: bool, delta: i32, cx: &mut Context<Self>) {
        let Some(editor) = self.fan_node_editor.as_mut() else {
            return;
        };
        if is_rpm {
            let current = editor.rpm_input.parse::<i32>().unwrap_or(0);
            editor.rpm_input = (current + delta).clamp(0, 6800).to_string();
        } else {
            let current = editor
                .temp_input
                .parse::<i32>()
                .unwrap_or(i32::from(editor.min_temp));
            editor.temp_input = (current + delta)
                .clamp(i32::from(editor.min_temp), i32::from(editor.max_temp))
                .to_string();
        }
        cx.notify();
    }

    fn fan_node_editor_modal(
        &self,
        editor: &FanNodeEditor,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let curve_name = if self.fan_curve_gpu_selected {
            "GPU"
        } else {
            "CPU"
        };
        let min_temp = editor.min_temp;
        let max_temp = editor.max_temp;
        let focus = editor.focus.clone();
        let field_box = |id: &'static str,
                         label: &'static str,
                         range_hint: String,
                         value: String,
                         unit: &'static str,
                         is_rpm: bool,
                         active: bool,
                         step: i32,
                         cx: &mut Context<Self>| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(self.caption(label))
                        .child(self.caption(range_hint)),
                )
                .child(
                    div()
                        .id(id)
                        .px_3()
                        .py_2()
                        .rounded(px(9.))
                        .border_1()
                        .border_color(if active {
                            self.accent_color()
                        } else {
                            self.border_color()
                        })
                        .bg(if active {
                            self.tinted()
                        } else {
                            self.sidebar_color()
                        })
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_between()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let Some(ed) = this.fan_node_editor.as_mut() {
                                ed.focus_rpm = is_rpm;
                                window.focus(&ed.focus, cx);
                                cx.notify();
                            }
                        }))
                        .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(
                            if value.is_empty() {
                                "0".to_owned()
                            } else {
                                value
                            },
                        ))
                        .child(self.caption(unit)),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(self.step_button(
                            &format!("{id}-minus-big"),
                            &format!("−{}", step * 5),
                            move |this, cx| this.step_fan_node_editor(is_rpm, -step * 5, cx),
                            cx,
                        ))
                        .child(self.step_button(
                            &format!("{id}-minus"),
                            &format!("−{step}"),
                            move |this, cx| this.step_fan_node_editor(is_rpm, -step, cx),
                            cx,
                        ))
                        .child(self.step_button(
                            &format!("{id}-plus"),
                            &format!("+{step}"),
                            move |this, cx| this.step_fan_node_editor(is_rpm, step, cx),
                            cx,
                        ))
                        .child(self.step_button(
                            &format!("{id}-plus-big"),
                            &format!("+{}", step * 5),
                            move |this, cx| this.step_fan_node_editor(is_rpm, step * 5, cx),
                            cx,
                        )),
                )
        };
        div()
            .id("fan-node-editor-backdrop")
            .occlude()
            .absolute()
            .inset_0()
            .bg(gpui::rgba(0x00000088))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.fan_node_editor = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("fan-node-editor-card")
                    .occlude()
                    .track_focus(&focus)
                    .w(px(520.))
                    .max_w(px(520.))
                    .p_5()
                    .rounded(px(14.))
                    .border_1()
                    .border_color(self.border_color())
                    .bg(self.panel_color())
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                        let key = event.keystroke.key.as_str();
                        let Some(ed) = this.fan_node_editor.as_mut() else {
                            return;
                        };
                        match key {
                            "escape" => {
                                this.fan_node_editor = None;
                                cx.notify();
                            }
                            "enter" => {
                                this.apply_fan_node_editor(cx);
                            }
                            "tab" => {
                                ed.focus_rpm = !ed.focus_rpm;
                                cx.notify();
                            }
                            "backspace" => {
                                let buf = if ed.focus_rpm {
                                    &mut ed.rpm_input
                                } else {
                                    &mut ed.temp_input
                                };
                                buf.pop();
                                cx.notify();
                            }
                            k if k.len() == 1 && k.chars().all(|c| c.is_ascii_digit()) => {
                                let buf = if ed.focus_rpm {
                                    &mut ed.rpm_input
                                } else {
                                    &mut ed.temp_input
                                };
                                let max_len = if ed.focus_rpm { 4 } else { 3 };
                                if buf.len() < max_len {
                                    if buf == "0" {
                                        buf.clear();
                                    }
                                    buf.push_str(k);
                                    cx.notify();
                                }
                            }
                            _ => {}
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(self.heading(&format!(
                                "编辑节点 {}（{curve_name} 曲线）",
                                editor.index + 1
                            )))
                            .child(
                                self.caption(
                                    "可直接输入数字，Tab 切换输入框，Enter 确认，Esc 取消",
                                ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .child(field_box(
                                "fan-edit-temp",
                                "温度",
                                format!("{min_temp}–{max_temp} °C"),
                                editor.temp_input.clone(),
                                "°C",
                                false,
                                !editor.focus_rpm,
                                1,
                                cx,
                            ))
                            .child(field_box(
                                "fan-edit-rpm",
                                "转速",
                                "0–6800 RPM".into(),
                                editor.rpm_input.clone(),
                                "RPM",
                                true,
                                editor.focus_rpm,
                                100,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(self.step_button(
                                "fan-edit-cancel",
                                "取消",
                                |this, cx| {
                                    this.fan_node_editor = None;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(self.primary_button(
                                "fan-edit-confirm",
                                "确认修改",
                                Self::apply_fan_node_editor,
                                cx,
                            )),
                    ),
            )
    }

    fn fan_curve_page(&mut self, available: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let curve = if self.fan_curve_gpu_selected {
            self.config.fan.gpu_curve.clone()
        } else {
            self.config.fan.cpu_curve.clone()
        };
        let accent = self.accent_color();
        let graph_curve = curve.clone();
        let selected = self.selected_node.min(curve.len().saturating_sub(1));
        let grid_color = self.border_color();
        let graph_bounds = Arc::new(Mutex::new(None::<(f32, f32, f32, f32)>));
        let paint_bounds = graph_bounds.clone();
        let down_bounds = graph_bounds.clone();
        let move_bounds = graph_bounds.clone();
        let selected_gpu = self.fan_curve_gpu_selected;
        let service_running = crate::modules::fan_control::is_running();
        let service_status = crate::modules::fan_control::status_message().unwrap_or_else(|| {
            if service_running {
                "服务状态：运行中".into()
            } else {
                "服务状态：已停止".into()
            }
        });
        let y_ticks = [6800, 5100, 3400, 1700, 0];
        let x_ticks = [40, 53, 66, 79, 92, 105];
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .id("fan-curve-cpu")
                            .px_4()
                            .py_2()
                            .rounded(px(9.))
                            .border_1()
                            .border_color(self.border_color())
                            .bg(self.sidebar_color())
                            .when(!selected_gpu, |d| {
                                d.bg(self.tinted()).border_color(self.accent_color())
                            })
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.fan_curve_gpu_selected = false;
                                this.fan_curve_dragging = None;
                                this.selected_node = 0;
                                cx.notify();
                            }))
                            .child("CPU 曲线"),
                    )
                    .child(
                        div()
                            .id("fan-curve-gpu")
                            .px_4()
                            .py_2()
                            .rounded(px(9.))
                            .border_1()
                            .border_color(self.border_color())
                            .bg(self.sidebar_color())
                            .when(selected_gpu, |d| {
                                d.bg(self.tinted()).border_color(self.accent_color())
                            })
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.fan_curve_gpu_selected = true;
                                this.fan_curve_dragging = None;
                                this.selected_node = 0;
                                cx.notify();
                            }))
                            .child("GPU 曲线"),
                    )
                    .child(
                        div()
                            .id("fan-curve-merge")
                            .px_4()
                            .py_2()
                            .rounded(px(9.))
                            .border_1()
                            .border_color(self.border_color())
                            .bg(self.sidebar_color())
                            .when(self.config.fan.merge_curves, |d| {
                                d.bg(self.tinted()).border_color(self.accent_color())
                            })
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.config.fan.merge_curves = !this.config.fan.merge_curves;
                                this.save_fan_config(cx);
                            }))
                            .child(if self.config.fan.merge_curves {
                                "已合并 CPU/GPU 曲线"
                            } else {
                                "独立 CPU/GPU 曲线"
                            }),
                    ),
            )
            .child(
                self.panel()
                    .h(px(236.0))
                    .w_full()
                    .p_3()
                    .gap_0()
                    .flex_row()
                    .child(
                        div()
                            .w(px(68.0))
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .justify_between()
                            .items_end()
                            .pr_2()
                            .pt(px(2.0))
                            .pb(px(26.0))
                            .children(y_ticks.into_iter().map(|rpm| {
                                div()
                                    .text_xs()
                                    .text_color(self.muted_text_color())
                                    .child(format!("{rpm} RPM"))
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .id("fan-curve-plot")
                                    .flex_1()
                                    .min_h_0()
                                    .cursor_pointer()
                                    .child(
                                        canvas(
                                            move |_, _, _| {},
                                            move |bounds, _, window, _| {
                                                let left = bounds.origin.x.as_f32() + 10.0;
                                                let top = bounds.origin.y.as_f32() + 10.0;
                                                let width = bounds.size.width.as_f32() - 20.0;
                                                let height = bounds.size.height.as_f32() - 20.0;
                                                if let Ok(mut cached) = paint_bounds.lock() {
                                                    *cached = Some((left, top, width, height));
                                                }
                                                paint_fan_curve(
                                                    bounds,
                                                    &graph_curve,
                                                    accent,
                                                    grid_color,
                                                    selected,
                                                    window,
                                                );
                                            },
                                        )
                                        .size_full(),
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(
                                            move |this, event: &MouseDownEvent, window, cx| {
                                                let Some((left, top, width, height)) = down_bounds
                                                    .lock()
                                                    .ok()
                                                    .and_then(|bounds| *bounds)
                                                else {
                                                    return;
                                                };
                                                let points = if this.fan_curve_gpu_selected {
                                                    &this.config.fan.gpu_curve
                                                } else {
                                                    &this.config.fan.cpu_curve
                                                };
                                                let nearest = points
                                                    .iter()
                                                    .enumerate()
                                                    .map(|(index, point)| {
                                                        let x = left
                                                            + ((point.temperature_c as f32 - 40.0)
                                                                / 65.0)
                                                                * width;
                                                        let y = top
                                                            + (1.0
                                                                - point.speed_rpm as f32 / 6800.0)
                                                                * height;
                                                        (
                                                            index,
                                                            (x - event.position.x.as_f32()).powi(2)
                                                                + (y - event.position.y.as_f32())
                                                                    .powi(2),
                                                        )
                                                    })
                                                    .min_by(|a, b| a.1.total_cmp(&b.1));
                                                if let Some((index, _)) =
                                                    nearest.filter(|(_, distance)| {
                                                        *distance <= 28.0 * 28.0
                                                    })
                                                {
                                                    if event.click_count >= 2 {
                                                        this.open_fan_node_editor(
                                                            index, window, cx,
                                                        );
                                                        return;
                                                    }
                                                    this.fan_curve_dragging = Some(index);
                                                    this.selected_node = index;
                                                    cx.notify();
                                                }
                                            },
                                        ),
                                    )
                                    .on_mouse_move(cx.listener(
                                        move |this, event: &MouseMoveEvent, _, cx| {
                                            if !event.dragging() {
                                                return;
                                            }
                                            let Some(index) = this.fan_curve_dragging else {
                                                return;
                                            };
                                            let Some((left, top, width, height)) =
                                                move_bounds.lock().ok().and_then(|bounds| *bounds)
                                            else {
                                                return;
                                            };
                                            this.drag_fan_point_to(
                                                index,
                                                event.position.x.as_f32(),
                                                event.position.y.as_f32(),
                                                (left, top, width, height),
                                                cx,
                                            );
                                        },
                                    ))
                                    .on_mouse_up(
                                        MouseButton::Left,
                                        cx.listener(move |this, _: &MouseUpEvent, _, cx| {
                                            this.fan_curve_dragging = None;
                                            cx.notify();
                                        }),
                                    )
                                    .on_mouse_up_out(
                                        MouseButton::Left,
                                        cx.listener(move |this, _: &MouseUpEvent, _, cx| {
                                            this.fan_curve_dragging = None;
                                            cx.notify();
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .h(px(22.0))
                                    .flex_shrink_0()
                                    .px(px(6.0))
                                    .flex()
                                    .flex_row()
                                    .justify_between()
                                    .items_center()
                                    .children(x_ticks.into_iter().map(|temp| {
                                        div()
                                            .text_xs()
                                            .text_color(self.muted_text_color())
                                            .child(format!("{temp}°C"))
                                    })),
                            ),
                    ),
            )
            .child(
                self.panel()
                    .gap_2()
                    .child(
                        div()
                            .grid()
                            .grid_cols(if available >= 740. {
                                5
                            } else if available >= 540. {
                                3
                            } else {
                                2
                            })
                            .gap_2()
                            .children(curve.iter().enumerate().map(|(index, node)| {
                                self.cell()
                                    .id(("fan-node", index))
                                    .px_2()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .cursor_pointer()
                                    .hover(|d| d.bg(self.tinted()))
                                    .when(index == selected, |d| {
                                        d.bg(self.tinted()).border_color(accent)
                                    })
                                    .child(
                                        div()
                                            .flex()
                                            .justify_between()
                                            .items_center()
                                            .child(self.caption(format!("{:02}", index + 1)))
                                            .child(
                                                div()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .child(format!("{} °C", node.temperature_c)),
                                            ),
                                    )
                                    .child(self.caption(format!("{} RPM", node.speed_rpm)))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.selected_node = index;
                                        cx.notify();
                                    }))
                            })),
                    )
                    .when_some(curve.get(selected), |d, node| {
                        d.child(
                            div()
                                .mt_2()
                                .flex()
                                .flex_wrap()
                                .gap_4()
                                .items_center()
                                .justify_between()
                                .child(self.heading(&format!("节点 {}", selected + 1)))
                                .children(
                                    [
                                        (true, format!("{} °C", node.temperature_c)),
                                        (false, format!("{} RPM", node.speed_rpm)),
                                    ]
                                    .into_iter()
                                    .map(|(temp, value)| {
                                        let button = |sign: i16, cx: &mut Context<Self>| {
                                            self.step_button(
                                                &format!("fan-{temp}-{sign}"),
                                                if sign > 0 { "+" } else { "−" },
                                                move |this, cx| {
                                                    this.adjust_fan_point(
                                                        selected,
                                                        if temp { sign } else { 0 },
                                                        if temp { 0 } else { sign * 100 },
                                                        cx,
                                                    )
                                                },
                                                cx,
                                            )
                                        };
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(button(-1, cx))
                                            .child(div().w_20().text_center().child(value))
                                            .child(button(1, cx))
                                    }),
                                )
                                .child(self.step_button(
                                    "fan-remove",
                                    "删除节点",
                                    move |this, cx| this.remove_fan_point(selected, cx),
                                    cx,
                                )),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(self.step_button("fan-point-add", "添加节点", Self::add_fan_point, cx))
                    .child(self.step_button(
                        "fan-curve-reset",
                        "恢复默认曲线",
                        Self::reset_fan_curve,
                        cx,
                    ))
                    .child(div().flex_1())
                    .child(self.primary_button(
                        "fan-curve-save",
                        "保存曲线",
                        Self::save_fan_config,
                        cx,
                    )),
            )
            .child(
                self.panel()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(self.step_button(
                        "fan-service-toggle",
                        if service_running {
                            "停止自动风扇控制"
                        } else {
                            "启动自动风扇控制"
                        },
                        |this, cx| {
                            if crate::modules::fan_control::is_running() {
                                this.run_hardware_action(
                                    "停止自动风扇控制",
                                    crate::modules::fan_control::stop,
                                    cx,
                                );
                            } else {
                                let config = this.config.fan.clone();
                                this.run_hardware_action(
                                    "启动自动风扇控制",
                                    move || crate::modules::fan_control::start(config),
                                    cx,
                                );
                            }
                        },
                        cx,
                    ))
                    .child(
                        div()
                            .text_color(self.muted_text_color())
                            .child(service_status),
                    ),
            )
            .child(self.caption("自动控制每秒根据温度调整转速，启动需要管理员权限。"))
    }

    fn gpu_frequency_rows(&self, advanced: bool, cx: &mut Context<Self>) -> gpui::Div {
        div().flex().flex_col().gap_2().children(
            [
                (
                    "核心频率下限",
                    self.config.gpu.core_clock_mhz as i32,
                    50,
                    true,
                    false,
                ),
                (
                    "显存频率下限",
                    self.config.gpu.memory_clock_mhz as i32,
                    100,
                    false,
                    false,
                ),
                (
                    "核心偏移",
                    self.config.gpu.core_clock_offset_mhz,
                    25,
                    true,
                    true,
                ),
                (
                    "显存偏移",
                    self.config.gpu.memory_clock_offset_mhz,
                    50,
                    false,
                    true,
                ),
            ]
            .into_iter()
            .filter(|item| item.4 == advanced)
            .map(|(name, val, step, core, offset)| {
                let range_hint = if offset {
                    None
                } else if core {
                    Some(format!(
                        "范围 {}–{} MHz",
                        self.gpu_clock_ranges.core_min_mhz, self.gpu_clock_ranges.core_max_mhz
                    ))
                } else {
                    Some(format!(
                        "范围 {}–{} MHz",
                        self.gpu_clock_ranges.memory_min_mhz, self.gpu_clock_ranges.memory_max_mhz
                    ))
                };
                self.cell()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .child(name)
                            .when_some(range_hint, |d, hint| d.child(self.caption(hint))),
                    )
                    .child(format!("{val} MHz"))
                    .children([-step, step].into_iter().map(|delta| {
                        let id = format!("gpu-{name}-{delta}");
                        let label = format!("{delta:+}");
                        if offset {
                            self.gpu_offset_button(&id, &label, delta, core, cx)
                                .into_any_element()
                        } else {
                            self.gpu_adjust_button(&id, &label, delta, core, cx)
                                .into_any_element()
                        }
                    }))
            }),
        )
    }

    fn gpu_page(&mut self, available: f32, cx: &mut Context<Self>) -> impl IntoElement {
        if self.sections.current(Page::Gpu) == Some(Section::Tuning) {
            return self.gpu_tuning_page(available, cx);
        }
        let telemetry = self.telemetry.as_ref();

        let metrics = [
            (
                "GPU 使用率",
                format_percent(telemetry.and_then(|value| value.gpu_usage_percent)),
                100.0,
                self.accent_color(),
                0,
            ),
            (
                "显存使用率",
                format_percent(telemetry.and_then(|value| value.gpu_memory_usage_percent)),
                100.0,
                self.chart_secondary_color(),
                1,
            ),
            (
                "核心频率",
                format_mhz(telemetry.and_then(|value| value.gpu_core_clock_mhz)),
                3000.0,
                self.accent_color(),
                2,
            ),
            (
                "显存频率",
                format_mhz(telemetry.and_then(|value| value.gpu_memory_clock_mhz)),
                16000.0,
                self.chart_secondary_color(),
                3,
            ),
            (
                "GPU 温度",
                format_celsius(telemetry.and_then(|value| value.gpu_temperature_c)),
                110.0,
                self.accent_color(),
                4,
            ),
            (
                "风扇转速",
                format_rpm(telemetry.and_then(|value| value.gpu_fan_rpm)),
                6800.0,
                self.chart_secondary_color(),
                5,
            ),
        ];
        let wide = available >= 840.;
        let controls = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                self.panel()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .items_center()
                            .justify_between()
                            .child(self.heading(&format!(
                                "NVIDIA 显卡 · GPU {}",
                                self.config.gpu.selected_device_index
                            )))
                            .child(self.step_button(
                                "gpu-device-info",
                                "刷新设备信息",
                                Self::refresh_gpu_device_info,
                                cx,
                            )),
                    )
                    .child(if self.gpu_devices_loading {
                        "正在读取 NVIDIA 显卡列表…"
                    } else if self.gpu_devices.is_empty() {
                        "未检测到显卡，请检查驱动或刷新设备。"
                    } else {
                        "选择要监控和调整的设备"
                    })
                    .child(div().flex().flex_wrap().gap_2().children(
                        (0..self.gpu_devices.len()).map(|position| {
                            let index = position as u32;
                            let device_name = self.gpu_devices[position]
                                .split(',')
                                .next()
                                .unwrap_or("NVIDIA GPU")
                                .trim()
                                .to_owned();
                            div()
                                .id(format!("gpu-device-{index}"))
                                .px_3()
                                .py_2()
                                .rounded(px(9.))
                                .border_1()
                                .border_color(self.border_color())
                                .bg(if self.config.gpu.selected_device_index == index {
                                    self.tinted()
                                } else {
                                    self.sidebar_color()
                                })
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.config.gpu.selected_device_index = index;
                                    this.telemetry_sampler.set_gpu_index(index);
                                    let _ = this.config.save();
                                    this.notice = Some(format!(
                                        "已选择 NVIDIA GPU {index}；频率写入将针对该设备"
                                    ));
                                    this.refresh_gpu_curve_status(cx);
                                    this.refresh_gpu_clock_ranges(index, cx);
                                    cx.notify();
                                }))
                                .child(format!("GPU {index}: {device_name}"))
                        }),
                    )),
            )
            .child(
                self.panel()
                    .gap_2()
                    .child(self.heading("设备图形模式"))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child({
                                let active = self.gpu_mode_selected == Some(0);
                                div()
                                    .id("gpu-hybrid-mode")
                                    .px_4()
                                    .py_2()
                                    .rounded(px(9.))
                                    .cursor_pointer()
                                    .when(active, |d| {
                                        d.bg(self.accent_color()).text_color(self.on_accent())
                                    })
                                    .when(!active, |d| {
                                        d.bg(self.sidebar_color())
                                            .border_1()
                                            .border_color(self.border_color())
                                            .hover(|h| h.bg(self.tinted()))
                                    })
                                    .when(self.hardware_action_pending, |this| this.opacity(0.5))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.gpu_mode_selected = Some(0);
                                        this.run_hardware_action(
                                            "切换混合显卡模式",
                                            || crate::modules::oem::set_gpu_mode(0),
                                            cx,
                                        )
                                    }))
                                    .child("混合模式")
                            })
                            .child({
                                let active = self.gpu_mode_selected == Some(1);
                                div()
                                    .id("gpu-discrete-mode")
                                    .px_4()
                                    .py_2()
                                    .rounded(px(9.))
                                    .cursor_pointer()
                                    .when(active, |d| {
                                        d.bg(self.accent_color()).text_color(self.on_accent())
                                    })
                                    .when(!active, |d| {
                                        d.border_1()
                                            .border_color(self.border_color())
                                            .bg(self.sidebar_color())
                                            .hover(|h| h.bg(self.tinted()))
                                    })
                                    .when(self.hardware_action_pending, |this| this.opacity(0.5))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.gpu_mode_selected = Some(1);
                                        this.run_hardware_action(
                                            "切换独显直连模式",
                                            || crate::modules::oem::set_gpu_mode(1),
                                            cx,
                                        )
                                    }))
                                    .child("独显直连")
                            }),
                    ),
            )
            .child(
                self.panel()
                    .gap_2()
                    .child(self.heading("NVIDIA 频率控制"))
                    .child(self.gpu_frequency_rows(false, cx))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(self.gpu_action_button(
                                "gpu-apply-core",
                                "应用核心下限",
                                |this, cx| {
                                    let value = this.config.gpu.core_clock_mhz;
                                    this.run_hardware_action(
                                        "应用 GPU 核心频率下限",
                                        {
                                            let index = this.config.gpu.selected_device_index;
                                            move || {
                                                crate::modules::nvidia_control::lock_gpu_clock(
                                                    index, value, None,
                                                )
                                            }
                                        },
                                        cx,
                                    );
                                },
                                cx,
                            ))
                            .child(self.gpu_action_button(
                                "gpu-apply-memory",
                                "应用显存下限",
                                |this, cx| {
                                    let value = this.config.gpu.memory_clock_mhz;
                                    this.run_hardware_action(
                                        "应用显存下限",
                                        {
                                            let index = this.config.gpu.selected_device_index;
                                            move || {
                                                crate::modules::nvidia_control::lock_memory_clock(
                                                    index, value, None,
                                                )
                                            }
                                        },
                                        cx,
                                    );
                                },
                                cx,
                            ))
                            .child(self.gpu_action_button(
                                "gpu-reset-clocks",
                                "恢复默认频率",
                                |this, cx| {
                                    this.run_hardware_action(
                                        "恢复 GPU 默认频率",
                                        {
                                            let index = this.config.gpu.selected_device_index;
                                            move || crate::modules::nvidia_control::reset_all(index)
                                        },
                                        cx,
                                    );
                                },
                                cx,
                            )),
                    )
                    .child(self.config_toggle(
                        "gpu-boot-auto-apply",
                        "开机自动应用显卡设置",
                        self.config.startup.advanced_gpu,
                        "startup.advanced_gpu",
                        cx,
                    ))
                    .when_some(self.gpu_device_info.clone(), |d, info| {
                        d.child(self.caption(info))
                    }),
            );
        let readings =
            self.panel()
                .child(self.heading("实时监控"))
                .child(
                    div()
                        .grid()
                        .grid_cols(if wide || available < 680. { 2 } else { 3 })
                        .gap_2()
                        .children(metrics.into_iter().map(
                            |(title, value, scale, color, index)| {
                                let history: Vec<_> = self
                                    .gpu_telemetry_history
                                    .iter()
                                    .map(|point| point[index])
                                    .collect();
                                self.cell()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(self.muted_text_color())
                                            .child(title),
                                    )
                                    .child(div().text_lg().child(value))
                                    .child(
                                        canvas(
                                            move |_, _, _| {},
                                            move |bounds, _, window, _| {
                                                paint_sparkline(
                                                    bounds, &history, scale, color, window,
                                                );
                                            },
                                        )
                                        .h(px(48.0))
                                        .w_full(),
                                    )
                            },
                        )),
                )
                .child(
                    div()
                        .grid()
                        .grid_cols(2)
                        .gap_2()
                        .child(self.cell().child(format!(
                            "功耗   {}",
                            format_watts(telemetry.and_then(|v| v.gpu_power_watts))
                        )))
                        .child(self.cell().child(format!(
                            "风扇占空比   {}",
                            format_percent(telemetry.and_then(|v| v.gpu_fan_percent))
                        ))),
                )
                .child(
                    div().text_xs().text_color(self.muted_text_color()).child(
                        telemetry
                            .map(|v| v.gpu_status.clone())
                            .unwrap_or_else(|| "等待读数…".into()),
                    ),
                );
        div()
            .flex()
            .gap_4()
            .when(!wide, |d| d.flex_col())
            .child(controls.when(wide, |d| d.w(gpui::relative(0.52))))
            .child(readings.when(wide, |d| d.flex_1()))
    }

    fn gpu_tuning_page(&self, available: f32, cx: &mut Context<Self>) -> gpui::Div {
        let actions = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(self.gpu_action_button(
                "gpu-curve-apply-offsets",
                "应用偏移",
                Self::apply_gpu_offsets,
                cx,
            ))
            .child(self.gpu_action_button(
                "gpu-curve-reset",
                "重置曲线与偏移",
                Self::reset_gpu_curve,
                cx,
            ));
        let offsets = self
            .panel()
            .gap_2()
            .child(self.section_label(
                Icon::Gpu,
                &format!("GPU {} · 高级偏移", self.config.gpu.selected_device_index),
            ))
            .child(self.gpu_frequency_rows(true, cx))
            .child(self.config_toggle(
                "gpu-boot-use-advanced-offsets",
                "开机应用优先使用高级偏移",
                self.config.startup.gpu_use_advanced_offsets,
                "startup.gpu_use_advanced_offsets",
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(self.caption("调整会自动保存，点击应用后写入所选显卡。"))
                    .child(actions),
            );
        let mut curve = self
            .panel()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .justify_between()
                    .child(self.section_label(Icon::Curve, "电压与频率曲线"))
                    .child(self.gpu_action_button(
                        "gpu-curve-refresh",
                        if self.gpu_curve_loading {
                            "读取中…"
                        } else {
                            "读取曲线状态"
                        },
                        Self::refresh_gpu_curve_status,
                        cx,
                    )),
            )
            .child(self.caption(self.gpu_curve_message.clone()));
        if let Some(status) = self.gpu_curve_status.as_ref() {
            let metrics = [
                (
                    "当前核心偏移",
                    status.core_offset_mhz,
                    format!(
                        "{} 至 {} MHz",
                        status.core_offset_min_mhz, status.core_offset_max_mhz
                    ),
                ),
                (
                    "当前显存偏移",
                    status.memory_offset_mhz,
                    format!(
                        "{} 至 {} MHz",
                        status.memory_offset_min_mhz, status.memory_offset_max_mhz
                    ),
                ),
                (
                    "出厂显存频率",
                    status.base_memory_clock_mhz,
                    format!("{} 个曲线锚点", status.points.len()),
                ),
            ];
            curve = curve.child(
                div()
                    .grid()
                    .grid_cols(if available >= 520. { 3 } else { 1 })
                    .gap_2()
                    .children(metrics.into_iter().map(|(label, value, detail)| {
                        self.cell()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(self.caption(label))
                            .child(self.heading(&format!("{value} MHz")))
                            .child(self.caption(detail))
                    })),
            );
            if status.supported {
                let points = status.points.clone();
                let accent = self.accent_color();
                let grid = self.border_color();
                let point = status
                    .operating_point
                    .as_ref()
                    .map(|p| format!("估算工作点：{} mV · {} MHz", p.millivolts, p.megahertz))
                    .unwrap_or_else(|| "暂无稳定的工作点读数".into());
                curve = curve
                    .child(
                        canvas(
                            |_, _, _| {},
                            move |bounds, _, window, _| {
                                paint_vf_curve(bounds, &points, accent, grid, window)
                            },
                        )
                        .h(px(144.))
                        .w_full(),
                    )
                    .child(self.caption(point));
            }
        }
        let voltage = self
            .panel()
            .flex_row()
            .flex_wrap()
            .justify_between()
            .items_center()
            .child(self.section_label(Icon::Bolt, "核心电压"))
            .child(self.gpu_action_button(
                "gpu-nvapi-voltage-boost",
                "提升核心电压 5%",
                |this, cx| {
                    let index = this.config.gpu.selected_device_index;
                    this.run_hardware_action(
                        "应用 NVAPI 核心电压提升",
                        move || crate::modules::nvapi::set_voltage_boost_percent(index, 5),
                        cx,
                    )
                },
                cx,
            ));
        self.section_stack()
            .child(offsets)
            .child(curve)
            .child(voltage)
    }

    fn gpu_adjust_button(
        &self,
        id: &str,
        label: &str,
        delta: i32,
        core: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(id.to_owned())
            .px_3()
            .py_2()
            .rounded(px(9.))
            .border_1()
            .border_color(self.border_color())
            .bg(self.sidebar_color())
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                if core {
                    let max = this.gpu_clock_ranges.core_max_mhz as i32;
                    this.config.gpu.core_clock_mhz =
                        (this.config.gpu.core_clock_mhz as i32 + delta).clamp(0, max) as u32;
                } else {
                    let max = this.gpu_clock_ranges.memory_max_mhz as i32;
                    this.config.gpu.memory_clock_mhz =
                        (this.config.gpu.memory_clock_mhz as i32 + delta).clamp(0, max) as u32;
                }
                let _ = this.config.save();
                cx.notify();
            }))
            .child(label.to_owned())
    }

    fn gpu_action_button(
        &self,
        id: &str,
        label: &str,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let primary = matches!(
            id,
            "gpu-curve-apply-offsets" | "gpu-apply-core" | "gpu-apply-memory"
        );
        div()
            .id(id.to_owned())
            .px_3()
            .py_2()
            .rounded(px(9.))
            .border_1()
            .border_color(self.border_color())
            .bg(self.sidebar_color())
            .when(primary, |d| {
                d.bg(self.accent_color()).text_color(self.on_accent())
            })
            .hover(|d| {
                if primary {
                    d.opacity(0.9)
                } else {
                    d.bg(self.tinted())
                }
            })
            .cursor_pointer()
            .when(self.hardware_action_pending, |this| this.opacity(0.5))
            .on_click(cx.listener(move |this, _, _, cx| action(this, cx)))
            .child(label.to_owned())
    }

    fn gpu_offset_button(
        &self,
        id: &str,
        label: &str,
        delta: i32,
        core: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(id.to_owned())
            .px_3()
            .py_2()
            .rounded(px(9.))
            .border_1()
            .border_color(self.border_color())
            .bg(self.sidebar_color())
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                if core {
                    this.config.gpu.core_clock_offset_mhz =
                        (this.config.gpu.core_clock_offset_mhz + delta).clamp(-1000, 1000);
                } else {
                    this.config.gpu.memory_clock_offset_mhz =
                        (this.config.gpu.memory_clock_offset_mhz + delta).clamp(-2000, 2000);
                }
                let _ = this.config.save();
                this.notice =
                    Some("GPU 高级偏移已保存；点击“应用已保存的高级偏移”后写入显卡".into());
                cx.notify();
            }))
            .child(label.to_owned())
    }

    fn keyboard_page(&mut self, available: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let presets = [
            ("紫色", 138, 43, 226),
            ("冰蓝", 0, 240, 255),
            ("极光绿", 0, 255, 102),
            ("红色", 255, 51, 102),
            ("黄色", 255, 204, 0),
            ("白色", 255, 255, 255),
        ];
        let running = crate::modules::keyboard_gradient::is_running();
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.page_title(
                "键盘",
                "选择 RGB 颜色预设、调整灯光亮度，并配置全局功能快捷键。",
            ))
            .child(
                self.panel()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(self.section_label(Icon::Color, "颜色预设"))
                            .child(self.step_button(
                                "keyboard-color-custom",
                                "自定义颜色",
                                Self::pick_keyboard_color,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .grid()
                            .grid_cols(if available >= 720. { 6 } else { 3 })
                            .gap_2()
                            .children(presets.into_iter().map(|(label, red, green, blue)| {
                                let selected = self.selected_kb_color.as_deref() == Some(label);
                                div()
                                    .id(format!("keyboard-color-{label}"))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .gap_2()
                                    .hover(|d| d.bg(self.tinted()))
                                    .child(
                                        div()
                                            .size(px(16.))
                                            .rounded_full()
                                            .border_1()
                                            .border_color(self.border_color())
                                            .bg(rgb((u32::from(red) << 16)
                                                | (u32::from(green) << 8)
                                                | u32::from(blue))),
                                    )
                                    .px_3()
                                    .py_2()
                                    .rounded(px(9.))
                                    .border_1()
                                    .border_color(if selected {
                                        self.accent_color()
                                    } else {
                                        self.border_color()
                                    })
                                    .bg(if selected {
                                        self.tinted()
                                    } else {
                                        self.sidebar_color()
                                    })
                                    .cursor_pointer()
                                    .when(self.hardware_action_pending, |this| this.opacity(0.5))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.selected_kb_color = Some(label.to_owned());
                                        this.run_hardware_action(
                                            &format!("应用键盘{label}"),
                                            move || {
                                                crate::modules::oem::set_keyboard_color(
                                                    red, green, blue,
                                                )
                                            },
                                            cx,
                                        )
                                    }))
                                    .child(label)
                            })),
                    ),
            )
            .child(
                self.panel()
                    .child(self.section_label(Icon::Keys, "背光亮度"))
                    .child(
                        div()
                            .grid()
                            .grid_cols(4)
                            .gap_2()
                            .children((0_u8..=3).map(|level| {
                                let selected = self.selected_kb_brightness == Some(level);
                                div()
                                    .id(format!("keyboard-brightness-{level}"))
                                    .text_center()
                                    .hover(|d| d.bg(self.tinted()))
                                    .px_3()
                                    .py_2()
                                    .rounded(px(9.))
                                    .cursor_pointer()
                                    .when(selected, |d| {
                                        d.bg(self.accent_color()).text_color(self.on_accent())
                                    })
                                    .when(!selected, |d| {
                                        d.border_1()
                                            .border_color(self.border_color())
                                            .bg(self.sidebar_color())
                                    })
                                    .when(self.hardware_action_pending, |this| this.opacity(0.5))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.apply_keyboard_brightness(level, cx)
                                    }))
                                    .child(format!("档位 {level}"))
                            })),
                    ),
            )
            .child(
                self.panel()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(self.section_label(Icon::Pulse, "键盘渐变"))
                            .child(self.caption(if running {
                                "正在循环切换颜色"
                            } else {
                                "可在设置的启动选项中开启自动渐变"
                            })),
                    )
                    .child(
                        self.cell()
                            .id("keyboard-gradient-toggle")
                            .cursor_pointer()
                            .hover(|d| d.bg(self.tinted()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if crate::modules::keyboard_gradient::is_running() {
                                    this.run_hardware_action(
                                        "停止键盘渐变",
                                        crate::modules::keyboard_gradient::stop,
                                        cx,
                                    );
                                } else {
                                    this.run_hardware_action(
                                        "启动键盘渐变",
                                        || crate::modules::keyboard_gradient::start((138, 43, 226)),
                                        cx,
                                    );
                                }
                            }))
                            .child(if running {
                                "停止渐变"
                            } else {
                                "启动渐变"
                            }),
                    ),
            )
            .child(self.hotkeys_panel(cx))
    }

    /// 功能快捷键面板：每个动作一行，支持自定义组合键录制与清除。
    fn hotkeys_panel(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let mut rows = Vec::new();
        for event in crate::modules::hotkeys::all_events() {
            rows.push(self.hotkey_row(event, cx));
        }
        self.panel()
            .child(self.section_label(Icon::Keys, "功能快捷键"))
            .child(self.caption(
                "全局热键在系统任意界面生效；组合键需包含 Ctrl、Alt 或 Win 修饰键。每个功能可绑定多个组合键：点「+ 添加快捷键」追加录制，绑定 chip 上的 × 可单独移除。空闲时零开销（消息窗口等待，不轮询）。",
            ))
            .children(rows)
    }

    fn hotkey_row(
        &mut self,
        event: crate::modules::hotkeys::HotkeyEvent,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let capturing = self
            .hotkey_capture
            .as_ref()
            .map(|(target, _)| *target == event)
            .unwrap_or(false);
        let action_id = event.id().to_owned();
        let chips = self.hotkey_binding_chips(event);
        let has_bindings = !chips.is_empty();
        let mut row = self.setting_row(Icon::Keys, event.label(), event.desc());
        if capturing {
            let focus = self
                .hotkey_capture
                .as_ref()
                .map(|(_, focus)| focus.clone())
                .unwrap_or_else(|| cx.focus_handle());
            row = row.child(
                div()
                    .id("hotkey-capture-pill")
                    .occlude()
                    .track_focus(&focus)
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                        if this.handle_hotkey_capture_key(event, cx) {
                            cx.stop_propagation();
                        }
                    }))
                    .px_3()
                    .py_1()
                    .rounded(px(9.))
                    .border_1()
                    .border_color(self.accent_color())
                    .bg(self.tinted())
                    .text_color(self.accent_color())
                    .child("按下新组合键…（Esc 取消）"),
            );
        } else {
            let mut controls = div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_end()
                .gap_2();
            if chips.is_empty() {
                controls = controls.child(self.caption("未设置"));
            } else {
                for (text, mods, key) in chips {
                    let clear_id = action_id.clone();
                    controls = controls.child(
                        div()
                            .flex()
                            .items_center()
                            .px_2()
                            .py_1()
                            .rounded(px(9.))
                            .border_1()
                            .border_color(self.border_color())
                            .bg(self.sidebar_color())
                            .text_xs()
                            .child(text)
                            .child(
                                div()
                                    .id(format!("hotkey-del-{action_id}-{mods}-{key}"))
                                    .px_1()
                                    .cursor_pointer()
                                    .text_color(self.muted_text_color())
                                    .hover(|d| d.text_color(rgb(0xF87171)))
                                    .child("×")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.config.hotkeys.retain(|binding| {
                                            !(binding.action == clear_id
                                                && binding.modifiers == mods
                                                && binding.key == key)
                                        });
                                        let _ = this.config.save();
                                        this.apply_hotkey_bindings(cx);
                                    })),
                            ),
                    );
                }
            }
            let add_label = if has_bindings {
                "+ 添加快捷键"
            } else {
                "设置快捷键"
            };
            controls = controls.child(
                div()
                    .id(format!("hotkey-set-{action_id}"))
                    .px_3()
                    .py_1()
                    .rounded(px(9.))
                    .border_1()
                    .border_color(self.border_color())
                    .bg(self.sidebar_color())
                    .cursor_pointer()
                    .hover(|d| d.bg(self.tinted()))
                    .child(add_label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.begin_hotkey_capture(event, window, cx)
                    })),
            );
            row = row.child(controls);
        }
        row
    }

    fn pick_keyboard_color(&mut self, cx: &mut Context<Self>) {
        if self.native_dialog_open {
            return;
        }
        self.native_dialog_open = true;
        let hwnd = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow().0 };
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(native_dialogs::pick_color(None, hwnd));
        });
        cx.spawn(async move |this, cx| {
            let result = receiver.await;
            let _ = this.update(cx, |this, cx| {
                this.native_dialog_open = false;
                match result {
                    Ok(Ok(Some([r, g, b]))) => {
                        this.run_hardware_action(
                            "应用自定义键盘颜色",
                            move || crate::modules::oem::set_keyboard_color(r, g, b),
                            cx,
                        );
                    }
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) => {
                        this.notice = Some(format!("无法打开颜色选择器：{error}"));
                        cx.notify();
                    }
                    Err(_) => {
                        this.notice = Some("颜色选择器任务中断".into());
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn general_page(&mut self, available: f32, cx: &mut Context<Self>) -> impl IntoElement {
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
            .child(self.page_title("常规设置", "设备快捷开关。"))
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

    fn toggle_config_bool(&mut self, field: &'static str, cx: &mut Context<Self>) {
        if field == "startup.auto_start" {
            let enabled = !self.config.startup.auto_start;
            self.notice = match crate::modules::autostart::set_enabled(enabled) {
                Ok(()) => {
                    self.config.startup.auto_start = enabled;
                    Some(if enabled {
                        "已启用开机自动启动".into()
                    } else {
                        "已禁用开机自动启动".into()
                    })
                }
                Err(error) => Some(error),
            };
            let _ = self.config.save();
            cx.notify();
            return;
        }
        match field {
            "osd.enabled" => self.config.osd.enabled = !self.config.osd.enabled,
            "osd.show_volume" => self.config.osd.show_volume = !self.config.osd.show_volume,
            "osd.show_lock_keys" => {
                self.config.osd.show_lock_keys = !self.config.osd.show_lock_keys
            }
            "osd.show_keyboard_backlight" => {
                self.config.osd.show_keyboard_backlight = !self.config.osd.show_keyboard_backlight
            }
            "osd.show_performance_mode" => {
                self.config.osd.show_performance_mode = !self.config.osd.show_performance_mode
            }
            "osd.show_perf_telemetry" => {
                self.config.osd.show_perf_telemetry = !self.config.osd.show_perf_telemetry
            }
            "osd.show_fn_lock" => self.config.osd.show_fn_lock = !self.config.osd.show_fn_lock,
            "osd.show_touchpad" => self.config.osd.show_touchpad = !self.config.osd.show_touchpad,
            "osd.show_media" => self.config.osd.show_media = !self.config.osd.show_media,
            "osd.suppress_native_volume_osd" => {
                self.config.osd.suppress_native_volume_osd =
                    !self.config.osd.suppress_native_volume_osd
            }
            "fan.merge_curves" => {
                self.config.fan.merge_curves = !self.config.fan.merge_curves;
                crate::modules::fan_control::update_config(self.config.fan.clone());
            }
            "startup.boot_minimized" => {
                self.config.startup.boot_minimized = !self.config.startup.boot_minimized
            }
            "startup.advanced_fan" => {
                self.config.startup.advanced_fan = !self.config.startup.advanced_fan
            }
            "startup.advanced_cpu" => {
                self.config.startup.advanced_cpu = !self.config.startup.advanced_cpu
            }
            "startup.advanced_gpu" => {
                self.config.startup.advanced_gpu = !self.config.startup.advanced_gpu
            }
            "startup.smu_curve_all" => {
                self.config.startup.smu_curve_all = !self.config.startup.smu_curve_all
            }
            "startup.smu_curve_per_core" => {
                self.config.startup.smu_curve_per_core = !self.config.startup.smu_curve_per_core
            }
            "startup.keyboard_gradient" => {
                self.config.startup.keyboard_gradient = !self.config.startup.keyboard_gradient;
                let result = if self.config.startup.keyboard_gradient {
                    crate::modules::keyboard_gradient::start((138, 43, 226))
                } else {
                    crate::modules::keyboard_gradient::stop()
                };
                if let Err(error) = result {
                    self.notice = Some(error);
                }
            }
            "startup.cpu_curve_optimizer_per_core" => {
                self.config.startup.cpu_curve_optimizer_per_core =
                    !self.config.startup.cpu_curve_optimizer_per_core
            }
            "startup.gpu_use_advanced_offsets" => {
                self.config.startup.gpu_use_advanced_offsets =
                    !self.config.startup.gpu_use_advanced_offsets
            }
            _ => return,
        }
        crate::modules::keyboard_hook::set_volume_suppression(
            !self.extreme_performance
                && self.config.osd.enabled
                && self.config.osd.suppress_native_volume_osd,
        );
        self.notice = match self.config.save() {
            Ok(()) => Some("设置已保存".into()),
            Err(error) => Some(format!("保存设置失败：{error}")),
        };
        cx.notify();
    }

    fn config_toggle(
        &self,
        id: &str,
        title: &str,
        enabled: bool,
        field: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        self.cell()
            .id(id.to_owned())
            .min_h(px(48.))
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .cursor_pointer()
            .hover(|d| d.bg(self.tinted()))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_config_bool(field, cx)))
            .child(title.to_owned())
            .child(self.switch(enabled))
    }

    fn adjust_osd_value(&mut self, field: &'static str, delta: i32, cx: &mut Context<Self>) {
        match field {
            "custom_x" => {
                self.config.osd.custom_x =
                    (self.config.osd.custom_x as i32 + delta).clamp(0, 100) as u8
            }
            "custom_y" => {
                self.config.osd.custom_y =
                    (self.config.osd.custom_y as i32 + delta).clamp(0, 100) as u8
            }
            "animation_ms" => {
                self.config.osd.animation_ms =
                    (self.config.osd.animation_ms as i32 + delta).clamp(200, 3000) as u32
            }
            "duration_ms" => {
                self.config.osd.duration_ms =
                    (self.config.osd.duration_ms as i32 + delta).clamp(500, 5000) as u32
            }
            "poll_interval_ms" => {
                self.config.osd.poll_interval_ms =
                    (self.config.osd.poll_interval_ms as i32 + delta).clamp(500, 5000) as u32
            }
            "opacity" => {
                self.config.osd.opacity =
                    (self.config.osd.opacity as i32 + delta).clamp(30, 100) as u8
            }
            "scale" => {
                self.config.osd.scale = (self.config.osd.scale as i32 + delta).clamp(60, 200) as u8
            }
            _ => return,
        }
        let _ = self.config.save();
        cx.notify();
    }

    fn set_osd_position(&mut self, position: &'static str, cx: &mut Context<Self>) {
        self.config.osd.position = position.into();
        let _ = self.config.save();
        cx.notify();
    }

    fn osd_value_row(
        &self,
        id: &'static str,
        title: &'static str,
        value: String,
        step: i32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        self.cell()
            .flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .justify_between()
            .child(title)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.step_button(
                        &format!("{id}-down"),
                        "−",
                        move |this, cx| this.adjust_osd_value(id, -step, cx),
                        cx,
                    ))
                    .child(value)
                    .child(self.step_button(
                        &format!("{id}-up"),
                        "+",
                        move |this, cx| this.adjust_osd_value(id, step, cx),
                        cx,
                    )),
            )
    }

    /// 恢复 Windows 11 原生默认外观：保持当前深浅色模式，重置为 Win11 配色 + 云母。
    fn restore_default_appearance(&mut self, cx: &mut Context<Self>) {
        let mode: &'static str = match self.config.appearance.theme.as_str() {
            "light" => "light",
            "system" => "system",
            _ => "dark",
        };
        self.apply_win11_native(mode, cx);
    }

    /// Windows 11 原生风三档：浅色（内置浅色盘）、深色（写入 Win11 深色盘）、
    /// 跟随系统（浅色用内置盘、深色用写入的深色盘，随 Windows 深浅色自动切换）。
    /// 深色盘对齐 Argus 观感：深灰背景 + 略浅卡片 + 发丝描边。
    fn apply_win11_native(&mut self, mode: &'static str, cx: &mut Context<Self>) {
        let preset = brand::preset_by_key("win11");
        let appearance = &mut self.config.appearance;
        appearance.theme = mode.into();
        appearance.preset = preset.key.into();
        appearance.accent_color = if mode == "light" { "#0067C0" } else { "#4CC2FF" }.into();
        appearance.background_color = "#1F1F1F".into();
        appearance.sidebar_color = "#1A1A1A".into();
        appearance.panel_color = "#2B2B2B".into();
        appearance.text_color = "#FFFFFF".into();
        appearance.muted_text_color = "#9D9D9D".into();
        appearance.background_opacity = preset.opacity;
        appearance.set_material(BackdropMaterial::Mica);
        appearance.background_tint = BackgroundTint::Default;
        appearance.background_image = None;
        appearance.hero_image = None;
        self.reset_hero_colors();
        if mode == "system" {
            self.system_theme_light = crate::modules::system_info::system_prefers_light_theme();
        }
        self.save_appearance(cx);
        self.notice = Some(match mode {
            "system" => "Windows 11 原生风（跟随系统）已应用：随 Windows 深浅色自动切换".into(),
            "dark" => "Windows 11 原生风深色已应用：深色卡片 + 无壁纸 + Mica 材质".into(),
            _ => "Windows 11 原生风浅色已应用：浅色卡片 + 无壁纸 + Mica 材质".into(),
        });
        cx.notify();
    }

    fn reset_hero_colors(&mut self) {
        let appearance = &mut self.config.appearance;
        appearance.hero_cpu_color.clear();
        appearance.hero_gpu_color.clear();
        appearance.hero_mode_color.clear();
        appearance.hero_title_color.clear();
    }

    fn apply_custom_theme(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(pack) = self.theme_packs.iter().find(|pack| pack.id == id).cloned() else {
            self.notice = Some(format!("未找到主题包：{id}"));
            cx.notify();
            return;
        };
        let appearance = &mut self.config.appearance;
        appearance.theme = "custom".into();
        appearance.preset = format!("custom:{}", pack.id);
        appearance.accent_color = pack.accent_color;
        appearance.background_color = pack.background_color;
        appearance.sidebar_color = pack.sidebar_color;
        appearance.panel_color = pack.panel_color;
        appearance.text_color = pack.text_color;
        appearance.muted_text_color = pack.muted_text_color;
        appearance.background_opacity = pack.background_opacity;
        appearance.background_image = pack.background_image;
        appearance.hero_image = pack.hero_image;
        appearance.hero_cpu_color = pack.hero_cpu_color;
        appearance.hero_gpu_color = pack.hero_gpu_color;
        appearance.hero_mode_color = pack.hero_mode_color;
        appearance.hero_title_color = pack.hero_title_color;
        self.save_appearance(cx);
    }

    fn reload_theme_packs(&mut self, cx: &mut Context<Self>) {
        theme::ensure_theme_template();
        self.theme_packs = theme::load_theme_packs();
        self.notice = Some(format!("已加载 {} 个自定义主题包", self.theme_packs.len()));
        cx.notify();
    }

    fn open_smu_input(
        &mut self,
        target: SmuInputTarget,
        current_value: i32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .smu_input
            .as_ref()
            .is_some_and(|ed| ed.target != target)
        {
            self.commit_smu_input(cx);
        }
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.smu_input = Some(SmuNumberEditor {
            target,
            buffer: current_value.to_string(),
            replace_on_type: true,
            focus,
        });
        cx.notify();
    }

    fn is_smu_input_active(&self, target: SmuInputTarget) -> bool {
        self.smu_input
            .as_ref()
            .is_some_and(|ed| ed.target == target)
    }

    fn smu_input_display(&self, target: SmuInputTarget) -> Option<String> {
        let ed = self.smu_input.as_ref()?;
        if ed.target != target {
            return None;
        }
        Some(if ed.buffer.is_empty() {
            "|".to_owned()
        } else {
            format!("{}|", ed.buffer)
        })
    }

    fn smu_input_allows_negative(target: SmuInputTarget) -> bool {
        match target {
            SmuInputTarget::Limit(index) => limits::limit_allows_negative(index),
            SmuInputTarget::CurveAll | SmuInputTarget::CurveCore(_) => true,
        }
    }

    fn commit_smu_input(&mut self, cx: &mut Context<Self>) {
        let Some(ed) = self.smu_input.take() else {
            return;
        };
        let raw = ed.buffer.trim();
        let parsed = if raw.is_empty() || raw == "-" {
            0
        } else {
            match raw.parse::<i32>() {
                Ok(v) => v,
                Err(_) => {
                    self.notice = Some("输入数值无效，已取消修改".into());
                    cx.notify();
                    return;
                }
            }
        };
        match ed.target {
            SmuInputTarget::Limit(index) => {
                let (applied, note) =
                    limits::apply_limit_value(&mut self.config.smu, index, parsed);
                if let Err(error) = self.config.save() {
                    self.notice = Some(format!("保存参数失败：{error}"));
                } else {
                    self.notice = note.or_else(|| Some(format!("已更新参数为 {applied}")));
                }
            }
            SmuInputTarget::CurveAll => {
                let clamped = parsed.clamp(-100, 100);
                self.config.smu.curve_optimizer_all = clamped;
                let _ = self.config.save();
                self.notice = Some(if clamped != parsed {
                    format!("全核偏移已安全修正为 {clamped}（范围 −100 至 +100）")
                } else {
                    format!("全核偏移已更新为 {clamped}")
                });
            }
            SmuInputTarget::CurveCore(core) => {
                let clamped = parsed.clamp(-100, 100);
                if let Some(slot) = self.config.smu.curve_optimizer_per_core.get_mut(core) {
                    *slot = clamped;
                    let _ = self.config.save();
                    self.notice = Some(if clamped != parsed {
                        format!("核心 {core} 偏移已安全修正为 {clamped}（范围 −100 至 +100）")
                    } else {
                        format!("核心 {core} 偏移已更新为 {clamped}")
                    });
                }
            }
        }
        cx.notify();
    }

    fn handle_smu_input_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(target) = self.smu_input.as_ref().map(|ed| ed.target) else {
            return;
        };
        let key = event.keystroke.key.as_str();
        let ch = event.keystroke.key_char.as_deref();
        match key {
            "escape" => {
                self.smu_input = None;
                cx.notify();
                return;
            }
            "enter" | "return" => {
                self.commit_smu_input(cx);
                return;
            }
            "up" | "down" => {
                let dir = if key == "up" { 1 } else { -1 };
                let saved_focus = self.smu_input.as_ref().map(|ed| ed.focus.clone());
                self.commit_smu_input(cx);
                let next = match target {
                    SmuInputTarget::Limit(index) => {
                        let next = limits::step_limit_value(&mut self.config.smu, index, dir);
                        let _ = self.config.save();
                        next
                    }
                    SmuInputTarget::CurveAll => {
                        self.adjust_smu_all(dir, cx);
                        self.config.smu.curve_optimizer_all
                    }
                    SmuInputTarget::CurveCore(core) => {
                        self.adjust_smu_core(core, dir, cx);
                        self.config
                            .smu
                            .curve_optimizer_per_core
                            .get(core)
                            .copied()
                            .unwrap_or(0)
                    }
                };
                if let Some(focus) = saved_focus {
                    self.smu_input = Some(SmuNumberEditor {
                        target,
                        buffer: next.to_string(),
                        replace_on_type: true,
                        focus,
                    });
                }
                cx.notify();
                return;
            }
            "backspace" => {
                if let Some(ed) = self.smu_input.as_mut() {
                    if ed.replace_on_type {
                        ed.buffer.clear();
                        ed.replace_on_type = false;
                    } else {
                        ed.buffer.pop();
                    }
                    cx.notify();
                }
                return;
            }
            _ => {}
        }

        let is_minus = key == "-" || key == "minus" || key == "subtract" || ch == Some("-");
        if is_minus && Self::smu_input_allows_negative(target) {
            if let Some(ed) = self.smu_input.as_mut() {
                if ed.replace_on_type {
                    ed.buffer = "-".to_owned();
                    ed.replace_on_type = false;
                } else if ed.buffer.starts_with('-') {
                    ed.buffer.remove(0);
                } else {
                    ed.buffer.insert(0, '-');
                }
                cx.notify();
            }
            return;
        }

        let digit = ch
            .filter(|s| s.len() == 1 && s.chars().all(|c| c.is_ascii_digit()))
            .or_else(|| {
                if key.len() == 1 && key.chars().all(|c| c.is_ascii_digit()) {
                    Some(key)
                } else {
                    None
                }
            });
        if let Some(digit) = digit {
            if let Some(ed) = self.smu_input.as_mut() {
                if ed.replace_on_type {
                    ed.buffer.clear();
                    ed.replace_on_type = false;
                }
                let max_len = if ed.buffer.starts_with('-') { 8 } else { 7 };
                if ed.buffer.len() < max_len {
                    if ed.buffer == "0" {
                        ed.buffer.clear();
                    } else if ed.buffer == "-0" {
                        ed.buffer = "-".to_owned();
                    }
                    ed.buffer.push_str(digit);
                    cx.notify();
                }
            }
        }
    }

    fn adjust_smu_all(&mut self, delta: i32, cx: &mut Context<Self>) {
        self.config.smu.curve_optimizer_all =
            (self.config.smu.curve_optimizer_all + delta).clamp(-100, 100);
        let _ = self.config.save();
        cx.notify();
    }

    fn apply_smu_all(&mut self, cx: &mut Context<Self>) {
        if self.is_smu_input_active(SmuInputTarget::CurveAll) {
            self.commit_smu_input(cx);
        }
        let value = self.config.smu.curve_optimizer_all;
        self.run_hardware_action(
            "应用全核 Curve Optimizer",
            move || crate::modules::ryzen_smu::set_curve_optimizer_all(value),
            cx,
        );
    }

    fn adjust_smu_core(&mut self, core: usize, delta: i32, cx: &mut Context<Self>) {
        if let Some(value) = self.config.smu.curve_optimizer_per_core.get_mut(core) {
            *value = (*value + delta).clamp(-100, 100);
            let _ = self.config.save();
        }
        cx.notify();
    }

    fn apply_smu_core(&mut self, core: usize, cx: &mut Context<Self>) {
        if self.is_smu_input_active(SmuInputTarget::CurveCore(core)) {
            self.commit_smu_input(cx);
        }
        let value = self
            .config
            .smu
            .curve_optimizer_per_core
            .get(core)
            .copied()
            .unwrap_or(0);
        self.run_hardware_action(
            &format!("应用核心 {core} Curve Optimizer"),
            move || crate::modules::ryzen_smu::set_curve_optimizer_per_core(core as u32, value),
            cx,
        );
    }

    fn apply_smu_settings(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.smu_input.as_ref().map(|ed| ed.target),
            Some(SmuInputTarget::Limit(_))
        ) {
            self.commit_smu_input(cx);
        }
        let smu = self.config.smu.clone();
        if [
            smu.stapm_limit,
            smu.stapm_time,
            smu.fast_limit,
            smu.slow_limit,
            smu.slow_time,
            smu.ppt_limit_rsmu,
            smu.vrm_current_mp1,
            smu.vrm_current_rsmu,
            smu.edc_limit_mp1,
            smu.edc_limit_rsmu,
            smu.temp_limit_mp1,
            smu.temp_limit_rsmu,
            smu.pbo_scalar,
            smu.oc_clk,
            smu.oc_volt,
        ]
        .into_iter()
        .all(|value| value == 0)
        {
            self.notice = Some("所有项目都保持设备默认，未向硬件写入任何参数".into());
            cx.notify();
            return;
        }
        self.run_hardware_action(
            "应用已设置的 Ryzen SMU 参数",
            move || {
                crate::modules::ryzen_smu::set_power_and_oc_parameters(
                    smu.stapm_limit,
                    smu.stapm_time,
                    smu.fast_limit,
                    smu.slow_limit,
                    smu.slow_time,
                    smu.ppt_limit_rsmu,
                    smu.vrm_current_mp1,
                    smu.vrm_current_rsmu,
                    smu.edc_limit_mp1,
                    smu.edc_limit_rsmu,
                    smu.temp_limit_mp1,
                    smu.temp_limit_rsmu,
                    smu.pbo_scalar,
                    smu.oc_clk,
                    smu.oc_volt,
                )
            },
            cx,
        );
    }

    fn step_button(
        &self,
        id: &str,
        label: &str,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(id.to_owned())
            .px_3()
            .py_1()
            .rounded(px(9.))
            .border_1()
            .border_color(self.border_color())
            .bg(self.sidebar_color())
            .cursor_pointer()
            .hover(|d| d.bg(self.tinted()))
            .on_click(cx.listener(move |this, _, _, cx| action(this, cx)))
            .child(label.to_owned())
    }

    fn primary_button(
        &self,
        id: &str,
        label: &str,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(id.to_owned())
            .px_3()
            .py_1()
            .rounded(px(9.))
            .bg(self.accent_color())
            .text_color(self.on_accent())
            .cursor_pointer()
            .when(self.hardware_action_pending, |this| this.opacity(0.5))
            .on_click(cx.listener(move |this, _, _, cx| action(this, cx)))
            .child(label.to_owned())
    }

    fn pick_background(&mut self, cx: &mut Context<Self>) {
        if self.native_dialog_open {
            return;
        }
        self.native_dialog_open = true;
        let hwnd = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow().0 };
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(native_dialogs::pick_image_path(hwnd));
        });
        cx.spawn(async move |this, cx| {
            let result = receiver.await;
            let _ = this.update(cx, |this, cx| {
                this.native_dialog_open = false;
                match result {
                    Ok(Ok(Some(path))) => {
                        let file_path = std::path::PathBuf::from(&path);
                        if file_path.is_file() {
                            this.config.appearance.background_image = Some(file_path);
                            this.save_appearance(cx);
                        } else {
                            this.notice = Some(format!("所选背景文件不存在或无法读取：{path}"));
                            cx.notify();
                        }
                    }
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) => {
                        this.notice = Some(error);
                        cx.notify();
                    }
                    Err(_) => {
                        this.notice = Some("文件选择器任务中断".into());
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn save_appearance(&mut self, cx: &mut Context<Self>) {
        self.notice = Some(match self.config.save() {
            Ok(()) => "外观设置已保存".into(),
            Err(error) => format!("保存外观设置失败：{error}"),
        });
        cx.notify();
    }

    /// 「恢复默认背景」：回到当前主题包自带的壁纸与不透明度；未选主题包时
    /// 回到内置 Win11 预设（无壁纸）。只动背景字段，不改配色与主题归属。
    fn restore_default_background(&mut self, cx: &mut Context<Self>) {
        let active_pack = self
            .config
            .appearance
            .preset
            .strip_prefix("custom:")
            .and_then(|id| self.theme_packs.iter().find(|pack| pack.id == id))
            .cloned();
        if let Some(pack) = active_pack {
            self.config.appearance.background_image = pack.background_image;
            self.config.appearance.background_opacity = pack.background_opacity;
        } else {
            self.config.appearance.background_image = None;
            self.config.appearance.background_opacity =
                brand::preset_by_key(&self.config.appearance.preset).opacity;
        }
        self.save_appearance(cx);
    }

    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        let collapsed = !self.config.appearance.sidebar_collapsed;
        self.config.appearance.sidebar_collapsed = collapsed;
        let result = self.config.save();
        self.notice = Some(match result {
            Ok(()) if collapsed => "侧栏已折叠，仅显示图标".into(),
            Ok(()) => "侧栏已展开".into(),
            Err(error) => format!("侧栏状态已切换，但保存失败：{error}"),
        });
        cx.notify();
    }

    fn pick_color(&mut self, field: u8, cx: &mut Context<Self>) {
        if self.native_dialog_open {
            return;
        }
        self.native_dialog_open = true;
        let accent_hex = {
            let c = self.accent_color();
            format!(
                "#{:02X}{:02X}{:02X}",
                (c.r * 255.).round() as u8,
                (c.g * 255.).round() as u8,
                (c.b * 255.).round() as u8
            )
        };
        let current = match field {
            0 => self.config.appearance.accent_color.clone(),
            1 => self.config.appearance.background_color.clone(),
            2 => self.config.appearance.sidebar_color.clone(),
            3 => self.config.appearance.panel_color.clone(),
            4 => self.config.appearance.text_color.clone(),
            5 if self.config.appearance.hero_cpu_color.is_empty() => "#3B82F6".into(),
            5 => self.config.appearance.hero_cpu_color.clone(),
            6 if self.config.appearance.hero_gpu_color.is_empty() => "#10B981".into(),
            6 => self.config.appearance.hero_gpu_color.clone(),
            7 if self.config.appearance.hero_mode_color.is_empty() => accent_hex,
            7 => self.config.appearance.hero_mode_color.clone(),
            8 if self.config.appearance.hero_title_color.is_empty() => accent_hex,
            8 => self.config.appearance.hero_title_color.clone(),
            _ => self.config.appearance.text_color.clone(),
        };
        let initial = current.trim_start_matches('#');
        let initial_rgb = if initial.len() == 6 && initial.chars().all(|c| c.is_ascii_hexdigit()) {
            [
                u8::from_str_radix(&initial[0..2], 16).unwrap_or(255),
                u8::from_str_radix(&initial[2..4], 16).unwrap_or(255),
                u8::from_str_radix(&initial[4..6], 16).unwrap_or(255),
            ]
        } else {
            [255, 255, 255]
        };
        let hwnd = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow().0 };
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(native_dialogs::pick_color(Some(initial_rgb), hwnd));
        });
        cx.spawn(async move |this, cx| {
            let result = receiver.await;
            let _ = this.update(cx, |this, cx| {
                this.native_dialog_open = false;
                match result {
                    Ok(Ok(Some([r, g, b]))) => {
                        let color = format!("#{r:02X}{g:02X}{b:02X}");
                        // Hero 配色不影响整体深浅模式，其余色仍切换到自定义主题。
                        if field < 5 {
                            this.config.appearance.theme = "custom".into();
                        }
                        match field {
                            0 => this.config.appearance.accent_color = color,
                            1 => this.config.appearance.background_color = color,
                            2 => this.config.appearance.sidebar_color = color,
                            3 => this.config.appearance.panel_color = color,
                            5 => this.config.appearance.hero_cpu_color = color,
                            6 => this.config.appearance.hero_gpu_color = color,
                            7 => this.config.appearance.hero_mode_color = color,
                            8 => this.config.appearance.hero_title_color = color,
                            _ => this.config.appearance.text_color = color,
                        }
                        this.save_appearance(cx);
                    }
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) => {
                        this.notice = Some(format!("无法打开颜色选择器：{error}"));
                        cx.notify();
                    }
                    Err(_) => {
                        this.notice = Some("颜色选择器任务中断".into());
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn adjust_background_opacity(&mut self, delta: f32, cx: &mut Context<Self>) {
        let next = ((self.config.appearance.background_opacity + delta) * 100.0).round() / 100.0;
        self.config.appearance.background_opacity = next.clamp(0.0, 1.0);
        self.save_appearance(cx);
    }

    /// 切换「背景质感」：写入配置并立即应用到窗口（渲染时检测到变化会调用 DWM/GPUI）。
    fn set_backdrop_material(&mut self, material: BackdropMaterial, cx: &mut Context<Self>) {
        self.material_menu_open = false;
        self.config.appearance.set_material(material);
        let effective = self.effective_material();
        self.notice = Some(if material == BackdropMaterial::Solid {
            "背景质感已切换为纯色".into()
        } else if effective == material {
            format!("背景质感已切换为 {}（即时生效）", material.label())
        } else {
            format!(
                "当前系统低于 Windows 11 22H2，{} 不可用，已回退纯色",
                material.label()
            )
        });
        if let Err(error) = self.config.save() {
            self.notice = Some(format!("保存背景质感失败：{error}"));
        }
        cx.notify();
    }

    /// 切换「背景色调」：决定侧边栏与顶栏是否按强调色 / 面板色 / 纯白着色。
    fn set_background_tint(&mut self, tint: BackgroundTint, cx: &mut Context<Self>) {
        self.tint_menu_open = false;
        self.config.appearance.background_tint = tint;
        self.notice = Some(if tint == BackgroundTint::White && !self.is_light_theme() {
            "纯白色调仅适用于浅色主题，深色主题下保持默认配色".into()
        } else {
            format!("背景色调已切换为 {}", tint.label())
        });
        if let Err(error) = self.config.save() {
            self.notice = Some(format!("保存背景色调失败：{error}"));
        }
        cx.notify();
    }

    fn adjust_ui_scale(&mut self, delta: i8, cx: &mut Context<Self>) {
        self.config.appearance.ui_scale =
            (self.config.appearance.ui_scale as i16 + delta as i16).clamp(80, 160) as u8;
        self.save_appearance(cx);
    }

    fn adjust_battery_low(&mut self, delta: i8, cx: &mut Context<Self>) {
        if self.battery_busy {
            return;
        }
        let max_low = i16::from(self.battery_high).saturating_sub(1).max(1);
        self.battery_low =
            (i16::from(self.battery_low) + i16::from(delta)).clamp(1, max_low) as u8;
        cx.notify();
    }

    fn adjust_battery_high(&mut self, delta: i8, cx: &mut Context<Self>) {
        if self.battery_busy {
            return;
        }
        let min_high = i16::from(self.battery_low).saturating_add(1).min(100);
        self.battery_high =
            (i16::from(self.battery_high) + i16::from(delta)).clamp(min_high, 100) as u8;
        cx.notify();
    }

    fn export_ec_snapshot(&mut self, cx: &mut Context<Self>) {
        if self.battery_busy {
            return;
        }
        self.battery_busy = true;
        self.battery_message = "正在导出 EC 只读证据快照（仅 0x92 读事务）…".into();
        cx.notify();
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(crate::modules::diag::export_ec_readonly_snapshot());
        });
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("EC 只读快照任务意外结束".into()));
            let _ = this.update(cx, |this, cx| {
                this.battery_busy = false;
                this.battery_message = match result {
                    Ok(path) => format!("EC 只读快照已导出：{}", path.display()),
                    Err(error) => format!("导出 EC 只读快照失败：{error}"),
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn read_battery_status(&mut self, cx: &mut Context<Self>) {
        if self.battery_busy {
            return;
        }
        self.battery_busy = true;
        self.battery_message = "正在读取 EC 电池状态（只读 0x92 事务）…".into();
        cx.notify();
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(crate::modules::battery::read_status());
        });
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("电池状态读取任务意外结束".into()));
            let _ = this.update(cx, |this, cx| {
                this.battery_busy = false;
                match result {
                    Ok(status) => {
                        if status.native_low >= 1
                            && status.native_high > status.native_low
                            && status.native_high <= 100
                        {
                            this.battery_low = status.native_low;
                            this.battery_high = status.native_high;
                        }
                        this.battery_message = if status.supported {
                            format!(
                                "只读状态已更新：EC {}，电量 {}",
                                status.version_text(),
                                battery_soc_text(&status)
                            )
                        } else {
                            format!(
                                "EC 版本 {}（原始字节 {}）不在已验证列表，仅显示只读状态，不允许写入",
                                status.version_text(),
                                status.version_raw()
                            )
                        };
                        this.battery = Some(status);
                    }
                    Err(error) => this.battery_message = format!("读取失败：{error}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_battery_threshold(&mut self, cx: &mut Context<Self>) {
        if self.battery_busy {
            return;
        }
        let low = self.battery_low;
        let high = self.battery_high;
        let allow_initial_discharge = self.battery_allow_initial_discharge;
        if low == 0 || low >= high || high > 100 {
            self.battery_message = "阈值需满足 0 < 低阈值 < 高阈值 <= 100".into();
            cx.notify();
            return;
        }
        self.battery_busy = true;
        self.battery_message = if allow_initial_discharge {
            format!("正在写入原生充电阈值 {low}-{high}%（允许高电量初始化放电）…")
        } else {
            format!("正在写入原生充电阈值 {low}-{high}%…")
        };
        cx.notify();
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(crate::modules::battery::enable_native(
                low,
                high,
                allow_initial_discharge,
            ));
        });
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("电池阈值写入任务意外结束".into()));
            let _ = this.update(cx, |this, cx| {
                this.battery_busy = false;
                match result {
                    Ok(status) => {
                        this.battery_message = format!(
                            "已启用原生阈值 {low}-{high}%（{}，电量 {}）",
                            status.mode_text(),
                            battery_soc_text(&status)
                        );
                        this.battery = Some(status);
                    }
                    Err(error) => this.battery_message = format!("启用失败：{error}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn restore_battery_default(&mut self, cx: &mut Context<Self>) {
        if self.battery_busy {
            return;
        }
        self.battery_busy = true;
        self.battery_message = "正在恢复默认充电策略…".into();
        cx.notify();
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(crate::modules::battery::disable_native());
        });
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("恢复默认充电任务意外结束".into()));
            let _ = this.update(cx, |this, cx| {
                this.battery_busy = false;
                match result {
                    Ok(status) => {
                        this.battery_message = format!(
                            "已恢复默认充电策略（{}，电量 {}）",
                            status.mode_text(),
                            battery_soc_text(&status)
                        );
                        this.battery = Some(status);
                    }
                    Err(error) => this.battery_message = format!("恢复失败：{error}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn read_power_flag(&mut self, cx: &mut Context<Self>) {
        if self.battery_busy {
            return;
        }
        self.battery_busy = true;
        self.flag_message = "正在读取 EC 0x83C1（只读 0x92 事务）…".into();
        cx.notify();
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(crate::modules::battery::read_power_flag());
        });
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("网络唤醒标志读取任务意外结束".into()));
            let _ = this.update(cx, |this, cx| {
                this.battery_busy = false;
                match result {
                    Ok(status) => {
                        this.flag_message = format!(
                            "读取 EC 0x83C1 = 0x{}，bit 4 = {}（EC {}）",
                            status.raw_hex(),
                            status.bit4_value(),
                            status.version_text()
                        );
                        this.power_flag = Some(status);
                    }
                    Err(error) => {
                        this.power_flag = None;
                        this.flag_message = format!("读取失败：{error}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_power_flag(&mut self, enable: bool, cx: &mut Context<Self>) {
        if self.battery_busy {
            return;
        }
        self.battery_busy = true;
        self.flag_message = format!(
            "正在{}网络唤醒（只修改 0x83C1 bit 4 并回读确认）…",
            if enable { "开启" } else { "关闭" }
        );
        cx.notify();
        let (sender, receiver) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(crate::modules::battery::set_power_flag(enable));
        });
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("网络唤醒标志写入任务意外结束".into()));
            let _ = this.update(cx, |this, cx| {
                this.battery_busy = false;
                match result {
                    Ok(status) => {
                        this.flag_message = format!(
                            "EC bit 4 已设为 {}，并回读确认（0x83C1 = 0x{}）",
                            status.bit4_value(),
                            status.raw_hex()
                        );
                        this.power_flag = Some(status);
                    }
                    Err(error) => {
                        // 与参考实现一致：失败后旧快照不能证明当前状态，要求重新读取。
                        this.power_flag = None;
                        this.flag_message = format!(
                            "{}失败：{error}；请点击「读取当前值」核对实际标志",
                            if enable { "开启网络唤醒" } else { "关闭网络唤醒" }
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_extreme_performance(&mut self, cx: &mut Context<Self>) {
        self.config.performance_mode = if self.extreme_performance {
            PerformanceMode::Normal
        } else {
            PerformanceMode::Extreme
        };
        self.extreme_performance = self.config.performance_mode == PerformanceMode::Extreme;
        match self.config.save() {
            Ok(()) => {
                self.notice = Some(if self.extreme_performance {
                    "极致性能模式已启用：界面遥测、背景图与媒体监听已停止，自动风扇控制保持运行"
                        .into()
                } else {
                    "极致性能模式已关闭：正在恢复实时遥测与界面功能".into()
                });
                if self.extreme_performance {
                    self.telemetry_sampler.stop();
                    self.telemetry_polling = false;
                    // 保留最后一帧数据并立即把模式切换为“极速模式”，随后由托盘专用低频采样刷新。
                    crate::modules::tray::update_snapshot(tray_snapshot_from(
                        self.telemetry.as_ref(),
                        true,
                    ));
                    self.telemetry = None;
                    self.telemetry_history.clear();
                    self.cpu_power_history.clear();
                    self.fan_history.clear();
                    self.gpu_telemetry_history.clear();
                    self.telemetry_message =
                        "极致性能模式：后台低占用运行，自动风扇控制保持开启".into();
                    crate::modules::keyboard_hook::set_monitoring(false);
                    crate::modules::keyboard_hook::set_volume_suppression(false);
                    self.start_extreme_tray_telemetry();
                    // 极致性能模式启用后直接收起到任务栏托盘，减少界面占用；
                    // 需要关闭时从托盘“显示主窗口”打开控制台再切换。
                    crate::modules::tray::hide_main_window();
                } else {
                    EXTREME_TRAY_TELEMETRY_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
                    self.telemetry_message = "正在恢复实时硬件采样…".into();
                    crate::modules::tray::update_snapshot(tray_snapshot_from(
                        self.telemetry.as_ref(),
                        false,
                    ));
                    self.start_telemetry_polling(cx);
                    self.start_osd_polling(cx);
                    self.start_media_session_polling(cx);
                    self.start_keyboard_hook(cx);
                    self.refresh_system_info(cx);
                }
            }
            Err(error) => self.notice = Some(format!("保存性能设置失败：{error}")),
        }
        cx.notify();
    }

    fn set_theme(&mut self, theme: &'static str, cx: &mut Context<Self>) {
        self.config.appearance.theme = theme.into();
        if theme == "system" {
            self.system_theme_light = crate::modules::system_info::system_prefers_light_theme();
        }
        self.notice = Some(match self.config.save() {
            Ok(()) => "界面主题已更新".into(),
            Err(error) => format!("主题已切换，但保存失败：{error}"),
        });
        cx.notify();
    }

    fn color_button(
        &self,
        title: &'static str,
        field: u8,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let a = &self.config.appearance;
        let accent_hex = {
            let c = self.accent_color();
            format!(
                "#{:02X}{:02X}{:02X}",
                (c.r * 255.).round() as u8,
                (c.g * 255.).round() as u8,
                (c.b * 255.).round() as u8
            )
        };
        let color = match field {
            0 => a.accent_color.clone(),
            1 => a.background_color.clone(),
            2 => a.sidebar_color.clone(),
            3 => a.panel_color.clone(),
            4 => a.text_color.clone(),
            5 if a.hero_cpu_color.is_empty() => "#3B82F6".into(),
            5 => a.hero_cpu_color.clone(),
            6 if a.hero_gpu_color.is_empty() => "#10B981".into(),
            6 => a.hero_gpu_color.clone(),
            7 => {
                if a.hero_mode_color.is_empty() {
                    accent_hex.clone()
                } else {
                    a.hero_mode_color.clone()
                }
            }
            8 if a.hero_title_color.is_empty() => accent_hex,
            8 => a.hero_title_color.clone(),
            _ => a.text_color.clone(),
        };
        self.cell()
            .id(format!("choose-color-{field}"))
            .flex()
            .items_center()
            .gap_2()
            .cursor_pointer()
            .hover(|d| d.bg(self.tinted()))
            .child(
                div()
                    .size(px(28.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(self.border_color())
                    .bg(parse_hex(&color)),
            )
            .child(
                div().flex().flex_col().child(title).child(
                    div()
                        .text_xs()
                        .text_color(self.muted_text_color())
                        .child(color),
                ),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.pick_color(field, cx)))
    }

    fn appearance_page(&mut self, available: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let appearance = &self.config.appearance;
        let theme_packs = self.theme_packs.clone();
        let active_pack = theme_packs
            .iter()
            .find(|pack| appearance.preset == format!("custom:{}", pack.id))
            .cloned();
        // 主题行当前选中档：自定义配色视同深色（深色分支读配置色）。
        let theme_key = match appearance.theme.as_str() {
            "light" => "light",
            "system" => "system",
            _ => "dark",
        };
        let image_desc = appearance
            .background_image
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "无壁纸（纯色 / 系统材质背景）".to_owned());

        // 主题行：跟随系统 / 浅色 / 深色 三档分段 + 恢复默认。
        let theme_row = self
            .setting_row(
                Icon::Color,
                "界面主题",
                "浅色 / 深色 / 跟随 Windows 深浅色自动切换（浅色为 Win11 原生盘）",
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .p_1()
                            .rounded(px(10.))
                            .bg(self.sidebar_color())
                            .border_1()
                            .border_color(self.border_color())
                            .children(
                                [
                                    ("system", "跟随系统"),
                                    ("light", "浅色"),
                                    ("dark", "深色"),
                                ]
                                .into_iter()
                                .map(|(mode, label)| {
                                    let selected = theme_key == mode;
                                    div()
                                        .id(format!("appearance-theme-{mode}"))
                                        .px_3()
                                        .py_1()
                                        .rounded(px(8.))
                                        .cursor_pointer()
                                        .hover(|d| d.bg(self.tinted()))
                                        .when(selected, |d| {
                                            d.bg(self.tinted())
                                                .text_color(self.accent_color())
                                                .font_weight(FontWeight::SEMIBOLD)
                                        })
                                        .child(label)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.set_theme(mode, cx)
                                        }))
                                }),
                            ),
                    )
                    .child(self.step_button(
                        "appearance-restore-default",
                        "恢复默认",
                        |this, cx| this.restore_default_appearance(cx),
                        cx,
                    )),
            );

        // 主题包行 + 下拉展开菜单（容纳大量主题包，点击展开/收起）。
        let pack_desc = match &active_pack {
            Some(pack) => format!(
                "当前：{}（{}）· 覆盖配色、壁纸、Hero 插图与图标色",
                pack.name, pack.id
            ),
            None => "当前：无（内置 Win11 配色或自定义取色）".to_owned(),
        };
        let pack_row = self
            .setting_row(Icon::List, "主题包", &pack_desc)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .child(self.step_button(
                        "appearance-theme-pack-open",
                        "打开文件夹",
                        |_this, _cx| theme::open_themes_dir(),
                        cx,
                    ))
                    .child(self.step_button(
                        "appearance-theme-pack-refresh",
                        "刷新",
                        |this, cx| this.reload_theme_packs(cx),
                        cx,
                    ))
                    .child(
                        div()
                            .id("appearance-theme-menu-toggle")
                            .px_3()
                            .py_1()
                            .rounded(px(9.))
                            .border_1()
                            .border_color(self.border_color())
                            .bg(if self.theme_menu_open {
                                self.tinted()
                            } else {
                                self.sidebar_color()
                            })
                            .cursor_pointer()
                            .hover(|d| d.bg(self.tinted()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.theme_menu_open = !this.theme_menu_open;
                                cx.notify();
                            }))
                            .child(if self.theme_menu_open {
                                "收起列表 ▴"
                            } else {
                                "选择主题包 ▾"
                            }),
                    ),
            );
        let mut pack_block = div().flex().flex_col().gap_1().min_w_0().child(pack_row);
        if self.theme_menu_open {
            let menu = if theme_packs.is_empty() {
                self.cell()
                    .id("appearance-theme-pack-empty")
                    .child(self.caption(format!(
                        "未找到主题包：在 {} 下新建 <id>/theme.json 后点击刷新。",
                        theme::themes_dir_display()
                    )))
            } else {
                div()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(self.border_color())
                    .bg(self.panel_color())
                    .p_1()
                    .flex()
                    .flex_col()
                    .max_h(px(280.))
                    .id("appearance-theme-pack-menu")
                    .overflow_y_scroll()
                    .children(theme_packs.iter().map(|pack| {
                        let selected = appearance.preset == format!("custom:{}", pack.id);
                        let swatch = parse_hex(&pack.accent_color);
                        let pack_id = pack.id.clone();
                        div()
                            .id(format!("appearance-theme-pack-{}", pack.id))
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_3()
                            .py_2()
                            .rounded(px(9.))
                            .cursor_pointer()
                            .hover(|d| d.bg(self.tinted()))
                            .when(selected, |d| d.bg(self.tinted()))
                            .child(div().size(px(14.)).rounded_full().bg(swatch))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(pack.name.clone()),
                                    )
                                    .child(
                                        self.caption(format!("主题包 · {}", pack.id))
                                            .overflow_hidden()
                                            .text_ellipsis(),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_color(self.accent_color())
                                    .when(selected, |d| d.child("✓")),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.theme_menu_open = false;
                                this.apply_custom_theme(&pack_id, cx);
                            }))
                    }))
            };
            pack_block = pack_block.child(menu);
        }

        let colors_card = self
            .setting_card(Icon::Color, "自定义配色", "微调界面各区域颜色，点击色块打开系统取色器")
            .child(
                div()
                    .grid()
                    .grid_cols(if available >= 720. {
                        5
                    } else if available >= 500. {
                        3
                    } else {
                        2
                    })
                    .gap_2()
                    .child(self.color_button("主色", 0, cx))
                    .child(self.color_button("背景色", 1, cx))
                    .child(self.color_button("侧栏色", 2, cx))
                    .child(self.color_button("面板色", 3, cx))
                    .child(self.color_button("文字色", 4, cx))
                    .child(self.color_button("Hero CPU", 5, cx))
                    .child(self.color_button("Hero GPU", 6, cx))
                    .child(self.color_button("Hero 模式", 7, cx))
                    .child(self.color_button("Hero 标题", 8, cx)),
            );

        let scale_row = self
            .setting_row(Icon::Display, "界面缩放", "整体调整文字、图标与控件，范围 60%–200%")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.step_button(
                        "appearance-scale-down",
                        "−",
                        |this, cx| this.adjust_ui_scale(-5, cx),
                        cx,
                    ))
                    .child(format!("{}%", appearance.ui_scale))
                    .child(self.step_button(
                        "appearance-scale-up",
                        "+",
                        |this, cx| this.adjust_ui_scale(5, cx),
                        cx,
                    )),
            );

        let opacity_row = self
            .setting_row(Icon::Display, "背景不透明度", "壁纸在桌面背景上的显示透明度")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.step_button(
                        "appearance-opacity-down",
                        "−",
                        |this, cx| this.adjust_background_opacity(-0.1, cx),
                        cx,
                    ))
                    .child(format!("{:.0}%", appearance.background_opacity * 100.))
                    .child(self.step_button(
                        "appearance-opacity-up",
                        "+",
                        |this, cx| this.adjust_background_opacity(0.1, cx),
                        cx,
                    )),
            );

        // 背景质感（Mica / Mica Alt / 亚克力 / 纯色）与背景色调（侧边栏与顶栏着色）。
        let material = self.config.appearance.material();
        let effective_material = self.effective_material();
        let material_desc = if material == BackdropMaterial::Solid {
            "侧边栏和顶栏 · 不使用系统材质（纯色底）".to_owned()
        } else if effective_material == material {
            format!("侧边栏和顶栏 · {}，切换即时生效", material.label())
        } else {
            format!(
                "侧边栏和顶栏 · 当前系统低于 Windows 11 22H2，{} 不可用，已回退纯色",
                material.label()
            )
        };
        let material_row = self
            .setting_row(Icon::Display, "背景质感", &material_desc)
            .child(
                div()
                    .id("appearance-material-toggle")
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .rounded(px(9.))
                    .border_1()
                    .border_color(self.border_color())
                    .bg(if self.material_menu_open {
                        self.tinted()
                    } else {
                        self.sidebar_color()
                    })
                    .cursor_pointer()
                    .hover(|d| d.bg(self.tinted()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.material_menu_open = !this.material_menu_open;
                        this.tint_menu_open = false;
                        cx.notify();
                    }))
                    .child(material.label())
                    .child(if self.material_menu_open { "▴" } else { "▾" }),
            );
        let mut material_block =
            div().flex().flex_col().gap_1().min_w_0().child(material_row);
        if self.material_menu_open {
            material_block = material_block.child(
                div()
                    .id("appearance-material-menu")
                    .rounded(px(12.))
                    .border_1()
                    .border_color(self.border_color())
                    .bg(self.panel_color())
                    .p_1()
                    .flex()
                    .flex_col()
                    .children(
                        BackdropMaterial::ALL
                            .into_iter()
                            .enumerate()
                            .map(|(index, option)| {
                                let selected = material == option;
                                div()
                                    .id(("appearance-material-option", index))
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .px_3()
                                    .py_2()
                                    .rounded(px(9.))
                                    .cursor_pointer()
                                    .hover(|d| d.bg(self.tinted()))
                                    .when(selected, |d| d.bg(self.tinted()))
                                    .child(
                                        div()
                                            .flex_1()
                                            .when(selected, |d| d.font_weight(FontWeight::SEMIBOLD))
                                            .child(option.label()),
                                    )
                                    .when(selected, |d| {
                                        d.child(
                                            div()
                                                .text_color(self.accent_color())
                                                .child("✓"),
                                        )
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_backdrop_material(option, cx)
                                    }))
                            }),
                    ),
            );
        }

        let tint = self.config.appearance.background_tint;
        let tint_desc = match tint {
            BackgroundTint::Default => "侧边栏和顶栏 · 跟随主题原色",
            BackgroundTint::Accent => "侧边栏和顶栏 · 按当前强调色着色",
            BackgroundTint::Panel => "侧边栏和顶栏 · 按卡片面板色着色",
            BackgroundTint::White if self.is_light_theme() => "侧边栏和顶栏 · 浅色主题纯白",
            BackgroundTint::White => "侧边栏和顶栏 · 纯白仅适用于浅色主题，当前保持默认",
        };
        let tint_row = self
            .setting_row(Icon::Display, "背景色调", tint_desc)
            .child(
                div()
                    .id("appearance-tint-toggle")
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .rounded(px(9.))
                    .border_1()
                    .border_color(self.border_color())
                    .bg(if self.tint_menu_open {
                        self.tinted()
                    } else {
                        self.sidebar_color()
                    })
                    .cursor_pointer()
                    .hover(|d| d.bg(self.tinted()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.tint_menu_open = !this.tint_menu_open;
                        this.material_menu_open = false;
                        cx.notify();
                    }))
                    .child(tint.label())
                    .child(if self.tint_menu_open { "▴" } else { "▾" }),
            );
        let mut tint_block = div().flex().flex_col().gap_1().min_w_0().child(tint_row);
        if self.tint_menu_open {
            tint_block = tint_block.child(
                div()
                    .id("appearance-tint-menu")
                    .rounded(px(12.))
                    .border_1()
                    .border_color(self.border_color())
                    .bg(self.panel_color())
                    .p_1()
                    .flex()
                    .flex_col()
                    .children(
                        BackgroundTint::ALL
                            .into_iter()
                            .enumerate()
                            .map(|(index, option)| {
                                let selected = tint == option;
                                div()
                                    .id(("appearance-tint-option", index))
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .px_3()
                                    .py_2()
                                    .rounded(px(9.))
                                    .cursor_pointer()
                                    .hover(|d| d.bg(self.tinted()))
                                    .when(selected, |d| d.bg(self.tinted()))
                                    .child(
                                        div()
                                            .flex_1()
                                            .when(selected, |d| d.font_weight(FontWeight::SEMIBOLD))
                                            .child(option.label()),
                                    )
                                    .when(selected, |d| {
                                        d.child(
                                            div()
                                                .text_color(self.accent_color())
                                                .child("✓"),
                                        )
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_background_tint(option, cx)
                                    }))
                            }),
                    ),
            );
        }

        let bg_row = self
            .setting_row(Icon::Display, "背景图片或 GIF", &image_desc)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .child(self.step_button(
                        "appearance-pick-image",
                        "选择自定义图片或 GIF",
                        Self::pick_background,
                        cx,
                    ))
                    .child(self.step_button(
                        "appearance-clear-media",
                        "恢复默认背景",
                        Self::restore_default_background,
                        cx,
                    )),
            );

        div()
            .flex()
            .flex_col()
            .gap_2()
            .min_w_0()
            .child(self.page_title("外观", "主题、壁纸与窗口外观；官方 Logo 不可替换。"))
            .child(theme_row)
            .child(pack_block)
            .child(colors_card)
            .child(scale_row)
            .child(opacity_row)
            .child(material_block)
            .child(tint_block)
            .child(bg_row)
            .when(
                appearance
                    .background_image
                    .as_ref()
                    .is_some_and(|path| !path.is_file()),
                |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(rgb(0xF87171))
                            .child("找不到自定义背景文件，已回退显示当前主题的默认背景。"),
                    )
                },
            )
            .child(self.caption("支持 PNG、JPG、BMP、GIF 和 WebP；恢复默认背景或主题不会替换官方 JiaoLong FORGE Logo。"))
    }

    fn parameter_tile(&self, label: &str, value: impl Into<SharedString>) -> impl IntoElement {
        self.cell()
            .bg(self.panel_color())
            .p_4()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(self.muted_text_color())
                    .child(label.to_owned()),
            )
            .child(div().font_weight(FontWeight::SEMIBOLD).child(value.into()))
    }

    fn effective_background_path(&self) -> Option<std::path::PathBuf> {
        if self.extreme_performance {
            return None;
        }
        if let Some(path) = self.config.appearance.background_image.as_ref() {
            if path.is_file() {
                return Some(path.clone());
            }
        }
        let default_bg = brand::preset_background_path(&self.config.appearance.preset);
        default_bg.is_file().then_some(default_bg)
    }

    fn has_background_image(&self) -> bool {
        self.effective_background_path().is_some()
    }

    /// 实际生效的窗口背景材质（Windows 11 22H2 以下回退纯色）。
    fn effective_material(&self) -> BackdropMaterial {
        backdrop::effective(self.config.appearance.material())
    }

    fn material_active(&self) -> bool {
        self.effective_material().translucent()
    }

    /// 纯白色调只适用于浅色主题；深色主题下该选项回退为默认。
    fn frame_tint_active(&self) -> bool {
        match self.config.appearance.background_tint {
            BackgroundTint::Default => false,
            BackgroundTint::White => self.is_light_theme(),
            BackgroundTint::Accent | BackgroundTint::Panel => true,
        }
    }

    /// 侧边栏 / 顶栏基色（叠加「背景色调」后仍为不透明色）。
    fn frame_color(&self) -> gpui::Rgba {
        let base = self.sidebar_color();
        match self.config.appearance.background_tint {
            BackgroundTint::Default => base,
            BackgroundTint::Accent => base.blend(gpui::Rgba {
                a: 0.24,
                ..self.accent_color()
            }),
            BackgroundTint::Panel => base.blend(gpui::Rgba {
                a: 0.32,
                ..self.panel_color()
            }),
            BackgroundTint::White if self.is_light_theme() => rgb(0xFFFFFF),
            BackgroundTint::White => base,
        }
    }

    /// 卡片表面色：壁纸或材质模式下带透明度（让背景 / 系统材质隐约透出），纯色模式不透明。
    fn panel_surface(&self) -> gpui::Rgba {
        let alpha = if self.has_background_image() {
            0.86
        } else if self.material_active() {
            backdrop::panel_wash(self.effective_material())
        } else {
            1.0
        };
        if alpha >= 1.0 {
            self.panel_color()
        } else {
            ui::surface_alpha(self.panel_color(), alpha)
        }
    }

    /// 侧边栏 / 顶栏的最终表面色：材质模式下半透明让系统材质透出，着色时提高不透明度保色。
    fn frame_surface(&self) -> gpui::Rgba {
        if self.material_active() {
            let material = self.effective_material();
            let alpha = if self.frame_tint_active() {
                backdrop::TINTED_FRAME_WASH
            } else {
                backdrop::frame_wash(material)
            };
            ui::surface_alpha(self.frame_color(), alpha)
        } else {
            self.frame_color()
        }
    }

    /// 主题包附带的 Hero 右侧插图；文件缺失或极致性能模式下不渲染。
    fn hero_image_path(&self) -> Option<std::path::PathBuf> {
        if self.extreme_performance {
            return None;
        }
        self.config
            .appearance
            .hero_image
            .as_ref()
            .filter(|path| path.is_file())
            .cloned()
    }

    fn background_layer(&self) -> gpui::AnyElement {
        if let Some(path) = self.effective_background_path() {
            // 稳定 id：GPUI 重新渲染时沿用同一个图片元素状态，GIF 帧动画才能继续播放
            //（无 id 时每帧重建元素，GIF 停在首帧）。同时吸收上游 v0.2.3 的 GIF 修复。
            let id = SharedString::from(format!("app-bg-{}", path.display()));
            return img(path)
                .id(id)
                .size_full()
                .object_fit(ObjectFit::Cover)
                .opacity(self.config.appearance.background_opacity)
                .into_any_element();
        }

        // 底色由根容器统一铺设（材质模式为半透明底色，系统材质从这里透出），
        // 该层不再重复绘制，避免盖住窗口材质。
        div().size_full().into_any_element()
    }

    fn accent_color(&self) -> gpui::Rgba {
        // Win11 原生浅色盘跟随内置色：浅色模式下使用 Win11 系统强调蓝，
        // 与写入的深色盘强调色（#4CC2FF）在白色卡片上互相兼容。
        if self.config.appearance.preset == "win11" && self.is_light_theme() {
            return rgb(0x0067C0);
        }
        parse_hex(&self.config.appearance.accent_color)
    }

    fn hero_slot_color(&self, raw: &str, fallback: gpui::Rgba) -> gpui::Rgba {
        if raw.is_empty() {
            fallback
        } else {
            parse_hex(raw)
        }
    }

    fn hero_cpu_color(&self) -> gpui::Rgba {
        self.hero_slot_color(&self.config.appearance.hero_cpu_color, rgb(0x3B82F6))
    }

    fn hero_gpu_color(&self) -> gpui::Rgba {
        self.hero_slot_color(&self.config.appearance.hero_gpu_color, rgb(0x10B981))
    }

    fn hero_mode_color(&self) -> gpui::Rgba {
        self.hero_slot_color(
            &self.config.appearance.hero_mode_color,
            self.accent_color(),
        )
    }

    fn hero_title_color(&self) -> gpui::Rgba {
        self.hero_slot_color(
            &self.config.appearance.hero_title_color,
            self.accent_color(),
        )
    }

    fn is_light_theme(&self) -> bool {
        self.config.appearance.theme == "light"
            || (self.config.appearance.theme == "system" && self.system_theme_light)
    }

    fn background_color(&self) -> gpui::Rgba {
        if self.is_light_theme() {
            rgb(0xF4F4F4)
        } else {
            parse_hex(&self.config.appearance.background_color)
        }
    }

    fn sidebar_color(&self) -> gpui::Rgba {
        if self.is_light_theme() {
            rgb(0xEBEBEB)
        } else {
            parse_hex(&self.config.appearance.sidebar_color)
        }
    }

    fn panel_color(&self) -> gpui::Rgba {
        if self.is_light_theme() {
            rgb(0xFFFFFF)
        } else {
            parse_hex(&self.config.appearance.panel_color)
        }
    }

    fn text_color(&self) -> gpui::Rgba {
        if self.is_light_theme() {
            rgb(0x1A1A1A)
        } else {
            parse_hex(&self.config.appearance.text_color)
        }
    }

    fn muted_text_color(&self) -> gpui::Rgba {
        if self.is_light_theme() {
            rgb(0x616161)
        } else {
            parse_hex(&self.config.appearance.muted_text_color)
        }
    }
}

impl Render for ControlForgeApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(message) = self.notice.clone() {
            if self.last_notice.as_deref() != Some(message.as_str()) {
                self.last_notice = Some(message.clone());
                self.notification_toast = Some(message.clone());
                if self.config.debug_logging {
                    append_debug_log(&message);
                }
                self.notification_toast_opacity = 1.0;
                self.notification_generation = self.notification_generation.wrapping_add(1);
                let generation = self.notification_generation;
                if let Some(last) = self.notification_history.back_mut() {
                    if last.1 == message {
                        last.0 = unix_timestamp();
                    } else {
                        self.notification_history
                            .push_back((unix_timestamp(), message));
                        if !self.notification_center_open {
                            self.unread_notifications = self.unread_notifications.saturating_add(1);
                        }
                    }
                } else {
                    self.notification_history
                        .push_back((unix_timestamp(), message));
                    if !self.notification_center_open {
                        self.unread_notifications = self.unread_notifications.saturating_add(1);
                    }
                }
                while self.notification_history.len() > 50 {
                    self.notification_history.pop_front();
                }
                save_notification_history(&self.notification_history);
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(3))
                        .await;
                    for step in 1..=6 {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(45))
                            .await;
                        let should_continue = this
                            .update(cx, |this, cx| {
                                if this.notification_generation != generation {
                                    return false;
                                }
                                this.notification_toast_opacity = 1.0 - (step as f32 / 6.0);
                                cx.notify();
                                true
                            })
                            .unwrap_or(false);
                        if !should_continue {
                            return;
                        }
                    }
                    let _ = this.update(cx, |this, cx| {
                        if this.notification_generation == generation {
                            this.notification_toast = None;
                            this.notice = None;
                            this.last_notice = None;
                            this.notification_toast_opacity = 1.0;
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
        window.set_rem_size(px(16.0
            * self.config.appearance.ui_scale.clamp(80, 160) as f32
            / 100.0));
        // 背景材质（Mica / Mica Alt / 亚克力 / 纯色）与深浅色：变化时立即应用到窗口，无需重启。
        let desired_material = self.effective_material();
        let dark = !self.is_light_theme();
        if self.applied_backdrop != Some((desired_material, dark)) {
            self.applied_backdrop = Some((desired_material, dark));
            backdrop::apply(window, desired_material, dark);
        }
        let scale = self.config.appearance.ui_scale.clamp(80, 160) as f32 / 100.0;
        let width = window.viewport_size().width.as_f32();
        let compact_layout = width < 1100.0;
        let rail = if self.config.appearance.sidebar_collapsed || width / scale < 850.0 {
            68.0
        } else if compact_layout {
            168.0
        } else {
            200.0
        };
        let padding = if compact_layout { 16. } else { 24. };
        let right_inset = if self.page == Page::Dashboard {
            padding * scale
        } else {
            64. + 16. * scale
        };
        let available = (width - rail - right_inset) / scale - padding;
        let section = self.sections.current(self.page);
        let scroll = self
            .page_scrolls
            .entry((self.page, section))
            .or_insert_with(ScrollHandle::new)
            .clone();
        let content = match self.page {
            Page::Dashboard => self.dashboard(available, cx).into_any_element(),
            Page::Cpu => self.cpu_page(available, cx).into_any_element(),
            Page::Gpu => self.gpu_page(available, cx).into_any_element(),
            Page::RyzenSmu => self.ryzen_smu_page(available, cx).into_any_element(),
            Page::Fan => match section {
                Some(Section::FanCurve) => self.fan_curve_page(available, cx).into_any_element(),
                _ => self.fan_page(available, cx).into_any_element(),
            },
            Page::Battery => self.battery_page(available, cx).into_any_element(),
            Page::Keyboard => self.keyboard_page(available, cx).into_any_element(),
            Page::Osd => self.osd_page(available, cx).into_any_element(),
            Page::General => self.general_page(available, cx).into_any_element(),
            Page::Settings => self.settings_page(available, cx).into_any_element(),
            Page::Appearance => self.appearance_page(available, cx).into_any_element(),
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .font(ui_font())
            .text_sm()
            // 根背景始终铺设：纯色 / 壁纸下作为不透明底色（吸收上游 v0.2.3 的泛白修复），
            // 材质模式下改为半透明底色让系统材质透出。
            .bg(if self.material_active() {
                ui::surface_alpha(
                    self.background_color(),
                    backdrop::base_wash(desired_material),
                )
            } else {
                self.background_color()
            })
            .text_color(self.text_color())
            .child(div().absolute().inset_0().child(self.background_layer()))
            .child(self.title_bar(window, cx))
            .child(
                div()
                    .relative()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.sidebar(rail, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .flex_col()
                            .when_some(section, |d, active| {
                                d.child(self.section_bar(
                                    active,
                                    padding,
                                    right_inset,
                                    available,
                                    cx,
                                ))
                            })
                            .when(section == Some(Section::Limits), |d| {
                                d.child(
                                    div()
                                        .flex_shrink_0()
                                        .pl(gpui::rems(padding / 16.))
                                        .pr(px(right_inset))
                                        .py_2()
                                        .flex()
                                        .justify_center()
                                        .child(
                                            self.limit_editor(available, cx)
                                                .w_full()
                                                .max_w(px(1320.)),
                                        ),
                                )
                            })
                            .child(
                                div()
                                    .id(format!("page-{:?}-{section:?}", self.page))
                                    .flex_1()
                                    .min_w_0()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .track_scroll(&scroll)
                                    .child(
                                        div()
                                            .w_full()
                                            .p_6()
                                            .when(compact_layout, |d| d.p_4())
                                            .when(section.is_some(), |d| d.pt_2())
                                            .pr(px(right_inset))
                                            .pb(px(if section.is_some() { 16. } else { 88.0 }))
                                            .flex()
                                            .justify_center()
                                            .child(
                                                div()
                                                    .w_full()
                                                    .min_w_0()
                                                    .max_w(px(if self.page == Page::Dashboard {
                                                        1640.0
                                                    } else {
                                                        1320.0
                                                    }))
                                                    .child(content),
                                            ),
                                    ),
                            ),
                    ),
            )
            .when_some(self.fan_node_editor.clone(), |d, editor| {
                d.child(self.fan_node_editor_modal(&editor, cx))
            })
            .when_some(
                self.notification_toast
                    .clone()
                    .filter(|_| !self.notification_center_open),
                |d, message| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(48.0 - (1.0 - self.notification_toast_opacity) * 8.0))
                            .left_0()
                            .right_0()
                            .flex()
                            .justify_center()
                            .child(
                                div()
                                    .occlude()
                                    .shadow_md()
                                    .max_w(px(480.0))
                                    .px_4()
                                    .py_2()
                                    .rounded(px(999.))
                                    .bg(surface_alpha_app(self.panel_color(), 0.92))
                                    .border_1()
                                    .border_color(self.border_color())
                                    .opacity(self.notification_toast_opacity)
                                    .text_sm()
                                    .child(div().line_clamp(2).child(message)),
                            ),
                    )
                },
            )
            .child(
                div()
                    .absolute()
                    .bottom_4()
                    .right_4()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap_2()
                    .when(self.notification_center_open, |this| {
                        this.child(
                            div()
                                .occlude()
                                .shadow_lg()
                                .on_scroll(|_, _, cx| cx.stop_propagation())
                                .w(px(360.0 * scale))
                                .h(px(360.0))
                                .p_3()
                                .rounded(px(9.))
                                .border_1()
                                .border_color(self.border_color())
                                .bg(self.panel_color())
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div().font_weight(FontWeight::BOLD).child("操作通知"),
                                        )
                                        .child(
                                            div()
                                                .id("notification-clear")
                                                .px_2()
                                                .py_1()
                                                .rounded(px(8.))
                                                .cursor_pointer()
                                                .hover(|this| {
                                                    this.border_1()
                                                        .border_color(self.border_color())
                                                        .bg(self.sidebar_color())
                                                })
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.notification_history.clear();
                                                    save_notification_history(
                                                        &this.notification_history,
                                                    );
                                                    cx.notify();
                                                }))
                                                .child("清空记录"),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("notification-list")
                                        .flex_1()
                                        .min_h_0()
                                        .overflow_y_scroll()
                                        .track_scroll(&self.notification_scroll)
                                        .flex()
                                        .flex_col()
                                        .gap_2()
                                        .when(self.pawnio_installed == Some(false), |d| {
                                            let warn = rgb(0xF59E0B);
                                            d.child(
                                                div()
                                                    .id("notification-pawnio-missing")
                                                    .flex_shrink_0()
                                                    .p_3()
                                                    .rounded(px(10.))
                                                    .border_1()
                                                    .border_color(warn)
                                                    .bg(surface_alpha_app(warn, 0.14))
                                                    .cursor_pointer()
                                                    .hover(|h| h.opacity(0.9))
                                                    .on_click(cx.listener(|_, _, _, _| {
                                                        open_url(PAWNIO_DOWNLOAD_URL)
                                                    }))
                                                    .flex()
                                                    .flex_col()
                                                    .gap_1()
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .justify_between()
                                                            .gap_2()
                                                            .child(
                                                                div()
                                                                    .px_2()
                                                                    .py(px(2.))
                                                                    .rounded_full()
                                                                    .bg(warn)
                                                                    .text_color(rgb(0x121212))
                                                                    .text_size(px(10.))
                                                                    .font_weight(
                                                                        FontWeight::SEMIBOLD,
                                                                    )
                                                                    .child("重要 · 缺少驱动"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .text_color(warn)
                                                                    .child("前往下载 ↗"),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .child("未检测到 PawnIO 驱动"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(self.muted_text_color())
                                                            .child(
                                                                "未安装时，以下依赖功能不可用：Ryzen SMU 功耗/电流/温度墙/电压调节、Curve Optimizer 全核与分核心降压（含 CPU 页面联动）。点击下载安装后重启本软件即可使用。",
                                                            ),
                                                    ),
                                            )
                                        })
                                        .when_some(
                                            self.special_notification.clone(),
                                            |d, special| {
                                                let url = special.url.clone();
                                                let accent = self.accent_color();
                                                d.child(
                                                    div()
                                                        .id("notification-special")
                                                        .flex_shrink_0()
                                                        .p_3()
                                                        .rounded(px(10.))
                                                        .border_1()
                                                        .border_color(accent)
                                                        .bg(self.tinted())
                                                        .when(url.is_some(), |d| {
                                                            d.cursor_pointer()
                                                                .hover(|h| h.opacity(0.9))
                                                                .on_click(cx.listener(
                                                                    move |_, _, _, _| {
                                                                        if let Some(target) =
                                                                            url.as_deref()
                                                                        {
                                                                            open_url(target);
                                                                        }
                                                                    },
                                                                ))
                                                        })
                                                        .flex()
                                                        .flex_col()
                                                        .gap_1()
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .justify_between()
                                                                .gap_2()
                                                                .child(
                                                                    div()
                                                                        .px_2()
                                                                        .py(px(2.))
                                                                        .rounded_full()
                                                                        .bg(accent)
                                                                        .text_color(
                                                                            self.on_accent(),
                                                                        )
                                                                        .text_size(px(10.))
                                                                        .font_weight(
                                                                            FontWeight::SEMIBOLD,
                                                                        )
                                                                        .child(special.badge),
                                                                )
                                                                .when(special.is_update, |d| {
                                                                    d.child(
                                                                        div()
                                                                            .text_xs()
                                                                            .text_color(accent)
                                                                            .child("点击查看 ↗"),
                                                                    )
                                                                }),
                                                        )
                                                        .child(
                                                            div()
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .child(special.title),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(
                                                                    self.muted_text_color(),
                                                                )
                                                                .child(special.body),
                                                        ),
                                                )
                                            },
                                        )
                                        .children(self.notification_history.iter().rev().map(
                                            |(created_at, message)| {
                                                let age =
                                                    unix_timestamp().saturating_sub(*created_at);
                                                let age_label = if age < 60 {
                                                    format!("{age} 秒前")
                                                } else {
                                                    format!("{} 分钟前", age / 60)
                                                };
                                                div()
                                                    .flex_shrink_0()
                                                    .p_3()
                                                    .rounded(px(9.))
                                                    .border_1()
                                                    .border_color(self.border_color())
                                                    .bg(self.sidebar_color())
                                                    .flex()
                                                    .flex_col()
                                                    .gap_1()
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(self.muted_text_color())
                                                            .child(age_label),
                                                    )
                                                    .child(message.clone())
                                            },
                                        ))
                                        .when(self.notification_history.is_empty(), |this| {
                                            this.child(
                                                div()
                                                    .p_4()
                                                    .text_color(self.muted_text_color())
                                                    .child("还没有操作记录"),
                                            )
                                        }),
                                ),
                        )
                    })
                    .child(
                        div()
                            .id("notification-center-toggle")
                            .occlude()
                            .size(px(48.))
                            .rounded(px(16.))
                            .bg(self.panel_color())
                            .border_1()
                            .border_color(self.border_color())
                            .shadow_md()
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(|d| d.bg(self.tinted()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.notification_center_open = !this.notification_center_open;
                                if this.notification_center_open {
                                    this.unread_notifications = 0;
                                }
                                cx.notify();
                            }))
                            .child(icon(Icon::Bell, 21., self.text_color()))
                            .when(self.unread_notifications > 0, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .top(px(-5.))
                                        .right(px(-5.))
                                        .min_w(px(20.))
                                        .h(px(20.))
                                        .px_1()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded_full()
                                        .bg(self.accent_color())
                                        .text_color(self.on_accent())
                                        .text_size(px(11.))
                                        .child(if self.unread_notifications > 99 {
                                            "99+".to_owned()
                                        } else {
                                            self.unread_notifications.to_string()
                                        }),
                                )
                            }),
                    ),
            )
    }
}

fn surface_alpha_app(mut color: gpui::Rgba, alpha: f32) -> gpui::Rgba {
    color.a = alpha.clamp(0.0, 1.0);
    color
}

/// 电池状态里的电量文本：EC 与系统电量计读数不同时同时给出两者，
/// 避免界面只显示 EC 80% 而 Windows 任务栏显示 93% 造成困惑。
fn battery_soc_text(status: &crate::modules::battery::BatteryStatus) -> String {
    match status.os_soc {
        Some(os_soc) if os_soc != status.soc => {
            format!("EC {}% / 系统 {}%", status.soc, os_soc)
        }
        _ => format!("{}%", status.soc),
    }
}

#[cfg(target_os = "windows")]
fn win32_hwnd(window: &Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

/// Start the Windows notification-area tray icon bound to the main window.
pub(crate) fn init_system_tray(window: &Window) {
    #[cfg(target_os = "windows")]
    if let Some(hwnd) = win32_hwnd(window) {
        crate::modules::tray::start(hwnd, brand::ico_path());
    }
}

/// Apply the locked official JiaoLong FORGE icon to the window titlebar and taskbar.
pub(crate) fn apply_window_icon(window: &Window) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        let path = brand::ico_path();
        if !path.is_file() {
            return;
        }
        let Some(hwnd) = win32_hwnd(window) else {
            return;
        };
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe {
            #[link(name = "user32")]
            unsafe extern "system" {
                fn LoadImageW(
                    hinst: isize,
                    name: *const u16,
                    kind: u32,
                    cx: i32,
                    cy: i32,
                    load: u32,
                ) -> isize;
                fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
            }
            const IMAGE_ICON: u32 = 1;
            const LR_LOADFROMFILE: u32 = 0x0010;
            const WM_SETICON: u32 = 0x0080;
            const ICON_SMALL: usize = 0;
            const ICON_BIG: usize = 1;
            let big = LoadImageW(0, wide.as_ptr(), IMAGE_ICON, 256, 256, LR_LOADFROMFILE);
            let small = LoadImageW(0, wide.as_ptr(), IMAGE_ICON, 32, 32, LR_LOADFROMFILE);
            if big != 0 {
                SendMessageW(hwnd, WM_SETICON, ICON_BIG, big);
            }
            if small != 0 {
                SendMessageW(hwnd, WM_SETICON, ICON_SMALL, small);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

/// Work around gpui_platform_windows 0.3.0 zoom() always calling SW_MAXIMIZE.
pub(super) fn toggle_window_maximize(window: &Window) {
    #[cfg(target_os = "windows")]
    {
        if let Some(hwnd) = win32_hwnd(window) {
            unsafe {
                #[link(name = "user32")]
                unsafe extern "system" {
                    fn IsZoomed(hwnd: isize) -> i32;
                    fn ShowWindowAsync(hwnd: isize, cmd: i32) -> i32;
                }
                const SW_RESTORE: i32 = 9;
                const SW_MAXIMIZE: i32 = 3;
                let cmd = if IsZoomed(hwnd) != 0 {
                    SW_RESTORE
                } else {
                    SW_MAXIMIZE
                };
                ShowWindowAsync(hwnd, cmd);
                return;
            }
        }
    }
    window.zoom_window();
}


struct ReleaseInfo {
    tag: String,
    url: String,
    summary: String,
}

fn fetch_latest_app_release() -> Result<Option<ReleaseInfo>, String> {
    let http = reqwest::blocking::Client::builder()
        .user_agent("JiaoLong-Control-Forge")
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .map_err(|error| format!("无法创建网络连接: {error}"))?;
    let response = http
        .get(REPO_RELEASES_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|error| format!("连接 GitHub 失败: {error}"))?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(format!("GitHub 返回 HTTP {}", response.status()));
    }
    let json: serde_json::Value = response
        .json()
        .map_err(|error| format!("版本信息解析失败: {error}"))?;
    let Some(tag) = json.get("tag_name").and_then(serde_json::Value::as_str) else {
        return Ok(None);
    };
    let url = json
        .get("html_url")
        .and_then(serde_json::Value::as_str)
        .unwrap_or(REPO_RELEASES_URL)
        .to_owned();
    let summary = json
        .get("body")
        .and_then(serde_json::Value::as_str)
        .and_then(|body| body.lines().map(str::trim).find(|line| !line.is_empty()))
        .map(|line| line.chars().take(80).collect::<String>())
        .unwrap_or_default();
    Ok(Some(ReleaseInfo {
        tag: tag.to_owned(),
        url,
        summary,
    }))
}

fn parse_version_tuple(raw: &str) -> Vec<u32> {
    raw.trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()
        .unwrap_or("")
        .split('.')
        .filter_map(|part| part.parse::<u32>().ok())
        .collect()
}

fn is_newer_version(current: &str, latest: &str) -> bool {
    let cur = parse_version_tuple(current);
    let lat = parse_version_tuple(latest);
    if lat.is_empty() {
        return false;
    }
    for i in 0..cur.len().max(lat.len()) {
        let a = cur.get(i).copied().unwrap_or(0);
        let b = lat.get(i).copied().unwrap_or(0);
        if b > a {
            return true;
        }
        if b < a {
            return false;
        }
    }
    false
}

pub(super) fn open_url(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return;
    }
    let target = url.to_owned();
    #[cfg(target_os = "windows")]
    {
        // Launch out-of-process on a worker thread so shell handlers can never
        // stall or crash the GPUI UI thread.
        std::thread::spawn(move || {
            let _ = crate::modules::background_command("explorer.exe")
                .arg(&target)
                .spawn();
        });
    }
    #[cfg(not(target_os = "windows"))]
    let _ = target;
}

fn parse_hex(value: &str) -> gpui::Rgba {
    let normalized = value.trim_start_matches('#');
    let parsed = u32::from_str_radix(normalized, 16).unwrap_or(0x0b1621);
    rgb(parsed)
}

#[cfg(test)]
mod update_tests {
    use super::*;

    #[test]
    fn compares_semantic_versions_with_or_without_prefix() {
        assert!(is_newer_version("0.1.0", "v0.1.1"));
        assert!(is_newer_version("0.1.0", "v1.0.0"));
        assert!(is_newer_version("v1.2", "1.2.1"));
        assert!(!is_newer_version("0.1.0", "v0.1.0"));
        assert!(!is_newer_version("0.2.0", "v0.1.9"));
        assert!(!is_newer_version("0.1.0", ""));
    }
}

fn unix_timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn notification_history_path() -> std::path::PathBuf {
    AppConfig::path().with_file_name("notifications.json")
}

fn is_suppressed_notification(message: &str) -> bool {
    matches!(
        message.trim(),
        "正在后台应用启动设置…" | "正在后台应用启动设置..." | "启动设置已应用"
    )
}

fn load_notification_history() -> VecDeque<(u64, String)> {
    let Ok(text) = std::fs::read_to_string(notification_history_path()) else {
        return VecDeque::with_capacity(50);
    };
    let Ok(mut entries) = serde_json::from_str::<Vec<(u64, String)>>(&text) else {
        return VecDeque::with_capacity(50);
    };
    let before = entries.len();
    entries.retain(|(_, message)| !is_suppressed_notification(message));
    let cleaned = entries.len() != before;
    if entries.len() > 50 {
        entries.drain(..entries.len() - 50);
    }
    let history: VecDeque<(u64, String)> = entries.into();
    if cleaned {
        save_notification_history(&history);
    }
    history
}

fn save_notification_history(history: &VecDeque<(u64, String)>) {
    let path = notification_history_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let entries = history.iter().cloned().collect::<Vec<_>>();
    if let Ok(text) = serde_json::to_string_pretty(&entries) {
        let _ = std::fs::write(path, text);
    }
}

fn append_debug_log(message: &str) {
    use std::io::Write;
    let path = std::env::current_exe()
        .ok()
        .and_then(|path| {
            path.parent()
                .map(|parent| parent.join("JiaoLongControl-Forge-debug.log"))
        })
        .unwrap_or_else(|| std::path::PathBuf::from("JiaoLongControl-Forge-debug.log"));
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(
            file,
            "[{}] {}",
            unix_timestamp(),
            message.replace(['\r', '\n'], " ")
        );
    }
}

fn estimated_noise_db(rpm: f64) -> u8 {
    const CALIBRATION: [(f64, f64); 5] = [
        (1500.0, 19.0),
        (3000.0, 25.0),
        (4800.0, 40.0),
        (5800.0, 45.0),
        (6800.0, 48.0),
    ];
    if rpm <= CALIBRATION[0].0 {
        return CALIBRATION[0].1 as u8;
    }
    for pair in CALIBRATION.windows(2) {
        let (low_rpm, low_db) = pair[0];
        let (high_rpm, high_db) = pair[1];
        if rpm <= high_rpm {
            let ratio = ((rpm - low_rpm) / (high_rpm - low_rpm)).clamp(0.0, 1.0);
            return (low_db + ratio * (high_db - low_db)).round() as u8;
        }
    }
    CALIBRATION[CALIBRATION.len() - 1].1 as u8
}

fn paint_sparkline(
    bounds: gpui::Bounds<gpui::Pixels>,
    history: &[Option<f64>],
    scale: f64,
    color: gpui::Rgba,
    window: &mut Window,
) {
    if history.len() < 2 {
        return;
    }
    let denominator = (history.len() - 1) as f32;
    let mut builder = PathBuilder::stroke(px(1.5));
    let mut previous: Option<gpui::Point<gpui::Pixels>> = None;
    let mut total_points = 0;
    for (index, value) in history.iter().enumerate() {
        let Some(value) = value else {
            previous = None;
            continue;
        };
        let x = bounds.origin.x + bounds.size.width * (index as f32 / denominator);
        let normalized = (value / scale).clamp(0.0, 1.0) as f32;
        let y = bounds.origin.y + bounds.size.height * (1.0 - normalized);
        let point = gpui::point(x, y);
        if let Some(prev) = previous {
            let mid = (prev.x + x) * 0.5;
            builder.cubic_bezier_to(point, gpui::point(mid, prev.y), gpui::point(mid, y));
            total_points += 1;
        } else {
            builder.move_to(point);

            total_points += 1;
        }
        previous = Some(point);
    }
    if total_points >= 2 {
        if let Ok(path) = builder.build() {
            window.paint_path(path, color);
        }
    }
}

fn paint_fan_curve(
    bounds: gpui::Bounds<gpui::Pixels>,
    points: &[FanPoint],
    color: gpui::Rgba,
    grid_color: gpui::Rgba,
    selected: usize,
    window: &mut Window,
) {
    if points.is_empty() {
        return;
    }
    let left = bounds.origin.x + px(10.0);
    let top = bounds.origin.y + px(10.0);
    let width = bounds.size.width - px(20.0);
    let height = bounds.size.height - px(20.0);
    if width <= px(0.0) || height <= px(0.0) {
        return;
    }
    let map_x =
        |temperature: u8| left + width * ((f32::from(temperature.clamp(40, 105)) - 40.0) / 65.0);
    let map_y = |rpm: u16| top + height * (1.0 - (f32::from(rpm.min(6800)) / 6800.0));
    let mut grid = PathBuilder::stroke(px(1.0));
    for step in 0..=4 {
        let y = top + height * (step as f32 / 4.0);
        grid.move_to(gpui::point(left, y));
        grid.line_to(gpui::point(left + width, y));
    }
    for step in 0..=5 {
        let x = left + width * (step as f32 / 5.0);
        grid.move_to(gpui::point(x, top));
        grid.line_to(gpui::point(x, top + height));
    }
    if let Ok(path) = grid.build() {
        window.paint_path(path, grid_color);
    }
    let mut sorted: Vec<_> = points.iter().enumerate().collect();
    sorted.sort_by_key(|(_, point)| point.temperature_c);
    let mut line = PathBuilder::stroke(px(2.0));
    let mut nodes = PathBuilder::stroke(px(3.));
    for (index, (original, point)) in sorted.into_iter().enumerate() {
        let radius = if original == selected { 9. } else { 4. };
        let position = gpui::point(map_x(point.temperature_c), map_y(point.speed_rpm));
        for i in 0..=24 {
            let angle = std::f32::consts::TAU * i as f32 / 24.;
            let v = gpui::point(
                position.x + px(radius * angle.cos()),
                position.y + px(radius * angle.sin()),
            );
            if i == 0 {
                nodes.move_to(v)
            } else {
                nodes.line_to(v)
            }
        }
        if index == 0 {
            line.move_to(position);
        } else {
            line.line_to(position);
        }
    }
    if let Ok(path) = nodes.build() {
        window.paint_path(path, color);
    }
    if let Ok(path) = line.build() {
        window.paint_path(path, color);
    }
}

fn paint_vf_curve(
    bounds: gpui::Bounds<gpui::Pixels>,
    points: &[crate::modules::nvapi::VfPoint],
    accent: gpui::Rgba,
    grid_color: gpui::Rgba,
    window: &mut Window,
) {
    if points.len() < 2 {
        return;
    }
    let left = bounds.origin.x + px(38.0);
    let top = bounds.origin.y + px(12.0);
    let width = bounds.size.width - px(50.0);
    let height = bounds.size.height - px(30.0);
    if width <= px(0.0) || height <= px(0.0) {
        return;
    }
    let min_mv = points.first().map_or(300, |point| point.millivolts);
    let max_mv = points
        .last()
        .map_or(1_300, |point| point.millivolts)
        .max(min_mv + 1);
    let min_mhz = 0;
    let max_mhz = points
        .iter()
        .map(|point| point.megahertz)
        .max()
        .unwrap_or(3_000)
        .max(1_000);
    let map_x =
        |millivolts: i32| left + width * ((millivolts - min_mv) as f32 / (max_mv - min_mv) as f32);
    let map_y = |megahertz: i32| {
        top + height
            * (1.0 - ((megahertz - min_mhz) as f32 / (max_mhz - min_mhz) as f32).clamp(0.0, 1.0))
    };

    let mut grid = PathBuilder::stroke(px(1.0));
    for step in 0..=4 {
        let y = top + height * (step as f32 / 4.0);
        grid.move_to(gpui::point(left, y));
        grid.line_to(gpui::point(left + width, y));
    }
    for step in 0..=5 {
        let x = left + width * (step as f32 / 5.0);
        grid.move_to(gpui::point(x, top));
        grid.line_to(gpui::point(x, top + height));
    }
    if let Ok(path) = grid.build() {
        window.paint_path(path, grid_color);
    }

    let mut line = PathBuilder::stroke(px(2.0));
    for (index, point) in points.iter().enumerate() {
        let position = gpui::point(map_x(point.millivolts), map_y(point.megahertz));
        if index == 0 {
            line.move_to(position);
        } else {
            line.line_to(position);
        }
    }
    if let Ok(path) = line.build() {
        window.paint_path(path, accent);
    }
}

fn format_percent(value: Option<f64>) -> String {
    value
        .map(|value| format!("{value:.0}%"))
        .unwrap_or_else(|| "—".into())
}

fn format_mhz(value: Option<f64>) -> String {
    value
        .map(|value| format!("{value:.0} MHz"))
        .unwrap_or_else(|| "—".into())
}

fn format_celsius(value: Option<f64>) -> String {
    value
        .map(|value| format!("{value:.0} °C"))
        .unwrap_or_else(|| "—".into())
}

fn format_volts(value: Option<f64>) -> String {
    value
        .map(|value| format!("{value:.3} V"))
        .unwrap_or_else(|| "—".into())
}

fn format_watts(value: Option<f64>) -> String {
    value
        .map(|value| format!("{value:.1} W"))
        .unwrap_or_else(|| "—".into())
}

fn format_rpm(value: Option<f64>) -> String {
    value
        .map(|value| format!("{value:.0} RPM"))
        .unwrap_or_else(|| "—".into())
}

fn format_performance_mode(value: Option<u8>) -> String {
    match value {
        Some(0) => "平衡".into(),
        Some(1) => "高性能".into(),
        Some(2) => "静音".into(),
        Some(_) => "未知".into(),
        None => "—".into(),
    }
}

fn tray_snapshot_from(
    telemetry: Option<&TelemetrySnapshot>,
    extreme: bool,
) -> crate::modules::tray::TraySnapshot {
    let Some(telemetry) = telemetry else {
        return crate::modules::tray::TraySnapshot {
            extreme,
            ..Default::default()
        };
    };
    crate::modules::tray::TraySnapshot {
        online: true,
        extreme,
        performance_mode: telemetry.performance_mode,
        cpu_temp_c: telemetry.cpu_temperature_c,
        cpu_power_w: telemetry.cpu_package_power_watts,
        gpu_temp_c: telemetry.gpu_temperature_c,
        gpu_power_w: telemetry.gpu_power_watts,
        fan_rpm: telemetry.cpu_fan_rpm.or(telemetry.gpu_fan_rpm),
        max_fan_enabled: telemetry.max_fan_enabled,
    }
}

#[cfg(test)]
mod app_tests {
    use super::is_suppressed_notification;

    #[test]
    fn suppresses_legacy_startup_notifications() {
        assert!(is_suppressed_notification("正在后台应用启动设置…"));
        assert!(is_suppressed_notification("正在后台应用启动设置..."));
        assert!(is_suppressed_notification("启动设置已应用"));
        assert!(!is_suppressed_notification("启动设置部分失败：SMU 驱动未安装"));
    }
}

#[cfg(feature = "visual-tests")]
pub use fixtures::render_fixtures;
#[cfg(feature = "visual-tests")]
mod fixtures;
