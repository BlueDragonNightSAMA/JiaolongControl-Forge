use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

struct GradientService {
    running: std::sync::Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    restore: (u8, u8, u8),
}

static SERVICE: OnceLock<Mutex<Option<GradientService>>> = OnceLock::new();

pub fn is_running() -> bool {
    SERVICE
        .get()
        .and_then(|service| service.lock().ok())
        .and_then(|service| {
            service
                .as_ref()
                .map(|value| value.running.load(Ordering::Relaxed))
        })
        .unwrap_or(false)
}

pub fn start(anchor: (u8, u8, u8)) -> Result<(), String> {
    let service = SERVICE.get_or_init(|| Mutex::new(None));
    let mut service = service
        .lock()
        .map_err(|_| "键盘渐变服务锁异常".to_owned())?;
    if service
        .as_ref()
        .is_some_and(|value| value.running.load(Ordering::Relaxed))
    {
        return Ok(());
    }
    if let Some(mut old) = service.take() {
        old.running.store(false, Ordering::Relaxed);
        if let Some(worker) = old.worker.take() {
            let _ = worker.join();
        }
    }

    let running = std::sync::Arc::new(AtomicBool::new(true));
    let loop_running = running.clone();
    let worker = thread::spawn(move || {
        let (hue, _, value) = rgb_to_hsv(anchor.0, anchor.1, anchor.2);
        let value = value.max(0.35);
        let mut index = 0u32;
        while loop_running.load(Ordering::Relaxed) {
            let color = hsv_to_rgb((hue + index as f32 * 6.0) % 360.0, 1.0, value);
            let _ = crate::modules::oem::set_keyboard_color(color.0, color.1, color.2);
            index = (index + 1) % 60;
            thread::sleep(Duration::from_millis(100));
        }
    });
    *service = Some(GradientService {
        running,
        worker: Some(worker),
        restore: anchor,
    });
    Ok(())
}

pub fn stop() -> Result<(), String> {
    let service = SERVICE.get_or_init(|| Mutex::new(None));
    let mut service = service
        .lock()
        .map_err(|_| "键盘渐变服务锁异常".to_owned())?;
    let Some(mut current) = service.take() else {
        return Ok(());
    };
    current.running.store(false, Ordering::Relaxed);
    if let Some(worker) = current.worker.take() {
        let _ = worker.join();
    }
    crate::modules::oem::set_keyboard_color(current.restore.0, current.restore.1, current.restore.2)
}

fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta == 0.0 {
        0.0
    } else if max == r {
        (60.0 * ((g - b) / delta)).rem_euclid(360.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let saturation = if max == 0.0 { 0.0 } else { delta / max };
    (hue, saturation, max)
}

fn hsv_to_rgb(hue: f32, saturation: f32, value: f32) -> (u8, u8, u8) {
    let c = value * saturation;
    let x = c * (1.0 - ((hue / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = value - c;
    let (r, g, b) = if hue < 60.0 {
        (c, x, 0.0)
    } else if hue < 120.0 {
        (x, c, 0.0)
    } else if hue < 180.0 {
        (0.0, c, x)
    } else if hue < 240.0 {
        (0.0, x, c)
    } else if hue < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    (
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
    )
}
