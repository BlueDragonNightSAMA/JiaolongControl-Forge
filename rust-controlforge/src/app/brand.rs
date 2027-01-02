use std::{fs, path::PathBuf};

#[derive(Clone, Copy)]
pub(super) struct ThemePreset {
    pub key: &'static str,
    pub label: &'static str,
    pub accent: &'static str,
    pub background: &'static str,
    pub sidebar: &'static str,
    pub panel: &'static str,
    pub text: &'static str,
    pub muted: &'static str,
    pub opacity: f32,
    pub bg_file: &'static str,
}

/// 内置预设仅保留 Windows 11 原生系（深色为默认，浅色由 is_light_theme 分支提供，
/// 跟随系统自动切换）。旧壁纸预设已移除，个性外观改走自定义主题包。
pub(super) const THEME_PRESETS: [ThemePreset; 1] = [
    // Windows 11 Fluent 风格：无壁纸（bg_file 为空 => 不渲染背景图层），
    // 卡片 + 发丝描边 + Mica 云母，观感对齐系统原生设置页。
    ThemePreset {
        key: "win11",
        label: "Windows 11 原生",
        accent: "#0067C0",
        background: "#F3F3F3",
        sidebar: "#EBEBEB",
        panel: "#FFFFFF",
        text: "#1A1A1A",
        muted: "#616161",
        opacity: 1.0,
        bg_file: "",
    },
];

const LOGO_ICON_BYTES: &[u8] = include_bytes!("../../assets/logo_icon.png");
const LOGO_ICO_BYTES: &[u8] = include_bytes!("../../assets/logo.ico");
const BG_MINIMAL_BYTES: &[u8] = include_bytes!("../../assets/bg_minimal.jpg");
const BG_WATERMARK_BYTES: &[u8] = include_bytes!("../../assets/bg_watermark.jpg");
const UPSTREAM_AVATAR_BYTES: &[u8] = include_bytes!("../../assets/author_upstream.jpg");
const BATTERY_AUTHOR_AVATAR_BYTES: &[u8] = include_bytes!("../../assets/author_battery.jpg");

pub(crate) fn assets_dir() -> PathBuf {
    let base = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(std::path::Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("assets")
}

/// Write embedded official logo and preset wallpapers next to the executable if missing.
pub(crate) fn ensure_brand_assets() {
    let dir = assets_dir();
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    for (name, bytes) in [
        ("logo_icon.png", LOGO_ICON_BYTES),
        ("logo.ico", LOGO_ICO_BYTES),
        ("bg_minimal.jpg", BG_MINIMAL_BYTES),
        ("bg_watermark.jpg", BG_WATERMARK_BYTES),
        ("author_upstream.jpg", UPSTREAM_AVATAR_BYTES),
        ("author_battery.jpg", BATTERY_AUTHOR_AVATAR_BYTES),
    ] {
        let path = dir.join(name);
        let needs_write = fs::metadata(&path)
            .map(|meta| meta.len() != bytes.len() as u64)
            .unwrap_or(true);
        if needs_write {
            let _ = fs::write(path, bytes);
        }
    }
}

/// Locked official dragon-head emblem (kept for asset compatibility; in-app UI uses `logo_vector`).
#[allow(dead_code)]
pub(super) fn logo_icon_path() -> PathBuf {
    assets_dir().join("logo_icon.png")
}

pub(super) fn upstream_avatar_path() -> PathBuf {
    assets_dir().join("author_upstream.jpg")
}

/// 电池阈值原作者（Zcodeoooo / 哦啵啵啵oo）头像，随上游 v0.2.3 合并。
pub(super) fn battery_author_avatar_path() -> PathBuf {
    assets_dir().join("author_battery.jpg")
}

pub(super) fn preset_by_key(key: &str) -> &'static ThemePreset {
    THEME_PRESETS
        .iter()
        .find(|preset| preset.key == key)
        .unwrap_or(&THEME_PRESETS[0])
}

pub(super) fn preset_background_path(key: &str) -> PathBuf {
    assets_dir().join(preset_by_key(key).bg_file)
}

pub(crate) fn ico_path() -> PathBuf {
    assets_dir().join("logo.ico")
}
