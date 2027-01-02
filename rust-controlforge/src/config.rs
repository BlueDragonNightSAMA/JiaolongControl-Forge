use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub appearance: AppearanceConfig,
    pub performance_mode: PerformanceMode,
    pub cpu: CpuConfig,
    pub gpu: GpuConfig,
    pub fan: FanConfig,
    pub smu: SmuConfig,
    pub osd: OsdConfig,
    pub startup: StartupConfig,
    #[serde(default)]
    pub animation: AnimationConfig,
    #[serde(default)]
    pub tray: TrayConfig,
    /// 全局功能快捷键绑定（RegisterHotKey，空闲零开销）。
    #[serde(default = "default_hotkeys")]
    pub hotkeys: Vec<HotkeyBinding>,
    pub debug_logging: bool,
}

/// 单条全局快捷键：action 对应 `crate::modules::hotkeys::HotkeyEvent::id()`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyBinding {
    pub action: String,
    /// 修饰键位掩码：1=Alt 2=Ctrl 4=Shift 8=Win。
    #[serde(default)]
    pub modifiers: u8,
    /// Win32 虚拟键码；0 表示未绑定。
    #[serde(default)]
    pub key: u16,
}

fn default_hotkeys() -> Vec<HotkeyBinding> {
    use crate::modules::hotkeys::{MOD_ALT, MOD_CONTROL};
    let ctrl_alt = MOD_ALT | MOD_CONTROL;
    vec![
        HotkeyBinding {
            action: "cycle_performance_mode".into(),
            modifiers: ctrl_alt,
            key: 0x50, // P
        },
        HotkeyBinding {
            action: "toggle_extreme".into(),
            modifiers: ctrl_alt,
            key: 0x45, // E
        },
        HotkeyBinding {
            action: "keyboard_brightness_up".into(),
            modifiers: ctrl_alt,
            key: 0x26, // ↑
        },
        HotkeyBinding {
            action: "keyboard_brightness_down".into(),
            modifiers: ctrl_alt,
            key: 0x28, // ↓
        },
    ]
}

/// 动画偏好：窗口过渡、入口淡入与界面动效互不依赖；前两项与界面动画
/// 默认跟随 Windows「动画效果」设置，未手动指定时由系统决定。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimationConfig {
    /// 窗口显示 / 隐藏 / 最小化 / 还原时的淡入淡出；None 表示跟随系统。
    pub window_transition: Option<bool>,
    /// 从托盘图标、全局快捷键或开机恢复等入口打开窗口时淡入；
    /// 关闭时立即完全显示，仅在窗口过渡动画开启时生效。
    pub entry_fade: bool,
    /// 页面与弹窗过渡、侧栏选中标记滑动、图标微动效；None 表示跟随系统。
    pub ui_animation: Option<bool>,
}

