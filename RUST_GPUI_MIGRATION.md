# Rust + GPUI 重构说明

## 已完成的基础集成

- 保留原来的 WPF/Vue 工程，新增 `rust-controlforge/` 作为并行重构入口。
- 已将 `b00nz/mVolt` 克隆到 `third_party/mVolt`。该仓库公开内容是用户指南和截图，不包含 mVolt+ 的硬件实现源码。
- 新增 `mVolt` 可选模块。它通过 mVolt+ 的公开 CLI 读取状态、列出 GPU，并应用已保存的 profile。
- GPUI 页面包含总览、mVolt GPU、迁移路线三个页面。
- 新增外观页面和统一 `AppearanceConfig`，可以配置全局颜色、背景图片、背景视频路径和背景透明度。
- 新增 `--performance` / `--extreme-performance` 极速启动路径，以及 `performance_mode: "extreme"` 配置；会延迟 mVolt 探测并跳过背景媒体和非核心页面。
- 原 WPF/Vue 路径新增 `JiaoLongConfig.Appearance`，可以从配置文件自定义整个界面的色彩、背景图片、背景视频和缩放比例。
- 配置保存在 `config/rust-controlforge.json`，可以启用/禁用模块并指定 `mVolt+.exe` 路径。

## 为什么先采用 CLI 适配器

mVolt+ 不是一个可直接作为 Cargo 依赖引入的库，GitHub 仓库没有公开 NVAPI/NVML 调节器源代码。CLI 是项目文档明确支持的稳定入口，能够避免复制实现或依赖内部结构。后续如果需要更深的集成，可以把 `MvoltClient` 替换成独立的 Rust NVML/NVAPI service，GPUI 页面接口不需要改变。

背景图片已经由 GPUI 的 `img` 元素加载。GPUI 本身不提供通用视频控件，因此视频采用 `BackgroundSource` 的配置入口，下一步接入 FFmpeg/WIC 帧解码器，把视频帧转换为 `RenderImage`，界面层无需重写。

## 推荐迁移顺序

1. 先将 `SystemInfoController` 和只读监控数据迁移成 Rust service。
2. 再迁移风扇、性能模式和配置持久化。
3. 迁移 Ryzen SMU、EC、NVIDIA 控制器；每个模块保留原 C# 实现作为回退路径。
4. 最后移除 WebView2，补齐 GPUI 原生页面、托盘、开机启动和安装包。

## 当前限制

本机环境没有安装 Rust/Cargo，因此这里完成了源码和目录集成，但还不能在当前会话中执行 `cargo check`。安装 Rust stable 后，在 `rust-controlforge` 目录运行 `cargo check`，再根据 GPUI 0.3.0 的平台依赖完成首次编译即可。

原 WPF 入口同样接受 `--performance` 参数。该参数会跳过更新检查和硬件监控预热，并关闭 WebView2 开发者工具、状态栏和缩放控件；前端首页会隐藏背景视频、图表和非核心监控卡片。

