//! 窗口背景材质（Mica / Mica Alt / 亚克力 / 纯色）的运行时应用。
//!
//! 设计参考 Koimsurai/Arke 的外观设置（材质枚举 + 色调 + 半透明叠层），
//! 实现为本项目独立编写的 Win32 / GPUI 调用，不复制 AGPL 代码：
//! - Mica / Mica Alt 走 GPUI 0.3.0 自带的 `Window::set_background_appearance`；
//! - 亚克力在 GPUI 0.3.0 中尚无枚举变体，直接对窗口使用 DWM 的
//!   `DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW (3)`；
//! - `DWMWA_SYSTEMBACKDROP_TYPE` 需要 Windows 11 22H2（build 22621+），
//!   更早的系统一律回退纯色；
//! - 深色材质由 `DWMWA_USE_IMMERSIVE_DARK_MODE` 控制，跟随应用内深浅色。

use crate::config::BackdropMaterial;
use gpui::{Window, WindowBackgroundAppearance};

/// DWMWA_USE_IMMERSIVE_DARK_MODE（Win10 20H1 起为 20）。
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
/// DWMWA_SYSTEMBACKDROP_TYPE。
const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
/// DWMSBT_NONE：关闭系统背景素材。
const DWMSBT_NONE: u32 = 1;
/// DWMSBT_TRANSIENTWINDOW：亚克力（桌面与后方窗口一起模糊）。
const DWMSBT_TRANSIENTWINDOW: u32 = 3;

#[cfg(target_os = "windows")]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: isize,
        attribute: u32,
        value: *const core::ffi::c_void,
        size: u32,
    ) -> i32;
}

