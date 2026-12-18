<div align="center">

# SonicCore — Native Audio Studio

**Ultra-fast, native Windows 10/11 audio mixer, real-time DSP engine & WDM WaveRT virtual driver**  
Built purely in **Rust + C++ WDM** — **zero Electron, zero Chromium, zero Python.**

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

**English** · [🇷🇺 Русский](README.ru.md) · [🇺🇦 Українська](README.uk.md) · [🇩🇪 Deutsch](README.de.md) · [🇨🇳 简体中文](README.zh-CN.md)

</div>

---

> [!IMPORTANT]
> **ARCHIVED REPOSITORY — Superseded by [SonicCore — VB-CABLE Edition](https://github.com/Bitlcraft/SonicCore-VBCable-Edition)**  
> This original kernel-driver edition (`SonicCoreVad.sys`) has been archived in favor of the new **[VB-CABLE Edition](https://github.com/Bitlcraft/SonicCore-VBCable-Edition)**:
> - **Zero custom kernel drivers** and **NO Windows Test Signing mode** (no `"Test Mode"` watermark)
> - **100% compatible with anti-cheats** (Riot Vanguard, FACEIT AC, BattlEye, EAC)
> - Powered by **WHQL VB-Audio Virtual Cable + Windows 10/11 WASAPI Process Loopback** (instant per-app routing with zero browser audio drops & click-free Bluetooth drift compensation)

> [!WARNING]
> **Temporary Driver Signature (`Test Signing`) & Anti-Cheat Notice**  
> The virtual kernel audio driver (`SonicCoreVad.sys`) is signed with a **temporary local self-signed test certificate** (rather than a commercial EV / Microsoft WHQL attestation signature). Installing the driver enables Windows **Test Signing mode** (`bcdedit /set testsigning on`, which displays the *"Test Mode"* watermark and requires 1 reboot).  
> - **Without Test Signing, Windows will NOT load `SonicCoreVad.sys`.**  
> - **Anti-cheats may complain or refuse to launch** while Windows Test Signing mode is active (especially kernel anti-cheats such as **Riot Vanguard / Valorant**, **FACEIT AC**, and similar).  
> - You can cleanly revert everything at any time using the built-in Windows uninstaller or `uninstall-all.ps1`, which offers to turn Test Signing back off (`bcdedit /set testsigning off`).

---

## Gallery

<div align="center">

| 6-Channel Mixer & App Routing | Parametric EQ & 7.1 HRTF Spatial |
| :---: | :---: |
| ![Mixer](docs/images/mixer.png) | ![Game Channel EQ & Spatial](docs/images/channel-game.png) |

| Mic & Hybrid AI Noise Cancellation | Device Manager, Fallback & Hotkeys |
| :---: | :---: |
| ![Mic AI Denoiser](docs/images/channel-mic.png) | ![Device Manager](docs/images/device-manager.png) |

</div>

---

## Why SonicCore?

| Component | Technology | Role |
| :--- | :--- | :--- |
| **Kernel Audio Driver** | C++ WDM / PortCls WaveRT (`SonicCoreVad.sys`) | Creates 5 independent Windows audio endpoints (`Game`, `Chat`, `Media`, `Aux`, `Mic`), up to 7.1 Surround & 24-bit / 96 kHz |
| **Background Service** | Rust Windows Service (`SonicCoreSvc`, `AUTO_START`) | Runs continuously in `Session 0` on MMCSS *Pro Audio* priority — handles DSP, volume sync, fallback, and game profiles even when the UI is closed |
| **DSP Engine** | Pure Rust lock-free pipeline (`soniccore-dsp`) | 10-band Parametric EQ, 7.1 Binaural HRTF Spatial, RNNoise + custom `.onnx` denoiser, Noise Gate, Compressor, Smart Volume, ChatMix, anti-aliasing Hermite resampler |
| **Desktop UI & Tray** | Native GPU Rust UI (`eframe` / `egui` / `wgpu`) | Responsive `520×420` to 4K layout, system tray mini-mixer, `--tray` silent autostart, RU/EN localization, drag-and-drop Windows session routing |
| **Zero-WDK Driver Setup** | Native Win32 SetupAPI inside `soniccore-service.exe` | Installs & uninstalls `ROOT\SonicCoreVad` without needing WDK `devcon.exe` on end-user PCs |

---

## Key Features

- **5 Virtual Audio Channels**: `SonicCore Game`, `SonicCore Chat`, `SonicCore Media`, `SonicCore Aux`, and `SonicCore Mic`.
- **Two-Way Windows Volume Sync**: Adjusting volume or mute in Windows Sound / taskbar / YASB / media keys syncs seamlessly with SonicCore faders (and vice versa).
- **10-Band Parametric EQ + AutoEq**: Interactive frequency response graph, Sub-Bass/Bass/Voice/Treble macros, plus **EqualizerAPO / AutoEq `.txt`** import & export.
- **7.1 Binaural HRTF Spatial Audio**: Interactive 360° speaker radar with Headphone & Speaker modes, Performance ↔ Immersion tuning, and Distance control.
- **Hybrid AI Noise Cancellation**: Built-in **RNNoise** (`nnnoiseless`, ~85.5 KB weights compiled inside the service) + dynamic `.onnx` model loader (`ort` + `onnxruntime.dll`), Background & Impact transient suppression, Auto-threshold **Noise Gate**, **Compressor**, **Smart Volume**, and **ChatMix**.
- **Smart Device Manager**: Physical output/input priority list with automatic boot & disconnect fallback, automatic Game Profile preset switching, and global hotkeys.

---

## Installation (Windows 10 / 11 x64)

Download the latest release from **[Releases](../../releases)**:

### Option 1: Windows Installer Wizard (Recommended)
1. Download and run **`SonicCore-Setup-vX.Y.Z-x64.exe`** as Administrator (supports English, Russian, German, and Ukrainian).
2. Choose components (virtual driver + Windows service, optional `--tray` autostart, optional Desktop shortcut).
3. If **Test Signing** was off, the installer enables `bcdedit /set testsigning on` and prompts for **1 reboot** so Windows loads `SonicCoreVad.sys`.

### Option 2: Portable ZIP Archive
1. Extract **`SonicCore-vX.Y.Z-win64.zip`**.
2. Run PowerShell as Administrator in the extracted folder:
   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\install-all.ps1 -SkipBuild
   ```

---

## Running in the Background (UI Closed vs Tray)

- **Closing with `[X]`**: Minimizes the window to the system tray — **100% of features remain active**.
- **Fully exiting (`Tray → Quit`) or before logging in**:
  - **Still works automatically**: Virtual endpoints, DSP audio processing (EQ, Spatial, Denoise, Smart Volume, ChatMix), physical headset fallback, and game profile auto-switching (running in `SonicCoreSvc`, `Session 0`).
  - **Requires UI running in tray (`--tray`)**: Tray icon/mini-mixer, global hotkeys (`RegisterHotKey`), and auto-capturing *newly opened* app sessions (Windows isolates `IAudioSessionManager2` to user `Session 1`).

---

## Uninstallation

- **Via Windows Settings**: *Settings → Apps → Installed apps → SonicCore → Uninstall* (or Start Menu).
  Cleanly stops UI & `SonicCoreSvc`, removes `ROOT\SonicCoreVad`, deletes `SonicCoreVad.inf` from DriverStore, cleans `MMDevices` & registry autostart, and asks whether to remove presets (`%ProgramData%\SonicCore`) and disable **Test Signing** (`bcdedit /set testsigning off`).
- **Via PowerShell**:
  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\uninstall-all.ps1 -RemoveConfig -DisableTestSigning
  ```

---

## Building from Source

Requirements:
- Rust toolchain (`x86_64-pc-windows-msvc`)
- Visual Studio C++ Build Tools + Windows WDK `10.0.26100.0` (for compiling `SonicCoreVad.sys`)
- Optional: **Inno Setup 6** (to build `SonicCore-Setup-*.exe`)

```powershell
# 1. Optional: download native onnxruntime.dll into assets\models\
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\download-models.ps1

# 2. Build & test-sign kernel driver, run workspace tests, and package dist\ artifacts
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-release.ps1 -Version 0.1.0
```

---

## License

Licensed under the [MIT License](LICENSE).
