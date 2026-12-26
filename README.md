<p align="center">
  <img src="rust-controlforge/assets/logo_icon.png" alt="JiaoLong Control-Forge Logo" width="112" />
</p>

<h1 align="center">JiaoLong Control-Forge</h1>

<p align="center">
  <strong>蛟龙 16 PRO 笔记本控制中心 · Forge 重构与实验性增强版</strong><br>
  <em>基于 Rust + GPUI 重构，保留原版 .NET + Vue 工程对照 · 原项目基于 7945HX + RTX 4060，Forge 当前实测机型 7845HX + RTX 4070</em>
</p>

<p align="center">
  <a href="https://github.com/BlueDragonNightSAMA/JiaolongControl-Forge/releases">
    <img src="https://img.shields.io/github/v/release/BlueDragonNightSAMA/JiaolongControl-Forge?color=2F86CE&label=Release" alt="Release">
  </a>
  <img src="https://img.shields.io/badge/Platform-Windows%20x64-0078D7?logo=windows&logoColor=white" alt="Windows x64">
  <img src="https://img.shields.io/badge/Rust-GPUI%200.3-DEA584?logo=rust&logoColor=white" alt="Rust + GPUI">
  <img src="https://img.shields.io/badge/.NET-8.0%20Sensor%20Bridge-512BD4?logo=dotnet&logoColor=white" alt=".NET 8 Sensor Bridge">
  <a href="https://qm.qq.com/q/4ase4LoAJi">
    <img src="https://img.shields.io/badge/QQ%20群-交流反馈-EB1923?logo=tencentqq&logoColor=white" alt="QQ Group">
  </a>
  <a href="https://space.bilibili.com/168162766">
    <img src="https://img.shields.io/badge/Bilibili-邪惡的藍色龍人-FB7299?logo=bilibili&logoColor=white" alt="Bilibili">
  </a>
  <img src="https://img.shields.io/badge/License-MIT-green" alt="License">
</p>

## 界面预览

| 主界面总览 | Ryzen SMU 调节 |
| :---: | :---: |
| <img src="Doc/MainR.png" alt="JiaoLong Control-Forge 主界面" width="440" /> | <img src="Doc/SMU.png" alt="Ryzen SMU 调节" width="440" /> |

---

## 下载与安装