/// 当前 Windows 构建号（`RtlGetVersion`，不受兼容性清单影响）。
pub(super) fn windows_build() -> u32 {
    #[cfg(target_os = "windows")]
    {
        use std::sync::OnceLock;
        static BUILD: OnceLock<u32> = OnceLock::new();
        *BUILD.get_or_init(|| unsafe {
            #[repr(C)]
            struct OsVersionInfoW {
                size: u32,
                major: u32,
                minor: u32,
                build: u32,
                platform_id: u32,
                csd: [u16; 128],
            }
            #[link(name = "ntdll")]
            extern "system" {
                fn RtlGetVersion(info: *mut OsVersionInfoW) -> i32;
            }
            let mut info = OsVersionInfoW {
                size: std::mem::size_of::<OsVersionInfoW>() as u32,
                major: 0,
                minor: 0,
                build: 0,
                platform_id: 0,
                csd: [0; 128],
            };
            if RtlGetVersion(&mut info) == 0 {
                info.build
            } else {
                0
            }
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        0
    }
}

/// 系统实际可用的材质：非 Win11 22H2+ 时任何材质都回退纯色。
pub(super) fn effective(material: BackdropMaterial) -> BackdropMaterial {
    if material.translucent() && windows_build() >= 22621 {
        material
    } else {
        BackdropMaterial::Solid
    }
}

/// 根背景叠层不透明度：保留系统材质透出，同时压住壁纸色差保证文字可读。
pub(super) fn base_wash(material: BackdropMaterial) -> f32 {
    match material {
        BackdropMaterial::Mica => 0.55,
        BackdropMaterial::MicaAlt => 0.52,
        BackdropMaterial::Acrylic => 0.66,
        // Smooth 玻璃：参考 Smooth 的「backdrop + 轻 tint」层级，叠层更透，
        // 让实时模糊的桌面与后方窗口更多地透出来。
        BackdropMaterial::SmoothGlass => 0.45,
        BackdropMaterial::Solid => 1.0,
    }
}

/// 侧边栏 / 顶栏叠层不透明度（未着色时）。
pub(super) fn frame_wash(material: BackdropMaterial) -> f32 {
    match material {
        BackdropMaterial::Mica => 0.50,
        BackdropMaterial::MicaAlt => 0.54,
        BackdropMaterial::Acrylic => 0.64,
        BackdropMaterial::SmoothGlass => 0.42,
        BackdropMaterial::Solid => 1.0,
    }
}

/// 侧边栏 / 顶栏着色后的叠层不透明度：颜色被材质冲淡，需要更厚才看得出色调。
pub(super) const TINTED_FRAME_WASH: f32 = 0.74;

/// 卡片面板在材质模式下的不透明度（亚克力更杂，压得更实）。
pub(super) fn panel_wash(material: BackdropMaterial) -> f32 {
    match material {
        BackdropMaterial::Mica | BackdropMaterial::MicaAlt => 0.84,
        BackdropMaterial::Acrylic => 0.90,
        BackdropMaterial::SmoothGlass => 0.82,
        BackdropMaterial::Solid => 1.0,
    }
}

#[cfg(target_os = "windows")]
fn set_system_backdrop(hwnd: isize, kind: u32) {
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &kind as *const u32 as *const core::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

#[cfg(not(target_os = "windows"))]
fn set_system_backdrop(_hwnd: isize, _kind: u32) {}

/// 立即把材质应用到窗口（无需重启）。`dark` 同时决定 DWM 材质与边框的深浅。
pub(super) fn apply(window: &mut Window, requested: BackdropMaterial, dark: bool) {
    let material = effective(requested);
    let Some(hwnd) = super::win32_hwnd(window) else {
        apply_gpui_only(window, material);
        return;
    };
    #[cfg(target_os = "windows")]
    unsafe {
        let flag: i32 = i32::from(dark);
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &flag as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }
    match material {
        BackdropMaterial::Mica => {
            window.set_background_appearance(WindowBackgroundAppearance::MicaBackdrop);
        }
        BackdropMaterial::MicaAlt => {
            window.set_background_appearance(WindowBackgroundAppearance::MicaAltBackdrop);
        }
        BackdropMaterial::Acrylic | BackdropMaterial::SmoothGlass => {
            // GPUI 0.3.0 没有 Acrylic 变体，但渲染器只有非 Opaque 才清成透明（0,0,0,0），
            // 系统材质才能透出来。因此先让 GPUI 进入 MicaBackdrop 状态（透明清屏），
            // 再把 DWM 素材类型改成 DWMSBT_TRANSIENTWINDOW(3) 即亚克力实时模糊。
            // Smooth 玻璃走同一条 DWM 路径，深浅色由调用方的 dark 标志驱动
            // （配合主窗口 WM_SETTINGCHANGE 监听即可随系统深浅色即时切换）。
            window.set_background_appearance(WindowBackgroundAppearance::MicaBackdrop);
            set_system_backdrop(hwnd, DWMSBT_TRANSIENTWINDOW);
        }
        BackdropMaterial::Solid => {
            window.set_background_appearance(WindowBackgroundAppearance::Opaque);
            set_system_backdrop(hwnd, DWMSBT_NONE);
        }
    }
    let _ = dark;
}

fn apply_gpui_only(window: &mut Window, material: BackdropMaterial) {
    window.set_background_appearance(match material {
        BackdropMaterial::Mica => WindowBackgroundAppearance::MicaBackdrop,
        BackdropMaterial::MicaAlt => WindowBackgroundAppearance::MicaAltBackdrop,
        BackdropMaterial::Acrylic | BackdropMaterial::SmoothGlass | BackdropMaterial::Solid => {
            WindowBackgroundAppearance::Opaque
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_material_washes_are_bounded() {
        for material in BackdropMaterial::ALL {
            for wash in [base_wash(material), frame_wash(material), panel_wash(material)] {
                assert!((0.0..=1.0).contains(&wash), "{material:?} wash {wash}");
            }
        }
    }

    #[test]
    fn smooth_glass_is_lighter_than_acrylic() {
        // Smooth 玻璃的核心差异：叠层更轻透，让实时模糊更多地透出来。
        assert!(base_wash(BackdropMaterial::SmoothGlass) < base_wash(BackdropMaterial::Acrylic));
        assert!(
            frame_wash(BackdropMaterial::SmoothGlass) < frame_wash(BackdropMaterial::Acrylic)
        );
        assert!(
            panel_wash(BackdropMaterial::SmoothGlass) < panel_wash(BackdropMaterial::Acrylic)
        );
    }
}
