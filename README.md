<p align="center">
  <img src="rust-controlforge/assets/logo_icon.svg" alt="JiaoLong Control-Forge" width="96" />
</p>

<h1 align="center">JiaoLong Control-Forge</h1>

<p align="center">
  蛟龙 16 PRO 控制中心（Rust + GPUI）· 适配 7845HX + RTX 4070（参考 7945HX + RTX 4060）
</p>

<p align="center">
  <a href="https://github.com/BlueDragonNightSAMA/JiaolongControl-Forge/releases"><img src="https://img.shields.io/github/v/release/BlueDragonNightSAMA/JiaolongControl-Forge?color=2F86CE&label=Release" alt="Release"></a>
  <img src="https://img.shields.io/badge/Windows-x64-0078D7?logo=windows&logoColor=white" alt="Windows x64">
  <img src="https://img.shields.io/badge/Rust-GPUI%200.3-DEA584?logo=rust&logoColor=white" alt="Rust + GPUI">
  <a href="https://qm.qq.com/q/4ase4LoAJi"><img src="https://img.shields.io/badge/QQ%20群-交流-EB1923?logo=tencentqq&logoColor=white" alt="QQ"></a>
  <a href="https://space.bilibili.com/168162766"><img src="https://img.shields.io/badge/Bilibili-邪惡的藍色龍人-FB7299?logo=bilibili&logoColor=white" alt="Bilibili"></a>
  <img src="https://img.shields.io/badge/License-MIT-green" alt="MIT">
</p>

| 主界面 | Ryzen SMU |
| :---: | :---: |
| <img src="Doc/MainR.png" width="440" /> | <img src="Doc/SMU.png" width="440" /> |

## 下载

前往 [Releases](https://github.com/BlueDragonNightSAMA/JiaolongControl-Forge/releases)：

- `JiaoLongControl-Forge-Setup-v<版本>.exe` — 安装器（自动关闭旧进程/服务并覆盖安装）
- `JiaoLongControl-Forge-v<版本>.zip` — 便携版（运行 `JiaoLongControl-Forge.exe`）

参数：`--extreme-performance` / `--boot` · 硬件控制需管理员权限 · **Ryzen SMU / MSR 遥测**需安装 [PawnIO](https://pawnio.eu/)

> [!WARNING]
> 底层硬件与降压参数调整不当可能导致死机或重启，风险自负。

## 功能

- **监控**：CPU/GPU 温度、占用、频率、电压、功耗与实时风扇曲线（原生 COM WMI / NVAPI / MSR）
- **风扇**：手动转速（`0–6800 RPM`）、最高转速开关、自定义自动曲线
- **CPU / GPU**：四档功耗与频率、混合 / 独显直连、NVAPI 偏移、开机自启应用
- **Ryzen SMU**：Curve Optimizer（`−100` 至 `+100`）、15 项限制参数、键盘直输与独立开机应用
- **外设与界面**：RGB 键盘灯效、Logo 灯与锁定同步、状态悬浮 OSD（经典棱形 / Smooth 胶囊两种浮窗样式，Smooth 胶囊配色随系统深浅色切换，均支持温度 / 风扇 / 电量扩展信息行）、深色主题与矢量 Logo
- **外观**：主题包（整体换肤 + 壁纸 + Hero 插图）、背景质感（Mica / Mica Alt / 亚克力（半透明）/ Smooth 玻璃（自适应深浅色）/ 纯色，即时切换）与背景色调（默认 / 强调色 / 面板色 / 纯白）；背景图 / GIF 通过应用内文件选择浮层选取
- **设置**：按功能分类的「常规 / 启动 / 性能与托盘 / 动画」页签；风扇曲线与控制、SMU 功耗限制与核心调节合并为单页精简视图
- **电池阈值**：BM5235 / 蛟龙 16 Pro 2023 原生充电阈值（60–80% 等）与 EC 关机标志（实验性，仅用户点击时写 EC）

## 构建

```powershell
cargo test --manifest-path "rust-controlforge/Cargo.toml"
powershell -NoProfile -ExecutionPolicy Bypass -File ".\发布-Rust-GPUI.ps1" -Version "0.2.1"
```

## 致谢

- **Azurmardraco奈特萨玛**（Forge 重构）：[GitHub](https://github.com/BlueDragonNightSAMA) · [Bilibili](https://space.bilibili.com/168162766) · [QQ 群](https://qm.qq.com/q/4ase4LoAJi)
- **GaoXanSheng（高旭生）**（原作者）：[GitHub](https://github.com/GaoXanSheng) · [原仓库](https://github.com/GaoXanSheng/JiaolongControl) · [QQ 群](https://qm.qq.com/q/4ase4LoAJi)
- **Zcodeoooo / 哦啵啵啵oo**（蛟龙 16 Pro 电池电量阈值控制作者）：[GitHub](https://github.com/Zcodeoooo) · [原仓库](https://github.com/Zcodeoooo/JiaoLong16Pro-Battery-threshold) · [Bilibili](https://space.bilibili.com/129467893)
- **Koimsurai**（Arke）：背景质感 / 色调的交互设计参考，未复制其 AGPL 代码：[GitHub](https://github.com/Koimsurai/Arke)

[MIT](LICENSE.md) · 非官方工具，与机械革命 / 清华同方无关联。