前往 [Releases](https://github.com/BlueDragonNightSAMA/JiaolongControl-Forge/releases) 下载对应版本的发布包（每次发布提供以下两个文件）：

| 文件 | 说明 |
| --- | --- |
| `JiaoLongControl-Forge-Setup-v<版本>.exe` | **独立安装器（推荐）**，自动识别并结束运行中的旧进程与服务，支持一键覆盖升级 |
| `JiaoLongControl-Forge-v<版本>.zip` | **便携版压缩包**，解压后直接双击 `JiaoLongControl-Forge.exe` 启动 |

### 启动参数

| 参数 | 说明 |
| --- | --- |
| `--extreme-performance` / `--performance` | **极致性能模式**：跳过非核心遥测与背景媒体，降低后台资源占用，同时保留开机配置应用与风扇自动控制 |
| `--boot` | 开机启动参数（配合「启动最小化」或极致性能模式使用） |

### 依赖说明

- **管理员权限**：EC 风扇控制、底层硬件读写需要管理员权限运行。
- **PawnIO 驱动**：如需使用 **Ryzen SMU / Curve Optimizer** 调节功能，请先前往 [pawnio.eu](https://pawnio.eu/) 安装 PawnIO 驱动并重启软件（软件启动时会自动检测并置顶提醒）。
- **传感器桥接**：发布包内附 `JiaoLongSensorBridge.exe`，用于提供 CPU 频率、电压、温度与封装功耗遥测。
- **EC 驱动**：风扇控制使用随包分发的 `JiaoLongDriver64` 驱动。

> [!WARNING]
> 修改底层硬件参数存在一定风险，请确认理解各项含义后再操作。**Curve Optimizer 降压过度或超频参数不当可能导致死机、蓝屏或重启**，建议从小幅度开始逐步验证。

---

## 核心功能

| 模块 | 主要能力 |
| --- | --- |
| **主页总览** | 性能模式切换（高性能 / 平衡 / 静音）、CPU/GPU 核心监控环、频率/电压胶囊、实时温度与风扇/噪音趋势曲线、系统概览 |
| **风扇与曲线** | IT5570 I2EC 握手手动转速控制（`0–6800 RPM`）、自动风扇曲线（支持拖拽与双击节点精确编辑温度/转速）、最高转速切换；读取 WMI `id=13` 并支持 `HID_EVENT20` 事件兜底 |
| **Ryzen SMU** | 全核 / 分核心 Curve Optimizer（`−30` 至 `+30`）、15 项功耗/电流/温度/频率/电压参数；**`0` 默认保持固件值不写入**，并内置安全下限保护；支持**点击数值直接键盘输入**（`Enter` 确认、`Esc` 取消、`↑/↓` 步进）；每一项均支持独立开关「开机自动应用」 |
| **CPU / GPU** | CPU 功耗/温度墙/频率/睿频档位与开机自动应用；GPU 混合模式 / 独显直连切换、核心与显存偏移及曲线读取 |
| **键盘 / 常规** | RGB 键盘颜色预设与 0–3 级亮度调节、机身 Logo 灯切换与状态同步、Fn 锁 / 触控板 / Caps / Num 状态读取与切换 |
| **OSD 与托盘** | 无边框滑动淡入淡出 OSD 悬浮提示；点击右上角 `×` 或按 `Alt+F4` 自动隐藏至**右下角系统托盘后台运行**，左键恢复主界面，右键菜单可彻底退出 |
| **主题与更新** | 内置 4 套极简深色主题预设（`极简玄黑`、`暗纹水印`、`赤钻绯黑`、`霜刃黑白`）与自定义背景图片；通知中心支持置顶「特别通知」（新版本与 PawnIO 缺少提醒），设置页支持手动检查 GitHub Releases 更新 |

> **风扇零转速说明**：在 `7845HX + RTX 4070` 等机型上，恢复设备自动控制后待机低温阶段 BIOS 可能触发风扇物理停转（真实 `0 RPM`），负载升温风扇起转后会自动恢复实时转速读数；如希望低温也保持转动，可开启「自动风扇控制」自定义曲线。

---

## 开发与构建

### 仓库结构

```text
.
├── rust-controlforge/       # Rust + GPUI 重构主工程（当前活跃开发）
│   ├── assets/              # 官方 Logo、默认主题壁纸与安装器资源
│   ├── sensor-bridge/       # .NET 8 CPU 传感器桥接模块（JiaoLongSensorBridge）
│   └── src/
│       ├── app/             # 页面 UI、SMU 限制、主题与品牌资源
│       ├── bin/installer.rs # 独立安装器入口
│       └── modules/         # EC 风扇、Ryzen SMU、OEM WMI、托盘、OSD、GPU 等底层模块
├── JiaoLongControl/         # 原版 .NET 8 WPF + Vue 3 工程（保留用于协议对照与回退）
├── 发布-Rust-GPUI.ps1        # 一键构建主程序、便携 ZIP 与独立安装器
└── LICENSE.md               # MIT 许可证
```

### Rust + GPUI 开发与打包

```powershell
# 运行单元测试
cargo test --manifest-path "rust-controlforge/Cargo.toml"

# 开发运行（极速模式可附加 -- --extreme-performance）
cargo run --manifest-path "rust-controlforge/Cargo.toml"

# 一键发布便携 ZIP 与独立安装器（需 Rust 工具链与 .NET 8 SDK）
powershell -NoProfile -ExecutionPolicy Bypass -File ".\发布-Rust-GPUI.ps1" -Version "0.1.0"
```

- 配置文件位于程序目录 `config/rust-controlforge.json`（首次启动自动生成）。
- 图标嵌入通过 `rust-controlforge/embed-icon.ps1` 完成，无需额外安装 `rc.exe`。

<details>
<summary>原版 .NET 8 WPF + Vue 3 工程构建说明（保留对照）</summary>

```bash
# 前端开发（需要 Node.js 20.19+ / 22.12+）
cd JiaoLongControl/Client
npm install
npm run dev

# 后端构建（需要 .NET 8 SDK，目标平台 x64）
dotnet build JiaoLongControl.sln -p:Platform=x64

# 发布
dotnet publish JiaoLongControl/JiaoLongControl.csproj -c Release
```

</details>

---

## 作者与致谢

| 开发者 | 角色 | 链接 |
| --- | --- | --- |
| **Azurmardraco奈特萨玛** | Forge 重构与实验性更新 | [GitHub](https://github.com/BlueDragonNightSAMA) · [哔哩哔哩](https://space.bilibili.com/168162766) · [QQ 群](https://qm.qq.com/q/4ase4LoAJi) |
| **GaoXanSheng（高旭生）** | JiaoLong Control 原作者 | [GitHub](https://github.com/GaoXanSheng) · [原仓库](https://github.com/GaoXanSheng/JiaolongControl) · [QQ 群](https://qm.qq.com/q/4ase4LoAJi) |

---

## 许可证

本项目遵循 [MIT](LICENSE.md) 许可证。

<p align="center">
  <sub>非官方开源工具 · 与机械革命 / 清华同方无关联 · 修改硬件参数风险自负</sub>
</p>
