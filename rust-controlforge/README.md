# JiaoLong Control-Forge Rust + GPUI

这是原 `.NET 8 WPF + Vue/WebView2` 项目的并行 Rust 重构入口。它不会覆盖旧项目，先提供可以独立演进的 GPUI 窗口、配置层和 mVolt 可选模块。

## 运行

需要 Rust stable 和 Windows 构建环境：

```powershell
cd rust-controlforge
cargo run
```

默认启用 mVolt 模块；如果只想编译 GPUI 外壳：

```powershell
cargo run --no-default-features
```

极速启动：

```powershell
cargo run -- --performance
```

极速模式只初始化核心 GPUI 页面，跳过背景媒体、非核心导航和 mVolt 自动探测。正式版可以把 `"performance_mode": "extreme"` 写入配置文件。

开机自启任务会使用 `--boot` 参数启动；如果同时启用了“开机后最小化”，程序会在后台创建窗口。系统设置页可以管理开机自动启动、CPU/GPU/风扇/SMU 自动应用和键盘渐变。

## 发布给其他用户

在仓库根目录执行：

```powershell
.\发布-Rust-GPUI.ps1
```

脚本会生成 `JiaoLongControl-Rust-GPUI-Release` 目录和 Release EXE，复制原版 EC 驱动、mVolt+（如果仓库中已有）以及使用说明。目录可以直接压缩上传；配置始终保存在 EXE 同级的 `config` 目录，换目录不会丢失配置。

Ryzen SMU 仍按原版规则要求用户自行安装 PawnIO。PawnIO 不随发布包捆绑，Rust 程序会按原版顺序查找程序目录、PawnIO 注册表安装目录和 `Program Files\PawnIO`。

## mVolt 接入

mVolt 的 Git 仓库只包含文档和截图，实际调节器是发布页中的 `mVolt+.exe`。适配器按以下顺序查找它：

1. `config/rust-controlforge.json` 的 `mvolt.executable`
2. `JIAOLONG_MVOLT_EXE` 环境变量
3. GPUI 程序目录下的 `mVolt+.exe` / `mVolt.exe`
4. 当前工作目录中的同名文件

配置示例：

```json
{
  "mvolt": {
    "enabled": true,
    "executable": "C:/Tools/mVolt+/mVolt+.exe",
    "startup_profile": "Quiet"
  }
}
```

适配器当前使用 mVolt 公开的 CLI：

- `--status`
- `--list-gpus`
- `--profile <name>`

软件需要管理员权限时，GPUI 程序也应以管理员身份启动。

OSD 页面提供「提示内容 / 位置与效果」两个页签：音量指示、媒体播放提示、锁定键、Fn 锁、触摸板锁与性能模式提示的开关均在「提示内容」中；原「音量与媒体」独立页签已移除，但音量与媒体 OSD 功能保留。主程序会以约 500ms 轮询锁定键、Fn 锁、触摸板锁和性能模式变化，检测到变化后显示预览窗口；音量键与媒体会话仍按配置触发对应 OSD。

「位置与效果」中可选浮窗样式：**经典棱形**（金属斜切飘带）或 **Smooth 胶囊**（参考 [fursonek/Smooth](https://github.com/fursonek/smooth) 的玻璃层级与胶囊设计：玻璃底色 tint + 顶部高光 + 亮边描边 + 圆角 logo chip，配色分浅色 / 深色两套，随系统主题即时切换）。两类样式均支持「附带温度 / 风扇 / 电量」扩展信息 chip 行（性能模式 OSD 与悬浮预览生效，复用常驻遥测与 OSD 轮询已读取的数据，不新增硬件读取）。位置、缩放、不透明度与时长沿用原有设置。旧配置中的灵动胶囊样式已移除，会自动映射到 Smooth 胶囊。

GPU 页面还提供 NVAPI 核心电压提升入口。该入口只在用户点击时执行，实际是否被驱动接受取决于显卡型号、驱动版本和权限。

## 风扇控制与曲线

风扇页为合并视图：上方为风扇曲线（CPU/GPU 温度节点与目标转速编辑，保存到 `config/rust-controlforge.json`），下方为手动转速与最高转速控制。自动控制只会在用户点击“启动自动风扇控制”后加载随原项目提供的 EC 驱动；需要管理员权限，并受 Windows 驱动签名与内存完整性设置影响。退出控制时会释放 EC 手动风扇设置。

## Ryzen SMU

Ryzen SMU 页为合并视图：顶部迷你遥测行 + 「功耗与限制」（STAPM/PPT/电流/温度/频率等参数卡）+ 「核心调节」（Curve Optimizer 全核与分核心偏移）；原独立的「实时监控」大图页签已移除。点击某张限制卡后，顶部才显示该项的参数编辑条（微调、键盘输入、设为默认、开机自动应用与一键应用）；离开 SMU 页自动收起。

## 外观和背景

`config/rust-controlforge.json` 还支持全局换肤：

```json
{
  "appearance": {
    "accent_color": "#38BDF8",
    "background_color": "#07111C",
    "sidebar_color": "#0B2033",
    "panel_color": "#102A43",
    "text_color": "#F8FAFC",
    "muted_text_color": "#8AA5BD",
    "button_text_color": "#FFFFFF",
    "background_image": "C:/Users/Night/Pictures/jiaolong.png",
    "background_opacity": 0.42
  }
}
```

颜色会作用于整个 GPUI 外壳和面板。`background_image` 可设置图片或 GIF 文件；视频播放已移除。

「背景质感」可选 Mica / Mica Alt / 亚克力（半透明）/ **Smooth 玻璃（自适应）** / 纯色（Windows 11 22H2+ 系统材质，切换即时生效，无需重启）。Smooth 玻璃参考 [fursonek/Smooth](https://github.com/fursonek/smooth) 的「实时模糊 backdrop + 轻着色 tint」层级：走同一条 DWM 亚克力实时模糊路径，但叠层更轻透；主窗口监听系统 `WM_SETTINGCHANGE`（ImmersiveColorSet）广播，主题为「跟随系统」时材质深浅与整窗配色随 Windows 深浅色即时切换。「背景色调」给侧边栏与顶栏着色（默认 / 强调色 / 面板色 / 纯白）。

「选择自定义图片或 GIF」只更换背景图（弹出应用内文件选择浮层：快速位置、目录浏览、图片筛选与预览）；点击主题包会整体切换配色、背景、Hero 插图与图标色；「恢复默认背景」回到当前主题包自带的壁纸与不透明度（未选主题包时回到无壁纸的内置预设）。

「设置」页按功能分类：「常规」（锁定控制、机身 Logo 灯、控制偏好）、「启动」（开机行为、启动自动应用、参数来源）、「性能与托盘」（极致性能模式、托盘数据显示、调试日志）、「动画」（窗口过渡 / 入口淡入 / 界面动画）四个页签，切换页签或完成设备操作后自动刷新锁定状态。主页顶部原有的一排迷你遥测卡与 SMU 实时监控页签已按精简要求移除。

### 主题包

把主题文件夹放到程序同级的 `config/themes/<id>/`，内含 `theme.json` 与图片资源（首次运行会自动生成示例 `forge-blue`）。相对路径按主题文件夹解析：

- `background_image`：全局背景图或 GIF；
- `hero_image`：主页 Hero 卡右侧插图，可省略（省略时使用主题色波浪装饰）；
- `hero`：Hero 区 CPU / GPU / 性能模式 / 标题的独立配色，均可省略；
- `background_opacity`：背景图不透明度（0–1）。

仓库 `themes/wanwo-ink/` 为按壁纸视频帧制作的示例主题「万我·墨金」。

