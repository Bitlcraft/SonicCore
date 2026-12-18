<div align="center">

# SonicCore — Native Audio Studio

**高性能、纯原生的 Windows 10/11 音频混音器、实时 DSP 引擎与 WDM WaveRT 虚拟声卡驱动**  
基于 **Rust + C++ WDM** 构建 —— **无 Electron、无浏览器内核、无 Python。**

<p>
  <a href="https://github.com/Bitlcraft/SonicCore/releases/latest">
    <img src="https://img.shields.io/github/v/release/Bitlcraft/SonicCore?style=for-the-badge&color=6366f1&label=Release" alt="Latest Release">
  </a>
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0ea5e9?style=for-the-badge&logo=windows" alt="Windows x64">
  <img src="https://img.shields.io/badge/Stack-Rust%20%2B%20C%2B%2B%20WDM-f97316?style=for-the-badge" alt="Rust + C++ WDM">
  <a href="LICENSE">
    <img src="https://img.shields.io/github/license/Bitlcraft/SonicCore?style=for-the-badge&color=22c55e" alt="MIT License">
  </a>
</p>

[🇺🇸 English](README.md) · [🇷🇺 Русский](README.ru.md) · [🇺🇦 Українська](README.uk.md) · [🇩🇪 Deutsch](README.de.md) · **🇨🇳 简体中文**

</div>

---

> [!IMPORTANT]
> **已归档仓库 — 请使用新版：[SonicCore — VB-CABLE Edition](https://github.com/Bitlcraft/SonicCore-VBCable-Edition)**  
> 此包含自签名内核驱动 (`SonicCoreVad.sys`) 的旧版本已归档。请前往新版 **[VB-CABLE Edition](https://github.com/Bitlcraft/SonicCore-VBCable-Edition)**（无需开启 Windows 测试模式，100% 兼容反作弊系统）。

> [!WARNING]
> **临时驱动签名 (`Test Signing`) 与反作弊警告**  
> 本项目的内核虚拟音频驱动 (`SonicCoreVad.sys`) 使用**本地临时自签名测试证书**签署（未购买商业 EV / Microsoft WHQL 认证签名）。安装驱动时会自动开启 Windows **测试模式**（`bcdedit /set testsigning on`，桌面右下角会显示“测试模式”水印，并需重启 1 次生效）。  
> - **未开启测试模式时，Windows 将拒绝加载 `SonicCoreVad.sys`。**  
> - **部分内核级反作弊系统（如 Valorant Vanguard、FACEIT AC 等）可能会对测试模式报错或拒绝启动。**  
> - 随时可通过 Windows 卸载程序或 `uninstall-all.ps1` 彻底卸载，并一键关闭测试模式 (`bcdedit /set testsigning off`)。

---

## 界面预览

<div align="center">

| 6 通道混音器与应用音频路由 | 10 段参量均衡器 & 7.1 HRTF 空间音频 |
| :---: | :---: |
| ![Mixer](docs/images/mixer.png) | ![Game EQ & Spatial](docs/images/channel-game.png) |

| 麦克风 & 混合 AI 降噪 | 设备管理、自动回退与快捷键 |
| :---: | :---: |
| ![Mic Denoiser](docs/images/channel-mic.png) | ![Device Manager](docs/images/device-manager.png) |

</div>

---

## 核心特性

- **5 个独立虚拟音频设备**：`SonicCore Game`、`Chat`、`Media`、`Aux`、`Mic`（最高支持 7.1 环绕声、24-bit / 44.1–96 kHz）。
- **Windows 音量双向同步**：Windows 系统音量 / 任务栏 / YASB / 媒体快捷键与 SonicCore 推子实时双向同步。
- **10 段参量 EQ + AutoEq**：支持 **EqualizerAPO / AutoEq `.txt`** 导入与导出。
- **7.1 Binaural HRTF 空间音频**：交互式 360° 声场雷达，支持耳机/音箱模式与竞技/沉浸调节。
- **混合 AI 降噪**：内置 **RNNoise**（~85.5 KB 权重编译在服务内）+ 支持自定义 `.onnx` 模型（`onnxruntime.dll`），附带噪声门限、压缩器、Smart Volume 与 ChatMix。
- **零 WDK 依赖安装/卸载**：通过内置 Win32 SetupAPI 管理虚拟驱动，无需用户电脑安装 `devcon.exe`。

---

## 安装与卸载

- 从 **[Releases](../../releases)** 下载 **`SonicCore-Setup-vX.Y.Z-x64.exe`** 以管理员身份安装即可（或解压 `SonicCore-vX.Y.Z-win64.zip` 运行 `scripts\install-all.ps1 -SkipBuild`）。
- 可通过 Windows *设置 → 应用 → SonicCore → 卸载* 或 `scripts\uninstall-all.ps1 -RemoveConfig -DisableTestSigning` 完整卸载。

## 许可证

基于 [MIT License](LICENSE) 开源。
