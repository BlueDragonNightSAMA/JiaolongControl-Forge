<p align="center">
  <img src="rust-controlforge/assets/logo_icon.png" alt="JiaoLong Control-Forge Logo" width="108" />
</p>

<h1 align="center">JiaoLong Control-Forge</h1>

<p align="center">
  <strong>蛟龙 16 PRO 笔记本控制中心</strong><br>
  <em>基于 Rust + GPUI 原生重构 · 当前适配机型 7845HX + RTX 4070（兼容参考 7945HX + RTX 4060）</em>
</p>

<p align="center">
  <a href="https://github.com/BlueDragonNightSAMA/JiaolongControl-Forge/releases">
    <img src="https://img.shields.io/github/v/release/BlueDragonNightSAMA/JiaolongControl-Forge?color=2F86CE&label=Release" alt="Release">
  </a>
  <img src="https://img.shields.io/badge/Platform-Windows%20x64-0078D7?logo=windows&logoColor=white" alt="Windows x64">
  <img src="https://img.shields.io/badge/Rust-GPUI%200.3-DEA584?logo=rust&logoColor=white" alt="Rust + GPUI">
  <a href="https://qm.qq.com/q/4ase4LoAJi">
    <img src="https://img.shields.io/badge/QQ%20群-交流反馈-EB1923?logo=tencentqq&logoColor=white" alt="QQ Group">
  </a>
  <a href="https://space.bilibili.com/168162766">
    <img src="https://img.shields.io/badge/Bilibili-邪惡的藍色龍人-FB7299?logo=bilibili&logoColor=white" alt="Bilibili">
  </a>
  <img src="https://img.shields.io/badge/License-MIT-green" alt="License">
</p>

## 界面预览

| 主界面 | Ryzen SMU |
| :---: | :---: |
| <img src="Doc/MainR.png" alt="JiaoLong Control-Forge 主界面" width="440" /> | <img src="Doc/SMU.png" alt="Ryzen SMU" width="440" /> |

---

## 下载与使用

前往 [Releases](https://github.com/BlueDragonNightSAMA/JiaolongControl-Forge/releases) 下载：

| 文件 | 说明 |
| --- | --- |
| `JiaoLongControl-Forge-Setup-v<版本>.exe` | 安装器（自动关闭旧进程与服务，保留配置覆盖安装） |
| `JiaoLongControl-Forge-v<版本>.zip` | 便携版（解压后运行 `JiaoLongControl-Forge.exe`） |

- 启动参数：`--extreme-performance`（极致性能模式）、`--boot`（开机启动）
- 依赖：硬件读写与风扇控制需管理员权限；**Ryzen SMU / Curve Optimizer** 需安装 [PawnIO](https://pawnio.eu/)

> [!WARNING]
> 修改底层硬件参数存在风险，Curve Optimizer 降压或超频参数不当可能导致死机或重启，请谨慎调节。

---

## 主要功能

- **主页监控**：性能模式切换、CPU/GPU 温度与占用环形图、实时风扇与温度曲线、系统概览
- **风扇控制**：手动转速（`0–6800 RPM`）、最高转速开关、自定义自动风扇曲线（支持双击节点编辑）
- **CPU / GPU**：四档功耗与频率调节、混合 / 独显直连切换、NVAPI V/F 偏移与开机自动应用
- **Ryzen SMU**：全核 / 分核心 Curve Optimizer（`−100` 至 `+100`）、15 项功耗/电流/温度/PBO/频率/电压参数，支持键盘直接输入与独立开机应用
- **键盘与常规**：RGB 背光颜色与亮度、Logo 灯、Fn / 触控板 / Caps / Num 锁定状态同步
- **OSD 与托盘**：斜切飘带风格悬浮 OSD、点击关闭自动隐藏至系统托盘后台运行
- **主题与更新**：4 套深色主题预设与自定义背景、PawnIO 检测、GitHub Releases 更新提醒

---

## 本地构建

```powershell
# 单元测试
cargo test --manifest-path "rust-controlforge/Cargo.toml"

# 运行
cargo run --manifest-path "rust-controlforge/Cargo.toml"

# 打包便携 ZIP 与安装器
powershell -NoProfile -ExecutionPolicy Bypass -File ".\发布-Rust-GPUI.ps1" -Version "0.2.0"
```

---

## 作者与许可

| 开发者 | 说明 | 链接 |
| --- | --- | --- |
| **Azurmardraco奈特萨玛** | Forge 重构与实验性更新 | [GitHub](https://github.com/BlueDragonNightSAMA) · [哔哩哔哩](https://space.bilibili.com/168162766) · [QQ 群](https://qm.qq.com/q/4ase4LoAJi) |
| **GaoXanSheng（高旭生）** | JiaoLong Control 原作者 | [GitHub](https://github.com/GaoXanSheng) · [原仓库](https://github.com/GaoXanSheng/JiaolongControl) · [QQ 群](https://qm.qq.com/q/4ase4LoAJi) |

[MIT](LICENSE.md) · 非官方开源工具，与机械革命 / 清华同方无关联，使用风险自负。