impl Default for AnimationConfig {
    fn default() -> Self {
        Self {
            window_transition: None,
            entry_fade: true,
            ui_animation: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TrayConfig {
    /// 托盘右键菜单启用的可选条目：performance_mode / max_fan / extreme_mode。
    /// 未列出的条目不会出现在菜单中；显示主窗口、设备信息与退出始终保留。
    /// 旧配置里的 `autostart` 仍按 `extreme_mode` 处理。
    pub menu_items: Vec<String>,
    /// 从托盘恢复控制台窗口时自动关闭极致性能模式并恢复完整遥测（默认开启）。
    #[serde(default = "default_disable_extreme_on_show")]
    pub disable_extreme_on_show: bool,
    /// 托盘图标悬浮提示与右键菜单显示温度/功耗/风扇数据（默认开启）。
    /// 关闭后不再格式化托盘数据、不再调用 NIM_MODIFY 刷新提示，
    /// 并停止极致性能模式下的托盘低频硬件采样；菜单操作项保持可用。
    #[serde(default = "default_show_icon_data")]
    pub show_icon_data: bool,
}

fn default_disable_extreme_on_show() -> bool {
    true
}

fn default_show_icon_data() -> bool {
    true
}

impl Default for TrayConfig {
    fn default() -> Self {
        Self {
            menu_items: ["performance_mode", "max_fan", "extreme_mode"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            disable_extreme_on_show: default_disable_extreme_on_show(),
            show_icon_data: default_show_icon_data(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StartupConfig {
    pub boot_minimized: bool,
    pub auto_start: bool,
    pub advanced_fan: bool,
    pub advanced_cpu: bool,
    pub advanced_gpu: bool,
    pub smu_curve_all: bool,
    pub smu_curve_per_core: bool,
    pub keyboard_gradient: bool,
    pub cpu_curve_optimizer_per_core: bool,
    pub gpu_use_advanced_offsets: bool,
}

impl Default for StartupConfig {
    fn default() -> Self {
        Self {
            boot_minimized: false,
            auto_start: false,
            advanced_fan: false,
            advanced_cpu: false,
            advanced_gpu: false,
            smu_curve_all: false,
            smu_curve_per_core: false,
            keyboard_gradient: false,
            cpu_curve_optimizer_per_core: false,
            gpu_use_advanced_offsets: false,
        }
    }
}

/// OSD 浮窗外形样式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OsdStyle {
    /// 经典棱形金属飘带（原有样式）。
    #[default]
    Ribbon,
    /// 灵动胶囊：圆角药丸外形，表面为亚克力半透明质感（固定，不随背景质感变化）。
    Capsule,
    /// Smooth 胶囊：参考 fursonek/Smooth 的胶囊浮窗——玻璃底色 + 顶部高光 + 亮边，
    /// 配色随系统深浅色切换，并支持扩展信息 chip 行。
    SmoothPill,
}

impl OsdStyle {
    pub const ALL: [Self; 3] = [Self::Ribbon, Self::Capsule, Self::SmoothPill];

    pub fn label(self) -> &'static str {
        match self {
            Self::Ribbon => "经典棱形",
            Self::Capsule => "灵动胶囊",
            Self::SmoothPill => "Smooth 胶囊",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Ribbon => "金属斜切飘带，带顶部刻度条与图标",
            Self::Capsule => "圆角药丸浮窗，亚克力半透明质感",
            Self::SmoothPill => "Smooth 风格玻璃胶囊，深浅色自适应 + 信息 chip 行",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OsdConfig {
    pub enabled: bool,
    pub style: OsdStyle,
    pub show_volume: bool,
    pub show_lock_keys: bool,
    pub show_keyboard_backlight: bool,
    pub show_performance_mode: bool,
    pub show_perf_telemetry: bool,
    pub show_fn_lock: bool,
    pub show_touchpad: bool,
    pub show_media: bool,
    pub suppress_native_volume_osd: bool,
    pub animation_ms: u32,
    pub duration_ms: u32,
    pub poll_interval_ms: u32,
    pub position: String,
    pub custom_x: u8,
    pub custom_y: u8,
    pub opacity: u8,
    pub scale: u8,
}

impl Default for OsdConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            style: OsdStyle::Ribbon,
            show_volume: true,
            show_lock_keys: true,
            show_keyboard_backlight: true,
            show_performance_mode: true,
            show_perf_telemetry: true,
            show_fn_lock: true,
            show_touchpad: true,
            show_media: true,
            suppress_native_volume_osd: false,
            animation_ms: 480,
            duration_ms: 2000,
            poll_interval_ms: 1000,
            position: "TopCenter".into(),
            custom_x: 50,
            custom_y: 8,
            opacity: 90,
            scale: 150,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SmuConfig {
    pub stapm_limit: i32,
    pub stapm_time: i32,
    pub fast_limit: i32,
    pub slow_limit: i32,
    pub slow_time: i32,
    pub ppt_limit_rsmu: i32,
    pub vrm_current_mp1: i32,
    pub vrm_current_rsmu: i32,
    pub edc_limit_mp1: i32,
    pub edc_limit_rsmu: i32,
    pub temp_limit_mp1: i32,
    pub temp_limit_rsmu: i32,
    pub pbo_scalar: i32,
    pub oc_clk: i32,
    pub oc_volt: i32,
    pub curve_optimizer_all: i32,
    pub curve_optimizer_per_core: Vec<i32>,
    pub boot_apply_items: Vec<String>,
}

impl SmuConfig {
    pub fn is_boot_item(&self, key: &str) -> bool {
        self.boot_apply_items.iter().any(|item| item == key)
    }

    pub fn toggle_boot_item(&mut self, key: &str) -> bool {
        if let Some(pos) = self.boot_apply_items.iter().position(|item| item == key) {
            self.boot_apply_items.remove(pos);
            false
        } else {
            self.boot_apply_items.push(key.to_owned());
            true
        }
    }
}

impl Default for SmuConfig {
    fn default() -> Self {
        Self {
            stapm_limit: 0,
            stapm_time: 0,
            fast_limit: 0,
            slow_limit: 0,
            slow_time: 0,
            ppt_limit_rsmu: 0,
            vrm_current_mp1: 0,
            vrm_current_rsmu: 0,
            edc_limit_mp1: 0,
            edc_limit_rsmu: 0,
            temp_limit_mp1: 0,
            temp_limit_rsmu: 0,
            pbo_scalar: 0,
            oc_clk: 0,
            oc_volt: 0,
            curve_optimizer_all: 0,
            curve_optimizer_per_core: Vec::new(),
            boot_apply_items: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FanConfig {
    pub merge_curves: bool,
    pub manual_speed_rpm: u32,
    pub cpu_curve: Vec<FanPoint>,
    pub gpu_curve: Vec<FanPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FanPoint {
    pub temperature_c: u8,
    pub speed_rpm: u16,
}

impl Default for FanConfig {
    fn default() -> Self {
        Self {
            merge_curves: false,
            manual_speed_rpm: 1500,
            cpu_curve: vec![
                FanPoint {
                    temperature_c: 60,
                    speed_rpm: 1500,
                },
                FanPoint {
                    temperature_c: 65,
                    speed_rpm: 2104,
                },
                FanPoint {
                    temperature_c: 70,
                    speed_rpm: 2778,
                },
                FanPoint {
                    temperature_c: 75,
                    speed_rpm: 3158,
                },
                FanPoint {
                    temperature_c: 80,
                    speed_rpm: 3365,
                },
                FanPoint {
                    temperature_c: 86,
                    speed_rpm: 3607,
                },
                FanPoint {
                    temperature_c: 91,
                    speed_rpm: 3849,
                },
                FanPoint {
                    temperature_c: 94,
                    speed_rpm: 4828,
                },
                FanPoint {
                    temperature_c: 97,
                    speed_rpm: 5415,
                },
                FanPoint {
                    temperature_c: 100,
                    speed_rpm: 5800,
                },
            ],
            gpu_curve: vec![
                FanPoint {
                    temperature_c: 60,
                    speed_rpm: 3000,
                },
                FanPoint {
                    temperature_c: 65,
                    speed_rpm: 4000,
                },
                FanPoint {
                    temperature_c: 70,
                    speed_rpm: 4800,
                },
                FanPoint {
                    temperature_c: 75,
                    speed_rpm: 5000,
                },
                FanPoint {
                    temperature_c: 80,
                    speed_rpm: 5400,
                },
                FanPoint {
                    temperature_c: 87,
                    speed_rpm: 5800,
                },
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GpuConfig {
    pub selected_device_index: u32,
    pub core_clock_mhz: u32,
    pub memory_clock_mhz: u32,
    pub core_clock_offset_mhz: i32,
    pub memory_clock_offset_mhz: i32,
}

impl Default for GpuConfig {
    fn default() -> Self {
        Self {
            selected_device_index: 0,
            core_clock_mhz: 0,
            memory_clock_mhz: 0,
            core_clock_offset_mhz: 0,
            memory_clock_offset_mhz: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CpuConfig {
    pub selected_profile: String,
    pub default: CpuProfile,
    pub performance: CpuProfile,
    pub saving: CpuProfile,
    pub custom: CpuProfile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CpuProfile {
    pub long_power_watts: u8,
    pub short_power_watts: u8,
    pub temperature_limit_c: u8,
    pub max_frequency_mhz: u32,
    pub turbo_enabled: bool,
}

impl Default for CpuProfile {
    fn default() -> Self {
        Self {
            long_power_watts: 45,
            short_power_watts: 55,
            temperature_limit_c: 95,
            max_frequency_mhz: 4800,
            turbo_enabled: true,
        }
    }
}

impl Default for CpuConfig {
    fn default() -> Self {
        Self {
            selected_profile: "default".into(),
            default: CpuProfile::default(),
            performance: CpuProfile {
                long_power_watts: 65,
                short_power_watts: 90,
                temperature_limit_c: 95,
                max_frequency_mhz: 4700,
                turbo_enabled: true,
            },
            saving: CpuProfile {
                long_power_watts: 30,
                short_power_watts: 45,
                temperature_limit_c: 85,
                max_frequency_mhz: 3800,
                turbo_enabled: false,
            },
            custom: CpuProfile::default(),
        }
    }
}

/// 窗口背景材质（Windows 11 22H2 / build 22621+ 才真正生效，其余系统回退纯色）。
///
/// 序列化名：`mica` / `mica_alt` / `acrylic` / `smooth_glass` / `solid`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackdropMaterial {
    /// 云母（DWMSBT_MAINWINDOW）：桌面壁纸的柔化采样。
    #[default]
    Mica,
    /// 云母 Alt（DWMSBT_TABBEDWINDOW）：更明显的壁纸色差。
    MicaAlt,
    /// 亚克力（DWMSBT_TRANSIENTWINDOW）：桌面与后方窗口一起模糊。
    Acrylic,
    /// Smooth 玻璃：参考 fursonek/Smooth 的「实时模糊 backdrop + 轻着色 tint」玻璃层级，
    /// 叠层比标准亚克力更透，配色随系统深浅色即时切换。
    SmoothGlass,
    /// 纯色：不启用系统材质。
    Solid,
}

impl BackdropMaterial {
    pub const ALL: [Self; 5] = [
        Self::Mica,
        Self::MicaAlt,
        Self::Acrylic,
        Self::SmoothGlass,
        Self::Solid,
    ];

    /// 下拉选项显示名。
    pub fn label(self) -> &'static str {
        match self {
            Self::Mica => "Mica",
            Self::MicaAlt => "Mica Alt",
            Self::Acrylic => "亚克力（半透明）",
            Self::SmoothGlass => "Smooth 玻璃（自适应）",
            Self::Solid => "纯色",
        }
    }

    pub fn translucent(self) -> bool {
        self != Self::Solid
    }

    /// 下拉选项说明（外观页材质菜单）。
    pub fn description(self) -> &'static str {
        match self {
            Self::Mica => "桌面壁纸的柔化采样，Windows 11 云母",
            Self::MicaAlt => "壁纸色差更明显的云母变体",
            Self::Acrylic => "桌面与后方窗口实时模糊，半透明",
            Self::SmoothGlass => "实时模糊玻璃，叠层更轻透；配色随系统深浅色即时切换",
            Self::Solid => "不启用系统材质，纯色背景",
        }
    }
}

/// 背景色调：给侧边栏与顶栏着色（叠加在主题原色之上）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundTint {
    /// 默认：沿用主题自身的侧栏 / 顶栏配色。
    #[default]
    Default,
    /// 强调色：按当前强调色着色。
    Accent,
    /// 面板色：按卡片面板色着色。
    Panel,
    /// 纯白：浅色主题下使用纯白侧栏 / 顶栏（深色主题不适用，回退默认）。
    White,
}

impl BackgroundTint {
    pub const ALL: [Self; 4] = [Self::Default, Self::Accent, Self::Panel, Self::White];

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "默认",
            Self::Accent => "强调色",
            Self::Panel => "面板色",
            Self::White => "纯白",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    pub accent_color: String,
    pub background_color: String,
    pub sidebar_color: String,
    pub panel_color: String,
    pub text_color: String,
    pub muted_text_color: String,
    pub button_text_color: String,
    pub background_image: Option<PathBuf>,
    /// 主题包附带的 Hero 右侧插图（仅由主题包写入，空 = 使用波浪装饰）。
    #[serde(default)]
    pub hero_image: Option<PathBuf>,
    pub background_opacity: f32,
    pub preset: String,
    pub ui_scale: u8,
    pub theme: String,
    /// Windows 11 Mica 云母背景（旧字段，保留读写兼容；新配置请使用 `backdrop_material`）。
    #[serde(default)]
    pub mica_backdrop: bool,
    /// 背景材质：`mica` / `mica_alt` / `acrylic` / `solid`；缺省时由旧字段 `mica_backdrop` 推导。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop_material: Option<BackdropMaterial>,
    /// 背景色调：侧边栏与顶栏的着色方式。
    #[serde(default)]
    pub background_tint: BackgroundTint,
    #[serde(default)]
    pub sidebar_collapsed: bool,
    /// 主页 Hero 区图标 chip 配色（空串 = 使用默认派生色）。
    #[serde(default)]
    pub hero_cpu_color: String,
    #[serde(default)]
    pub hero_gpu_color: String,
    #[serde(default)]
    pub hero_mode_color: String,
    #[serde(default)]
    pub hero_title_color: String,
    pub window_width: u32,
    pub window_height: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PerformanceMode {
    Normal,
    Extreme,
}

impl Default for PerformanceMode {
    fn default() -> Self {
        Self::Normal
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            animation: AnimationConfig::default(),
            appearance: AppearanceConfig::default(),
            performance_mode: PerformanceMode::Normal,
            cpu: CpuConfig::default(),
            gpu: GpuConfig::default(),
            fan: FanConfig::default(),
            smu: SmuConfig::default(),
            osd: OsdConfig::default(),
            startup: StartupConfig::default(),
            tray: TrayConfig::default(),
            hotkeys: default_hotkeys(),
            debug_logging: false,
        }
    }
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            // 默认外观 = Windows 11 原生深色：卡片 + 发丝描边 + 云母，无壁纸。
            accent_color: "#4CC2FF".into(),
            background_color: "#1E1E1E".into(),
            sidebar_color: "#1A1A1A".into(),
            panel_color: "#2A2A2A".into(),
            text_color: "#FFFFFF".into(),
            muted_text_color: "#9D9D9D".into(),
            button_text_color: "#FFFFFF".into(),
            background_image: None,
            hero_image: None,
            background_opacity: 1.0,
            preset: "win11".into(),
            ui_scale: 100,
            theme: "dark".into(),
            mica_backdrop: true,
            backdrop_material: None,
            background_tint: BackgroundTint::Default,
            sidebar_collapsed: false,
            hero_cpu_color: String::new(),
            hero_gpu_color: String::new(),
            hero_mode_color: String::new(),
            hero_title_color: String::new(),
            window_width: 1180,
            window_height: 760,
        }
    }
}

impl AppearanceConfig {
    /// 当前生效的背景材质：优先新字段，旧配置缺失时按 `mica_backdrop` 推导。
    pub fn material(&self) -> BackdropMaterial {
        self.backdrop_material.unwrap_or(if self.mica_backdrop {
            BackdropMaterial::Mica
        } else {
            BackdropMaterial::Solid
        })
    }

    /// 选择背景材质，并同步旧字段 `mica_backdrop`（旧版本读回时不丢语义）。
    pub fn set_material(&mut self, material: BackdropMaterial) {
        self.backdrop_material = Some(material);
        self.mica_backdrop = material.translucent();
    }
}

impl AppConfig {
    pub fn load() -> Self {
        let path = Self::path();
        let mut config = if let Ok(text) = fs::read_to_string(path) {
            serde_json::from_str(&text).unwrap_or_default()
        } else {
            Self::load_original_yaml()
        };
        config.migrate_builtin_palette();
        config.sanitize_smu_limits();
        config.osd.scale = config.osd.scale.clamp(60, 200);
        config
    }

    fn sanitize_smu_limits(&mut self) {
        use crate::modules::ryzen_smu;
        let smu = &mut self.smu;
        for (target, min, max) in [
            (
                &mut smu.stapm_limit,
                ryzen_smu::MIN_POWER_W,
                ryzen_smu::MAX_POWER_W,
            ),
            (
                &mut smu.stapm_time,
                ryzen_smu::MIN_TIME_S,
                ryzen_smu::MAX_TIME_S,
            ),
            (
                &mut smu.fast_limit,
                ryzen_smu::MIN_POWER_W,
                ryzen_smu::MAX_POWER_W,
            ),
            (
                &mut smu.slow_limit,
                ryzen_smu::MIN_POWER_W,
                ryzen_smu::MAX_POWER_W,
            ),
            (
                &mut smu.slow_time,
                ryzen_smu::MIN_TIME_S,
                ryzen_smu::MAX_TIME_S,
            ),
            (
                &mut smu.ppt_limit_rsmu,
                ryzen_smu::MIN_POWER_W,
                ryzen_smu::MAX_POWER_W,
            ),
            (
                &mut smu.vrm_current_mp1,
                ryzen_smu::MIN_CURRENT_MA,
                ryzen_smu::MAX_CURRENT_MA,
            ),
            (
                &mut smu.vrm_current_rsmu,
                ryzen_smu::MIN_CURRENT_MA,
                ryzen_smu::MAX_CURRENT_MA,
            ),
            (
                &mut smu.edc_limit_mp1,
                ryzen_smu::MIN_CURRENT_MA,
                ryzen_smu::MAX_CURRENT_MA,
            ),
            (
                &mut smu.edc_limit_rsmu,
                ryzen_smu::MIN_CURRENT_MA,
                ryzen_smu::MAX_CURRENT_MA,
            ),
            (
                &mut smu.temp_limit_mp1,
                ryzen_smu::MIN_TEMP_C,
                ryzen_smu::MAX_TEMP_C,
            ),
            (
                &mut smu.temp_limit_rsmu,
                ryzen_smu::MIN_TEMP_C,
                ryzen_smu::MAX_TEMP_C,
            ),
            (
                &mut smu.pbo_scalar,
                ryzen_smu::MIN_PBO_SCALAR,
                ryzen_smu::MAX_PBO_SCALAR,
            ),
            (
                &mut smu.oc_volt,
                ryzen_smu::MIN_OC_VOLT_MV,
                ryzen_smu::MAX_OC_VOLT_MV,
            ),
        ] {
            if *target != 0 && (*target < min || *target > max) {
                *target = 0;
            }
        }
        smu.oc_clk = smu
            .oc_clk
            .clamp(ryzen_smu::MIN_OC_CLK_MHZ, ryzen_smu::MAX_OC_CLK_MHZ);
    }

    fn migrate_builtin_palette(&mut self) {
        let appearance = &mut self.appearance;
        let is_legacy_builtin = appearance.accent_color.eq_ignore_ascii_case("#2563EB")
            && appearance.background_color.eq_ignore_ascii_case("#0B1621")
            && appearance.sidebar_color.eq_ignore_ascii_case("#10202F")
            && appearance.panel_color.eq_ignore_ascii_case("#14283A")
            && appearance.text_color.eq_ignore_ascii_case("#F3F7FB")
            && appearance.muted_text_color.eq_ignore_ascii_case("#8AA5BD");
        if is_legacy_builtin && appearance.theme != "custom" {
            appearance.accent_color = "#3978D4".into();
            appearance.background_color = "#111315".into();
            appearance.sidebar_color = "#191B1E".into();
            appearance.panel_color = "#202327".into();
            appearance.text_color = "#F1F2F3".into();
            appearance.muted_text_color = "#A1A5AA".into();
        }
    }

    fn load_original_yaml() -> Self {
        let path = Self::path()
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("config.yaml");
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        let Ok(root) = serde_yaml::from_str::<serde_yaml::Value>(&text) else {
            return Self::default();
        };
        let mut config = Self::default();

        if let Some(app) = yaml_map(&root, "App") {
            if let Some(enabled) = yaml_bool(app, "ExtremePerformanceMode") {
                config.performance_mode = if enabled {
                    PerformanceMode::Extreme
                } else {
                    PerformanceMode::Normal
                };
            }
        }
        if let Some(appearance) = yaml_map(&root, "Appearance") {
            copy_yaml_string(
                appearance,
                "AccentColor",
                &mut config.appearance.accent_color,
            );
            copy_yaml_string(
                appearance,
                "BackgroundColor",
                &mut config.appearance.background_color,
            );
            copy_yaml_string(
                appearance,
                "AccentColor",
                &mut config.appearance.accent_color,
            );
            copy_yaml_string(appearance, "PanelColor", &mut config.appearance.panel_color);
            if let Some(theme) = yaml_string(appearance, "Theme") {
                config.appearance.theme = theme;
            }
            config.appearance.background_image =
                yaml_string(appearance, "BackgroundImageUrl").map(PathBuf::from);
            if let Some(opacity) = yaml_number(appearance, "BackgroundOpacity") {
                config.appearance.background_opacity = (opacity as f32 / 100.0).clamp(0.0, 1.0);
            }
            if let Some(scale) = yaml_number(appearance, "UiScale") {
                config.appearance.ui_scale = scale.clamp(80, 160) as u8;
            }
            if let Some(width) = yaml_number(appearance, "WindowWidth") {
                config.appearance.window_width = width.clamp(760, 4000) as u32;
            }
            if let Some(height) = yaml_number(appearance, "WindowHeight") {
                config.appearance.window_height = height.clamp(520, 3000) as u32;
            }
        }
        if let Some(cpu) = yaml_map(&root, "Cpu") {
            if let Some(profile) = yaml_string(cpu, "CpuProfile") {
                config.cpu.selected_profile = profile;
            }
            for (key, target) in [
                ("Default", &mut config.cpu.default),
                ("Performance", &mut config.cpu.performance),
                ("Saving", &mut config.cpu.saving),
                ("Custom", &mut config.cpu.custom),
            ] {
                if let Some(source) = cpu.get(key).and_then(serde_yaml::Value::as_mapping) {
                    if let Some(value) = yaml_number(source, "CpuLongPower") {
                        target.long_power_watts = value.clamp(5, 120) as u8;
                    }
                    if let Some(value) = yaml_number(source, "CpuShortPower") {
                        target.short_power_watts = value.clamp(5, 150) as u8;
                    }
                    if let Some(value) = yaml_number(source, "CpuTempWall") {
                        target.temperature_limit_c = value.clamp(60, 105) as u8;
                    }
                    if let Some(value) = yaml_number(source, "CpuMaxFrequency") {
                        target.max_frequency_mhz = value.clamp(2000, 6000) as u32;
                    }
                    if let Some(value) = yaml_bool(source, "CpuTurbo") {
                        target.turbo_enabled = value;
                    }
                }
            }
        }
        if let Some(gpu) = yaml_map(&root, "Gpu") {
            if let Some(value) = yaml_number(gpu, "GpuClock") {
                config.gpu.core_clock_mhz = value.max(0) as u32;
            }
            if let Some(value) = yaml_number(gpu, "MemoryClock") {
                config.gpu.memory_clock_mhz = value.max(0) as u32;
            }
            if let Some(value) = yaml_number(gpu, "CoreClockOffsetMhz") {
                config.gpu.core_clock_offset_mhz = value.clamp(-1000, 1000) as i32;
            }
            if let Some(value) = yaml_number(gpu, "MemoryClockOffsetMhz") {
                config.gpu.memory_clock_offset_mhz = value.clamp(-2000, 2000) as i32;
            }
        }
        if let Some(smu) = yaml_map(&root, "Smu") {
            use crate::modules::ryzen_smu;
            for (key, target, min, max) in [
                (
                    "StapmLimit",
                    &mut config.smu.stapm_limit,
                    ryzen_smu::MIN_POWER_W,
                    ryzen_smu::MAX_POWER_W,
                ),
                (
                    "StapmTime",
                    &mut config.smu.stapm_time,
                    ryzen_smu::MIN_TIME_S,
                    ryzen_smu::MAX_TIME_S,
                ),
                (
                    "FastLimit",
                    &mut config.smu.fast_limit,
                    ryzen_smu::MIN_POWER_W,
                    ryzen_smu::MAX_POWER_W,
                ),
                (
                    "SlowLimit",
                    &mut config.smu.slow_limit,
                    ryzen_smu::MIN_POWER_W,
                    ryzen_smu::MAX_POWER_W,
                ),
                (
                    "SlowTime",
                    &mut config.smu.slow_time,
                    ryzen_smu::MIN_TIME_S,
                    ryzen_smu::MAX_TIME_S,
                ),
                (
                    "PptLimitRsmu",
                    &mut config.smu.ppt_limit_rsmu,
                    ryzen_smu::MIN_POWER_W,
                    ryzen_smu::MAX_POWER_W,
                ),
                (
                    "VrmCurrentMp1",
                    &mut config.smu.vrm_current_mp1,
                    ryzen_smu::MIN_CURRENT_MA,
                    ryzen_smu::MAX_CURRENT_MA,
                ),
                (
                    "VrmCurrentRsmu",
                    &mut config.smu.vrm_current_rsmu,
                    ryzen_smu::MIN_CURRENT_MA,
                    ryzen_smu::MAX_CURRENT_MA,
                ),
                (
                    "EdcLimitMp1",
                    &mut config.smu.edc_limit_mp1,
                    ryzen_smu::MIN_CURRENT_MA,
                    ryzen_smu::MAX_CURRENT_MA,
                ),
                (
                    "EdcLimitRsmu",
                    &mut config.smu.edc_limit_rsmu,
                    ryzen_smu::MIN_CURRENT_MA,
                    ryzen_smu::MAX_CURRENT_MA,
                ),
                (
                    "TempLimitMp1",
                    &mut config.smu.temp_limit_mp1,
                    ryzen_smu::MIN_TEMP_C,
                    ryzen_smu::MAX_TEMP_C,
                ),
                (
                    "TempLimitRsmu",
                    &mut config.smu.temp_limit_rsmu,
                    ryzen_smu::MIN_TEMP_C,
                    ryzen_smu::MAX_TEMP_C,
                ),
                (
                    "PboScalar",
                    &mut config.smu.pbo_scalar,
                    ryzen_smu::MIN_PBO_SCALAR,
                    ryzen_smu::MAX_PBO_SCALAR,
                ),
                (
                    "OcVolt",
                    &mut config.smu.oc_volt,
                    ryzen_smu::MIN_OC_VOLT_MV,
                    ryzen_smu::MAX_OC_VOLT_MV,
                ),
            ] {
                if let Some(value) = yaml_number(smu, key) {
                    let v = value as i32;
                    // Preserve 0 ("keep firmware default") and drop unsafe non-zero values below floor.
                    *target = if v == 0 || v < min { 0 } else { v.min(max) };
                }
            }
            if let Some(value) = yaml_number(smu, "OcClk") {
                config.smu.oc_clk =
                    (value as i32).clamp(ryzen_smu::MIN_OC_CLK_MHZ, ryzen_smu::MAX_OC_CLK_MHZ);
            }
            if let Some(value) = yaml_number(smu, "CurveOptimizerAll") {
                config.smu.curve_optimizer_all = value.clamp(-100, 100) as i32;
            }
            if let Some(values) = smu
                .get("CurveOptimizerPerCore")
                .and_then(serde_yaml::Value::as_sequence)
            {
                config.smu.curve_optimizer_per_core = values
                    .iter()
                    .filter_map(serde_yaml::Value::as_i64)
                    .map(|value| value.clamp(-100, 100) as i32)
                    .collect();
            }
            if let Some(values) = smu
                .get("BootApplyItems")
                .and_then(serde_yaml::Value::as_sequence)
            {
                config.smu.boot_apply_items = values
                    .iter()
                    .filter_map(serde_yaml::Value::as_str)
                    .map(str::to_owned)
                    .collect();
            }
        }
        if let Some(fan) = yaml_map(&root, "Fan") {
            if let Some(merge) = yaml_bool(fan, "FanCurveMerge") {
                config.fan.merge_curves = merge;
            }
            if let Some(speed) = yaml_number(fan, "ManualFanSpeed") {
                config.fan.manual_speed_rpm = speed.clamp(0, 6800) as u32;
            }
            if let Some(points) = yaml_fan_points(fan, "CpuFanCurve") {
                config.fan.cpu_curve = points;
            }
            if let Some(points) = yaml_fan_points(fan, "GpuFanCurve") {
                config.fan.gpu_curve = points;
            }
        }
        if let Some(osd) = yaml_map(&root, "Osd") {
            macro_rules! copy_osd_bool {
                ($key:literal, $field:ident) => {
                    if let Some(value) = yaml_bool(osd, $key) {
                        config.osd.$field = value;
                    }
                };
            }
            copy_osd_bool!("Enabled", enabled);
            if let Some(value) = yaml_string(osd, "Style") {
                config.osd.style = match value.trim().to_ascii_lowercase().as_str() {
                    "capsule" | "island" | "灵动胶囊" => OsdStyle::Capsule,
                    "smooth" | "smooth_pill" | "smoothpill" | "smooth胶囊" => OsdStyle::SmoothPill,
                    _ => OsdStyle::Ribbon,
                };
            }
            copy_osd_bool!("ShowVolume", show_volume);
            copy_osd_bool!("ShowLockKeys", show_lock_keys);
            copy_osd_bool!("ShowKeyboardBacklight", show_keyboard_backlight);
            copy_osd_bool!("ShowPerformanceMode", show_performance_mode);
            copy_osd_bool!("ShowPerfTelemetry", show_perf_telemetry);
            copy_osd_bool!("ShowFnLock", show_fn_lock);
            copy_osd_bool!("ShowTouchpad", show_touchpad);
            copy_osd_bool!("ShowMedia", show_media);
            copy_osd_bool!("SuppressNativeVolumeOsd", suppress_native_volume_osd);
            if let Some(value) = yaml_number(osd, "AnimationMs") {
                config.osd.animation_ms = value.clamp(200, 3000) as u32;
            }
            if let Some(value) = yaml_number(osd, "DurationMs") {
                config.osd.duration_ms = value.clamp(500, 5000) as u32;
            }
            if let Some(value) = yaml_number(osd, "PollIntervalMs") {
                config.osd.poll_interval_ms = value.clamp(500, 5000) as u32;
            }
            if let Some(value) = yaml_string(osd, "Position") {
                config.osd.position = value;
            }
            for (key, target) in [
                ("CustomX", &mut config.osd.custom_x),
                ("CustomY", &mut config.osd.custom_y),
                ("Opacity", &mut config.osd.opacity),
                ("Scale", &mut config.osd.scale),
            ] {
                if let Some(value) = yaml_number(osd, key) {
                    *target = value.clamp(0, 255) as u8;
                }
            }
        }
        if let Some(app) = yaml_map(&root, "App") {
            macro_rules! copy_startup_bool {
                ($key:literal, $field:ident) => {
                    if let Some(value) = yaml_bool(app, $key) {
                        config.startup.$field = value;
                    }
                };
            }
            copy_startup_bool!("BootMinimized", boot_minimized);
            copy_startup_bool!("BootAdvancedFanControlSystem", advanced_fan);
            copy_startup_bool!("BootAdvancedCPUSystem", advanced_cpu);
            copy_startup_bool!("BootAdvancedGPUSystem", advanced_gpu);
            copy_startup_bool!("BootSetRyzenSmuCurveOptimizerAll", smu_curve_all);
            copy_startup_bool!("BootSetRyzenSmuCurveOptimizerPerCore", smu_curve_per_core);
            copy_startup_bool!("BootKeyboardGradient", keyboard_gradient);
            copy_startup_bool!("CpuCurveOptimizerPerCore", cpu_curve_optimizer_per_core);
            copy_startup_bool!("BootGpuUseAdvancedOffsets", gpu_use_advanced_offsets);
            if let Some(theme) = yaml_string(app, "Theme") {
                config.appearance.theme = theme;
            }
            if let Some(width) = yaml_number(app, "WindowWidth") {
                config.appearance.window_width = width.clamp(760, 4000) as u32;
            }
            if let Some(height) = yaml_number(app, "WindowHeight") {
                config.appearance.window_height = height.clamp(520, 3000) as u32;
            }
        }
        config
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }

        let text = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        fs::write(path, text).map_err(|error| error.to_string())
    }

    pub fn path() -> PathBuf {
        let base = std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("config").join("rust-controlforge.json")
    }
}

fn yaml_fan_points(value: &serde_yaml::Mapping, key: &str) -> Option<Vec<FanPoint>> {
    let points = value.get(key)?.as_sequence()?;
    let parsed = points
        .iter()
        .filter_map(|point| {
            let point = point.as_mapping()?;
            let temperature_c =
                yaml_number_any(point, &["temp", "Temp", "temperature", "Temperature"])?;
            let speed_rpm = yaml_number_any(point, &["speed", "Speed", "FanSpeed", "rpm"])?;
            Some(FanPoint {
                temperature_c: temperature_c.clamp(40, 105) as u8,
                speed_rpm: speed_rpm.clamp(0, 6800) as u16,
            })
        })
        .collect::<Vec<_>>();
    (!parsed.is_empty()).then_some(parsed)
}

fn yaml_number_any(value: &serde_yaml::Mapping, keys: &[&str]) -> Option<i64> {
    keys.iter().find_map(|key| value.get(*key)?.as_i64())
}

fn yaml_map<'a>(value: &'a serde_yaml::Value, key: &str) -> Option<&'a serde_yaml::Mapping> {
    value.get(key)?.as_mapping()
}

fn yaml_string(value: &serde_yaml::Mapping, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_owned)
}

fn yaml_number(value: &serde_yaml::Mapping, key: &str) -> Option<i64> {
    value.get(key)?.as_i64()
}

fn yaml_bool(value: &serde_yaml::Mapping, key: &str) -> Option<bool> {
    value.get(key)?.as_bool()
}

fn copy_yaml_string(value: &serde_yaml::Mapping, key: &str, target: &mut String) {
    if let Some(source) = yaml_string(value, key) {
        *target = source;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_material_and_osd_style_round_trip_through_json() {
        // Smooth 玻璃 / Smooth 胶囊：新变体必须能完整序列化并读回。
        for material in BackdropMaterial::ALL {
            let text = serde_json::to_string(&material).expect("serialize material");
            let parsed: BackdropMaterial =
                serde_json::from_str(&text).expect("deserialize material");
            assert_eq!(parsed, material);
        }
        assert_eq!(
            serde_json::to_string(&BackdropMaterial::SmoothGlass).unwrap(),
            "\"smooth_glass\""
        );
        for style in OsdStyle::ALL {
            let text = serde_json::to_string(&style).expect("serialize style");
            let parsed: OsdStyle = serde_json::from_str(&text).expect("deserialize style");
            assert_eq!(parsed, style);
        }
        assert_eq!(
            serde_json::to_string(&OsdStyle::SmoothPill).unwrap(),
            "\"smooth_pill\""
        );
    }

    #[test]
    fn legacy_yaml_osd_style_maps_smooth_aliases() {
        let yaml: serde_yaml::Value =
            serde_yaml::from_str("Osd:\n  Style: smooth胶囊\n").expect("yaml");
        let Some(root) = yaml.as_mapping() else {
            panic!("root mapping");
        };
        let Some(osd) = yaml_map(root, "Osd") else {
            panic!("osd mapping");
        };
        let style = yaml_string(osd, "Style").expect("style string");
        assert_eq!(
            match style.trim().to_ascii_lowercase().as_str() {
                "capsule" | "island" | "灵动胶囊" => OsdStyle::Capsule,
                "smooth" | "smooth_pill" | "smoothpill" | "smooth胶囊" => OsdStyle::SmoothPill,
                _ => OsdStyle::Ribbon,
            },
            OsdStyle::SmoothPill
        );
    }
}
