//! 自定义主题包：每个主题一个文件夹，内含 `theme.json`。
//!
//! 仅映射到现有外观颜色字段与背景配置，不加载脚本/CSS，不改动窗口圆角与图标。

use std::path::{Path, PathBuf};

use serde::Deserialize;

const DEFAULT_ACCENT: &str = "#2F86CE";
const DEFAULT_BACKGROUND: &str = "#000000";
const DEFAULT_SIDEBAR: &str = "#08090C";
const DEFAULT_PANEL: &str = "#101217";
const DEFAULT_TEXT: &str = "#F5F7FA";
const DEFAULT_MUTED: &str = "#8C96A6";

const TEMPLATE_JSON: &str = r##"{
  "id": "forge-blue",
  "name": "熔炉蓝",
  "accent_color": "#2F86CE",
  "background_color": "#03060B",
  "sidebar_color": "#070C14",
  "panel_color": "#0D1622",
  "text_color": "#F2F7FF",
  "muted_text_color": "#8AA0B8",
  "background_opacity": 0.86,
  "background_image": null,
  "hero_image": null,
  "hero": {
    "cpu_color": "#2F86CE",
    "gpu_color": "#2F86CE",
    "mode_color": "#2F86CE",
    "title_color": "#2F86CE"
  }
}"##;

#[derive(Debug, Clone)]
pub(super) struct ThemePack {
    pub id: String,
    pub name: String,
    pub accent_color: String,
    pub background_color: String,
    pub sidebar_color: String,
    pub panel_color: String,
    pub text_color: String,
    pub muted_text_color: String,
    pub background_opacity: f32,
    pub background_image: Option<PathBuf>,
    pub hero_image: Option<PathBuf>,
    pub hero_cpu_color: String,
    pub hero_gpu_color: String,
    pub hero_mode_color: String,
    pub hero_title_color: String,
}

/// 主页 Hero 区的独立配色（均可选，空串表示沿用默认派生色）。
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
struct ThemePackHeroFile {
    cpu_color: String,
    gpu_color: String,
    mode_color: String,
    title_color: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
struct ThemePackFile {
    id: String,
    name: String,
    accent_color: String,
    background_color: String,
    sidebar_color: String,
    panel_color: String,
    text_color: String,
    muted_text_color: String,
    background_opacity: f32,
    background_image: Option<String>,
    hero_image: Option<String>,
    hero: Option<ThemePackHeroFile>,
}

impl Default for ThemePackFile {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            accent_color: DEFAULT_ACCENT.into(),
            background_color: DEFAULT_BACKGROUND.into(),
            sidebar_color: DEFAULT_SIDEBAR.into(),
            panel_color: DEFAULT_PANEL.into(),
            text_color: DEFAULT_TEXT.into(),
            muted_text_color: DEFAULT_MUTED.into(),
            background_opacity: 0.85,
            background_image: None,
            hero_image: None,
            hero: None,
        }
    }
}

pub(super) fn themes_dir() -> PathBuf {
    let base = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("config").join("themes")
}

pub(super) fn themes_dir_display() -> String {
    themes_dir().display().to_string()
}

pub(super) fn open_themes_dir() {
    let dir = themes_dir();
    if let Err(error) = std::fs::create_dir_all(&dir) {
        crate::modules::diag::log_line("theme", &format!("创建主题目录失败：{error}"));
        return;
    }
    crate::modules::diag::open_folder(&dir);
}

/// 首次运行时写入一份可编辑的示例主题包。
pub(super) fn ensure_theme_template() {
    let dir = themes_dir().join("forge-blue");
    let path = dir.join("theme.json");
    if path.is_file() {
        return;
    }
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let _ = std::fs::write(path, TEMPLATE_JSON);
}

pub(super) fn load_theme_packs() -> Vec<ThemePack> {
    let root = themes_dir();
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut packs = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(dir.join("theme.json")) else {
            continue;
        };
        let Ok(parsed) = serde_json::from_str::<ThemePackFile>(&text) else {
            continue;
        };
        let Some(pack) = to_pack(parsed, &dir) else {
            continue;
        };
        if packs.iter().any(|existing: &ThemePack| existing.id == pack.id) {
            continue;
        }
        packs.push(pack);
    }
    packs.sort_by(|a, b| a.id.cmp(&b.id));
    packs
}

