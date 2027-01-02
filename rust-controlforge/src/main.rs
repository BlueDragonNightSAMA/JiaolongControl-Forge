#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod config;
mod modules;

use gpui::{
    px, App, AppContext, Bounds, Size, TaskExt as _, WindowBackgroundAppearance, WindowBounds,
    WindowOptions,
};
use gpui_platform::application;
use std::env;
use std::time::Duration;

fn main() {
    modules::diag::install_panic_hook();
    modules::diag::log_line(
        "app",
        &format!(
            "启动 JiaoLong Control-Forge v{}（exe={}）",
            app::APP_VERSION,
            std::env::current_exe()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|_| "unknown".into())
        ),
    );
    app::ensure_brand_assets();
    application().run(|cx: &mut App| {
        cx.set_app_identity("JiaoLong.ControlForge", "JiaoLong Control-Forge");
        #[cfg(feature = "visual-tests")]
        if env::args().any(|arg| arg == "--render-ui") {
            cx.spawn(async move |cx| {
                app::render_fixtures(cx).await;
                cx.update(|app| app.quit());
            })
            .detach();
            return;
        }
        let saved_config = config::AppConfig::load();
        modules::tray::set_icon_data_enabled(saved_config.tray.show_icon_data);
        let appearance = saved_config.appearance;
        let bounds = Bounds::centered(
            None,
            Size::new(
                px(appearance.window_width as f32),
                px(appearance.window_height as f32),
            ),
            cx,
        );

        let args: Vec<String> = env::args().collect();
        let boot_mode = args.iter().any(|arg| arg.eq_ignore_ascii_case("--boot"));
        let force_extreme = args.iter().any(|arg| {
            arg.eq_ignore_ascii_case("--extreme-performance")
                || arg.eq_ignore_ascii_case("--performance")
        });
        let mode_override = force_extreme.then_some(true);
        let is_extreme =
            force_extreme || saved_config.performance_mode == config::PerformanceMode::Extreme;
        let material = appearance.material();
        let boot_minimized = boot_mode && (saved_config.startup.boot_minimized || is_extreme);
        let window_background = match material {
            config::BackdropMaterial::Mica => WindowBackgroundAppearance::MicaBackdrop,
            config::BackdropMaterial::MicaAlt => WindowBackgroundAppearance::MicaAltBackdrop,
            // 亚克力 / Smooth 玻璃与纯色都先用 Opaque 创建，首帧渲染时再由 app::backdrop 统一应用。
            config::BackdropMaterial::Acrylic
            | config::BackdropMaterial::SmoothGlass
            | config::BackdropMaterial::Solid => WindowBackgroundAppearance::Opaque,
        };

        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                show: !boot_minimized,
                focus: !boot_minimized,
                is_resizable: true,
                is_minimizable: true,
                window_min_size: Some(Size::new(px(900.0), px(600.0))),
                window_background,
                inactive_frame_interval: Some(Duration::from_millis(if is_extreme {
                    500
                } else {
                    100
                })),
                ..Default::default()
            },
            move |window, cx| {
                window.set_window_title("JiaoLong Control-Forge");
                app::apply_window_icon(window);
                app::init_system_tray(window);
                window.on_window_should_close(cx, |_, _| !modules::tray::hide_main_window());
                cx.new(|cx| app::ControlForgeApp::new(window, cx, mode_override))
            },
        )
        .detach_and_log_err(cx);

        cx.activate(true);
    });
}
