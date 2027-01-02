//! 应用内「背景图片 / GIF」选择浮层（纯 Rust + GPUI）。
//!
//! 原实现通过后台线程调用系统 `IFileOpenDialog`，但在本进程（GPUI + DWM 材质）里
//! Shell 公共对话框会被系统创建成不可见窗口；从外部强制 `ShowWindow` 后对话框
//! 虽然可见，但内容区（`DUIViewWndClassName`）始终为空、无法浏览文件（实机复现）。
//! 因此这里提供应用内自绘的文件选择浮层：快速位置 + 目录浏览 + 图片筛选 + 预览，
//! 交互风格与控制台一致，也不再依赖系统对话框。

use super::*;
use std::path::{Path, PathBuf};

/// 支持的背景图片扩展名（与界面提示保持一致）。
pub(super) const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "bmp", "gif", "webp"];

pub(super) fn is_supported_image(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| {
            IMAGE_EXTENSIONS
                .iter()
                .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        })
        .unwrap_or(false)
}

pub(super) struct PickerEntry {
    pub(super) name: String,
    pub(super) path: PathBuf,
    pub(super) is_dir: bool,
}

/// 文件选择浮层状态。
pub(super) struct FilePicker {
    pub(super) dir: PathBuf,
    pub(super) entries: Vec<PickerEntry>,
    pub(super) selected: Option<PathBuf>,
    pub(super) error: Option<String>,
    pub(super) scroll: ScrollHandle,
    /// 左侧快速位置（名称, 路径）。
    pub(super) quick: Vec<(String, PathBuf)>,
}

impl FilePicker {
    /// 打开选择器：优先上次背景图所在目录，其次「图片」，最后用户主目录。
    pub(super) fn open(start: Option<PathBuf>) -> Self {
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let pictures = home.join("Pictures");
        let dir = start
            .filter(|path| path.is_dir())
            .or_else(|| pictures.is_dir().then(|| pictures.clone()))
            .unwrap_or_else(|| home.clone());
        let mut quick: Vec<(String, PathBuf)> = Vec::new();
        for (label, path) in [
            ("主目录", home.clone()),
            ("桌面", home.join("Desktop")),
            ("图片", pictures),
            ("下载", home.join("Downloads")),
            ("文档", home.join("Documents")),
        ] {
            if path.is_dir() {
                quick.push((label.to_owned(), path));
            }
        }
        #[cfg(target_os = "windows")]
        for letter in b'A'..=b'Z' {
            let root = PathBuf::from(format!("{}:\\", letter as char));
            if root.is_dir() {
                quick.push((format!("{}:", letter as char), root));
            }
        }
        let mut picker = Self {
            dir,
            entries: Vec::new(),
            selected: None,
            error: None,
            scroll: ScrollHandle::new(),
            quick,
        };
        picker.reload();
        picker
    }

    /// 重新读取当前目录：文件夹在前，图片文件在后，按名称排序。
    pub(super) fn reload(&mut self) {
        self.selected = None;
        self.error = None;
        self.scroll = ScrollHandle::new();
        let mut entries = Vec::new();
        match std::fs::read_dir(&self.dir) {
            Ok(iter) => {
                for item in iter.flatten() {
                    let name = item.file_name().to_string_lossy().into_owned();
                    if name.starts_with('.') {
                        continue;
                    }
                    let path = item.path();
                    let is_dir = path.is_dir();
                    if !is_dir && !is_supported_image(&path) {
                        continue;
                    }
                    entries.push(PickerEntry {
                        name,
                        path,
                        is_dir,
                    });
                }
                entries.sort_by(|a, b| {
                    b.is_dir
                        .cmp(&a.is_dir)
                        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                });
                self.entries = entries;
            }
            Err(error) => {
                self.entries.clear();
                self.error = Some(format!("无法读取目录：{error}"));
            }
        }
    }

    /// 进入目录（并重新读取）。
    pub(super) fn enter(&mut self, dir: PathBuf) {
        if !dir.is_dir() {
            self.error = Some("目录已不存在".into());
            return;
        }
        self.dir = dir;
        self.reload();
    }