fn to_pack(file: ThemePackFile, dir: &Path) -> Option<ThemePack> {
    let folder_id = dir.file_name()?.to_string_lossy().to_ascii_lowercase();
    let file_id = file.id.trim().to_ascii_lowercase();
    let id = if is_valid_id(&file_id) {
        file_id
    } else if is_valid_id(&folder_id) {
        folder_id
    } else {
        return None;
    };
    let raw_name = file.name.trim();
    let name = if raw_name.is_empty() {
        id.clone()
    } else {
        raw_name.chars().take(24).collect()
    };
    let background_image = file.background_image.as_deref().and_then(|raw| {
        let raw = raw.trim();
        if raw.is_empty() {
            return None;
        }
        let path = Path::new(raw);
        let resolved = if path.is_absolute() {
            path.to_path_buf()
        } else {
            dir.join(path)
        };
        resolved.is_file().then_some(resolved)
    });
    let hero_image = file.hero_image.as_deref().and_then(|raw| {
        let raw = raw.trim();
        if raw.is_empty() {
            return None;
        }
        let path = Path::new(raw);
        let resolved = if path.is_absolute() {
            path.to_path_buf()
        } else {
            dir.join(path)
        };
        resolved.is_file().then_some(resolved)
    });
    let hero = file.hero.unwrap_or_default();
    Some(ThemePack {
        id,
        name,
        accent_color: normalize_hex(&file.accent_color, DEFAULT_ACCENT),
        background_color: normalize_hex(&file.background_color, DEFAULT_BACKGROUND),
        sidebar_color: normalize_hex(&file.sidebar_color, DEFAULT_SIDEBAR),
        panel_color: normalize_hex(&file.panel_color, DEFAULT_PANEL),
        text_color: normalize_hex(&file.text_color, DEFAULT_TEXT),
        muted_text_color: normalize_hex(&file.muted_text_color, DEFAULT_MUTED),
        background_opacity: file.background_opacity.clamp(0.0, 1.0),
        background_image,
        hero_image,
        hero_cpu_color: normalize_hex(&hero.cpu_color, ""),
        hero_gpu_color: normalize_hex(&hero.gpu_color, ""),
        hero_mode_color: normalize_hex(&hero.mode_color, ""),
        hero_title_color: normalize_hex(&hero.title_color, ""),
    })
}

fn is_valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 32
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn normalize_hex(value: &str, fallback: &str) -> String {
    let trimmed = value.trim();
    let trimmed = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if trimmed.len() == 6 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        format!("#{}", trimmed.to_ascii_uppercase())
    } else {
        fallback.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_hex_accepts_rrggbb_and_falls_back() {
        assert_eq!(normalize_hex(" #aabbcc ", "#000000"), "#AABBCC");
        assert_eq!(normalize_hex("not-a-color", "#112233"), "#112233");
        assert_eq!(normalize_hex("#12345", "#112233"), "#112233");
        assert_eq!(normalize_hex("", "#112233"), "#112233");
    }

    #[test]
    fn ids_must_be_safe_short_tokens() {
        assert!(is_valid_id("forge-blue"));
        assert!(is_valid_id("theme_01"));
        assert!(!is_valid_id(""));
        assert!(!is_valid_id("has space"));
        assert!(!is_valid_id("../../escape"));
        assert!(!is_valid_id(&"a".repeat(33)));
    }

    #[test]
    fn theme_file_uses_defaults_and_clamps_opacity() {
        let parsed: ThemePackFile = serde_json::from_str(
            r##"{"id":"My-Theme","name":"测试主题","accent_color":"#aabbcc","background_opacity":3.0}"##,
        )
        .unwrap();
        let pack = to_pack(parsed, Path::new("my-theme")).unwrap();
        assert_eq!(pack.id, "my-theme");
        assert_eq!(pack.name, "测试主题");
        assert_eq!(pack.accent_color, "#AABBCC");
        assert_eq!(pack.background_color, DEFAULT_BACKGROUND);
        assert_eq!(pack.background_opacity, 1.0);
        assert!(pack.background_image.is_none());
        assert!(pack.hero_image.is_none());
    }

    #[test]
    fn hero_image_resolves_relative_to_theme_dir_when_present() {
        let dir = std::env::temp_dir().join(format!("forge-theme-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("hero.jpg"), b"stub");
        let parsed: ThemePackFile = serde_json::from_str(r#"{"hero_image":"hero.jpg"}"#).unwrap();
        let pack = to_pack(parsed, &dir).unwrap();
        assert_eq!(pack.hero_image.as_deref(), Some(dir.join("hero.jpg").as_path()));
        // 缺失文件不写入配置（视为未设置，回退波浪装饰）。
        let parsed: ThemePackFile = serde_json::from_str(r#"{"hero_image":"missing.jpg"}"#).unwrap();
        assert!(to_pack(parsed, &dir).unwrap().hero_image.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_id_falls_back_to_folder_name_and_rejects_bad_folder() {
        let parsed: ThemePackFile = serde_json::from_str(r##"{"name":"X"}"##).unwrap();
        assert_eq!(to_pack(parsed.clone(), Path::new("folder-id")).unwrap().id, "folder-id");
        assert!(to_pack(parsed, Path::new("bad folder")).is_none());
    }
}
