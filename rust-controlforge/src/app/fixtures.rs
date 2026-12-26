//! Offscreen UI check: cargo run --features visual-tests -- --render-ui
use super::*;

pub async fn render_fixtures(cx: &mut gpui::AsyncApp) {
    std::fs::create_dir_all("target/ui").unwrap();
    for (width, height, theme, scale) in [
        (1180, 760, "dark", 100),
        (900, 600, "light", 125),
        (1440, 900, "light", 100),
    ] {
        let bounds = cx.update(|cx| {
            Bounds::centered(None, Size::new(px(width as f32), px(height as f32)), cx)
        });
        let handle=cx.open_window(WindowOptions{show:false,focus:false,titlebar:None,window_bounds:Some(WindowBounds::Windowed(bounds)),..Default::default()},move |window,cx|cx.new(|cx|{
            let mut app=ControlForgeApp::new(window,cx,Some(false));
            app.config=AppConfig::default();app.cpu_draft=app.config.cpu.clone();app.config.appearance.theme=theme.into();app.config.appearance.ui_scale=scale;
            app.smu_core_count=12;
            app.config.smu.curve_optimizer_per_core=vec![0;12];
            app.config.smu.curve_optimizer_per_core[2]=-5;
            app.config.smu.stapm_limit=45;
            app.config.smu.fast_limit=80;
            app.config.smu.slow_limit=55;
            app.config.smu.stapm_time=100;
            app.config.smu.slow_time=60;
            app.config.smu.ppt_limit_rsmu=80;
            app.config.smu.vrm_current_mp1=120000;
            app.config.smu.vrm_current_rsmu=120000;
            app.config.smu.edc_limit_mp1=150000;
            app.config.smu.edc_limit_rsmu=150000;
            app.config.smu.temp_limit_mp1=90;
            app.config.smu.temp_limit_rsmu=90;
            app.config.smu.oc_clk=-125;
            app.selected_limit=9;
            app.selected_core=2;
            app.selected_node=3;
            app.config.osd.position="Custom".into();
            app.notification_history.clear();
            app.system_overview=Some(SystemOverview{cpu_name:"AMD Ryzen 9 7845HX with Radeon Graphics".into(),cpu_core_count:12,gpu_name:"NVIDIA GeForce RTX 4070 Laptop GPU".into(),os_version:"Windows 11 Pro".into(),memory_info:"32 GB 5200 MHz".into()});
            app.gpu_devices.push("NVIDIA GeForce RTX 4070 Laptop GPU".into());
            use crate::modules::nvapi::{VfPoint,GpuCurveStatus};
            app.gpu_curve_message="NVIDIA GeForce RTX 4070 Laptop GPU · 示例数据".into();
            app.gpu_curve_status=Some(GpuCurveStatus{
                gpu_name:app.gpu_devices[0].clone(),supported:true,reason:None,
                points:(0..40).map(|i|VfPoint{millivolts:600+15*i,megahertz:(1000+55*i).min(2450)}).collect(),
                core_offset_mhz:0,core_offset_min_mhz:-500,core_offset_max_mhz:500,
                memory_offset_mhz:0,memory_offset_min_mhz:-1000,memory_offset_max_mhz:1000,
                base_memory_clock_mhz:8000,operating_point:Some(VfPoint{millivolts:900,megahertz:2100})
            });
            app.telemetry=Some(serde_json::from_value(serde_json::json!({"cpu_temperature_c":61,"gpu_temperature_c":48,"cpu_usage_percent":32,"gpu_usage_percent":15,"cpu_frequency_mhz":3900,"cpu_voltage_v":1.03,"cpu_package_power_watts":33,"performance_mode":0,"gpu_memory_usage_percent":25,"gpu_core_clock_mhz":2100,"gpu_memory_clock_mhz":8200,"gpu_fan_percent":30,"cpu_fan_rpm":2400,"gpu_fan_rpm":2100})).unwrap());
            app.telemetry_message="示例数据".into();
            for i in 0..60 {let v=(i as f64/4.).sin(); app.cpu_power_history.push_back(Some(33.+v*8.));app.telemetry_history.push_back((Some(61.+v*10.),Some(48.-v*4.)));app.fan_history.push_back((Some(2400.+v*300.),Some(2100.-v*200.)));app.gpu_telemetry_history.push_back([Some(15.+v*10.),Some(25.-v*5.),Some(2100.+v*100.),Some(8200.),Some(48.-v*4.),Some(30.)]);}
            app
        })).await.unwrap();
        handle
            .update(cx, |_, window, _| {
                window.resize(Size::new(px(width as f32), px(height as f32)))
            })
            .unwrap();
        cx.background_executor()
            .timer(std::time::Duration::from_millis(100))
            .await;
        handle
            .update(cx, |_, window, _| {
                println!("{width}: {:?}", window.viewport_size())
            })
            .unwrap();
        use Section::*;
        let pages = [
            Page::Dashboard,
            Page::Cpu,
            Page::Gpu,
            Page::Appearance,
            Page::FanCurve,
            Page::Fan,
            Page::Keyboard,
            Page::Osd,
            Page::General,
            Page::Settings,
            Page::RyzenSmu,
        ];
        let variants = [
            (Page::RyzenSmu, Limits),
            (Page::RyzenSmu, Telemetry),
            (Page::Gpu, Tuning),
            (Page::Settings, Startup),
            (Page::Settings, Performance),
            (Page::Osd, Layout),
            (Page::Osd, Preview),
        ];
        for (page, section) in pages
            .into_iter()
            .map(|p| (p, None))
            .chain(variants.into_iter().map(|(p, s)| (p, Some(s))))
        {
            let name = section
                .map(|key| format!("{page:?}-{key:?}"))
                .unwrap_or_else(|| format!("{page:?}"));
            handle
                .update(cx, |app, _, cx| {
                    app.page = page;
                    if let Some(key) = section {
                        app.sections.select(page, key);
                        assert_eq!(app.sections.current(page), Some(key));
                    }
                    cx.notify();
                })
                .unwrap();
            cx.update_window(handle.into(), |_, window, cx| {
                window.draw(cx).clear(cx);
                window
                    .render_to_image()
                    .unwrap()
                    .save(format!("target/ui/{width}-{name}.png"))
                    .unwrap();
            })
            .unwrap();
        }
    }
}