    /// 返回上一级目录（已在根目录时不动作）。
    pub(super) fn go_up(&mut self) {
        if let Some(parent) = self.dir.parent() {
            let parent = parent.to_path_buf();
            if parent.is_dir() && parent != self.dir {
                self.dir = parent;
                self.reload();
            }
        }
    }
}

impl ControlForgeApp {
    /// 打开应用内背景图选择浮层。
    pub(super) fn pick_background(&mut self, cx: &mut Context<Self>) {
        if self.file_picker.is_some() {
            return;
        }
        let current_dir = self
            .config
            .appearance
            .background_image
            .as_ref()
            .and_then(|path| path.parent())
            .map(|parent| parent.to_path_buf());
        self.file_picker = Some(FilePicker::open(current_dir));
        cx.notify();
    }

    pub(super) fn close_picker(&mut self, cx: &mut Context<Self>) {
        self.file_picker = None;
        cx.notify();
    }

    /// 确认当前选中的图片作为背景并保存。
    pub(super) fn confirm_picked_background(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self
            .file_picker
            .as_ref()
            .and_then(|picker| picker.selected.clone())
        else {
            self.notice = Some("请先在列表中选择一张图片或 GIF".into());
            cx.notify();
            return;
        };
        self.file_picker = None;
        if path.is_file() {
            self.config.appearance.background_image = Some(path);
            self.save_appearance(cx);
        } else {
            self.notice = Some(format!("所选背景文件不存在或无法读取：{}", path.display()));
            cx.notify();
        }
    }

    /// 背景图选择浮层（居中卡片 + 遮罩）。
    pub(super) fn picker_modal(&self, cx: &mut Context<Self>) -> gpui::Div {
        let Some(picker) = self.file_picker.as_ref() else {
            return div();
        };
        let accent = self.accent_color();
        let text = self.text_color();
        let muted = self.muted_text_color();

        let mut file_list = div()
            .id("picker-list")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&picker.scroll)
            .flex()
            .flex_col()
            .gap_1()
            .pr_1();
        if let Some(error) = &picker.error {
            file_list = file_list.child(
                div()
                    .px_3()
                    .py_2()
                    .rounded(px(8.))
                    .bg(gpui::rgba(0xF871711F))
                    .text_color(rgb(0xF87171))
                    .child(error.clone()),
            );
        }
        if picker.entries.is_empty() && picker.error.is_none() {
            file_list = file_list.child(
                div()
                    .p_4()
                    .child(self.caption("此文件夹中没有图片或子文件夹。")),
            );
        }
        for (index, entry) in picker.entries.iter().enumerate() {
            let selected = !entry.is_dir && picker.selected.as_ref() == Some(&entry.path);
            let path = entry.path.clone();
            let is_dir = entry.is_dir;
            let kind = if is_dir { Icon::List } else { Icon::Display };
            let icon_color = if selected {
                accent
            } else if is_dir {
                muted
            } else {
                text
            };
            file_list = file_list.child(
                div()
                    .id(("picker-entry", index))
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .rounded(px(8.))
                    .cursor_pointer()
                    .when(selected, |d| {
                        d.bg(self.tinted()).border_1().border_color(accent)
                    })
                    .when(!selected, |d| d.border_1().border_color(gpui::rgba(0x00000000)))
                    .hover(|d| d.bg(self.tinted()))
                    .child(icon(kind, 16., icon_color))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .when(selected, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .child(entry.name.clone()),
                    )
                    .when(is_dir, |d| d.child(self.caption("›")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(picker) = this.file_picker.as_mut() {
                            if is_dir {
                                picker.enter(path.clone());
                            } else if picker.selected.as_ref() == Some(&path) {
                                picker.selected = Some(path.clone());
                            } else {
                                picker.selected = Some(path.clone());
                            }
                        }
                        cx.notify();
                    })),
            );
        }

        let quick_buttons = picker
            .quick
            .iter()
            .enumerate()
            .map(|(index, (label, path))| {
                let path = path.clone();
                let active = picker.dir == path;
                div()
                    .id(("picker-quick", index))
                    .px_3()
                    .py_2()
                    .rounded(px(8.))
                    .cursor_pointer()
                    .when(active, |d| d.bg(self.tinted()).font_weight(FontWeight::SEMIBOLD))
                    .hover(|d| d.bg(self.tinted()))
                    .child(label.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(picker) = this.file_picker.as_mut() {
                            picker.enter(path.clone());
                        }
                        cx.notify();
                    }))
            })
            .collect::<Vec<_>>();

        let selected_path = picker.selected.clone();
        let preview = match &selected_path {
            Some(path) => div()
                .flex()
                .flex_col()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .w_full()
                        .h(px(150.))
                        .rounded(px(10.))
                        .bg(self.sidebar_color())
                        .border_1()
                        .border_color(self.border_color())
                        .flex()
                        .items_center()
                        .justify_center()
                        .overflow_hidden()
                        .child(
                            img(path.clone())
                                .id(SharedString::from(format!("picker-preview-{}", path.display())))
                                .max_w(px(200.))
                                .max_h(px(146.))
                                .object_fit(ObjectFit::Contain),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .text_center()
                        .text_xs()
                        .text_color(muted)
                        .line_clamp(2)
                        .child(
                            path.file_name()
                                .map(|name| name.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                        ),
                ),
            None => div()
                .w_full()
                .h(px(150.))
                .rounded(px(10.))
                .border_1()
                .border_color(self.border_color())
                .flex()
                .items_center()
                .justify_center()
                .child(self.caption("选择图片后在此预览")),
        };

        let confirm_enabled = selected_path.is_some();
        let confirm = div()
            .id("picker-confirm")
            .px_4()
            .py_2()
            .rounded(px(9.))
            .bg(accent)
            .text_color(self.on_accent())
            .cursor_pointer()
            .when(!confirm_enabled, |d| d.opacity(0.45))
            .hover(|d| d.opacity(0.88))
            .on_click(cx.listener(|this, _, _, cx| this.confirm_picked_background(cx)))
            .child("选择此图片");

        let footer_hint = match &selected_path {
            Some(path) => path.display().to_string(),
            None => "支持 PNG、JPG、BMP、GIF 和 WebP".to_owned(),
        };

        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgba(0x00000059))
            .child(
                div()
                    .occlude()
                    .w(px(780.))
                    .h(px(540.))
                    .rounded(px(16.))
                    .border_1()
                    .border_color(self.border_color())
                    .bg(self.panel_color())
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(self.heading("选择背景图片或 GIF"))
                                    .child(self.caption("仅替换外观背景，不改变主题配色与官方 Logo。")),
                            )
                            .child(
                                div()
                                    .id("picker-close")
                                    .px_3()
                                    .py_1()
                                    .rounded(px(8.))
                                    .cursor_pointer()
                                    .hover(|d| d.bg(self.tinted()))
                                    .on_click(cx.listener(|this, _, _, cx| this.close_picker(cx)))
                                    .child("✕"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(self.step_button(
                                "picker-up",
                                "↑ 上一级",
                                |this, cx| {
                                    if let Some(picker) = this.file_picker.as_mut() {
                                        picker.go_up();
                                    }
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .px_3()
                                    .py_2()
                                    .rounded(px(9.))
                                    .bg(self.sidebar_color())
                                    .border_1()
                                    .border_color(self.border_color())
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(picker.dir.display().to_string()),
                            )
                            .child(self.step_button(
                                "picker-refresh",
                                "刷新",
                                |this, cx| {
                                    if let Some(picker) = this.file_picker.as_mut() {
                                        picker.reload();
                                    }
                                    cx.notify();
                                },
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_stretch()
                            .gap_3()
                            .flex_1()
                            .min_h_0()
                            .child(
                                div()
                                    .id("picker-quick")
                                    .w(px(120.))
                                    .flex_shrink_0()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .children(quick_buttons),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w_0()
                                    .min_h_0()
                                    .rounded(px(12.))
                                    .border_1()
                                    .border_color(self.border_color())
                                    .bg(self.sidebar_color())
                                    .p_1()
                                    .child(file_list),
                            )
                            .child(
                                div()
                                    .w(px(190.))
                                    .flex_shrink_0()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(preview),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(self.caption(footer_hint)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_2()
                                    .child(self.step_button(
                                        "picker-cancel",
                                        "取消",
                                        |this, cx| this.close_picker(cx),
                                        cx,
                                    ))
                                    .child(confirm),
                            ),
                    ),
            )
    }
}
