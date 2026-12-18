<div align="center">

# SonicCore — Native Audio Studio

**Schneller, vollständig nativer Windows-10/11-Audiomixer, Echtzeit-DSP & WDM-WaveRT-Treiber**  
Entwickelt in **Rust + C++ WDM** — **kein Electron, kein Chromium, kein Python.**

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

[🇺🇸 English](README.md) · [🇷🇺 Русский](README.ru.md) · [🇺🇦 Українська](README.uk.md) · **🇩🇪 Deutsch** · [🇨🇳 简体中文](README.zh-CN.md)

</div>

---

> [!IMPORTANT]
> **ARCHIVIERTES REPOSITORY — Nachfolger: [SonicCore — VB-CABLE Edition](https://github.com/Bitlcraft/SonicCore-VBCable-Edition)**  
> Diese Version mit selbstsigniertem Kernel-Treiber (`SonicCoreVad.sys`) wurde archiviert. Nutzen Sie bitte die neue **[VB-CABLE Edition](https://github.com/Bitlcraft/SonicCore-VBCable-Edition)** (ohne Testmodus, 100% Anti-Cheat-kompatibel).

> [!WARNING]
> **Temporäre Treibersignatur (`Test Signing`) & Anti-Cheat-Hinweis**  
> Der virtuelle Kernel-Audiotreiber (`SonicCoreVad.sys`) ist mit einem **temporären selbstsignierten Testzertifikat** signiert (ohne kostenpflichtige EV-/Microsoft-WHQL-Signatur). Während der Installation wird der Windows-**Testmodus** aktiviert (`bcdedit /set testsigning on`; erfordert 1 Neustart).  
> - **Ohne aktiviertes `Test Signing` lädt Windows `SonicCoreVad.sys` nicht.**  
> - **Kernel-Anti-Cheat-Systeme (z. B. Riot Vanguard / Valorant, FACEIT AC) können im Testmodus Warnungen ausgeben oder den Start verweigern.**  
> - Über das Windows-Deinstallationsprogramm oder `uninstall-all.ps1` lässt sich alles sauber entfernen und der Testmodus auf Wunsch wieder deaktivieren (`bcdedit /set testsigning off`).

---

## Screenshots

<div align="center">

| 6-Kanal-Mixer & App-Routing | Parametrischer EQ & 7.1 HRTF Spatial |
| :---: | :---: |
| ![Mixer](docs/images/mixer.png) | ![Game EQ & Spatial](docs/images/channel-game.png) |

| Mikrofon & hybride AI-Rauschunterdrückung | Geräte-Manager, Fallback & Hotkeys |
| :---: | :---: |
| ![Mic Denoiser](docs/images/channel-mic.png) | ![Device Manager](docs/images/device-manager.png) |

</div>

---

## Funktionen

- **5 virtuelle Windows-Audioendpunkte**: `SonicCore Game`, `Chat`, `Media`, `Aux`, `Mic` (bis 7.1 Surround, 24-Bit / 44.1–96 kHz).
- **Bidirektionale Windows-Lautstärkesynchronisation** mit Taskleiste, YASB und Medientasten.
- **10-Band-Parametric-EQ** mit EqualizerAPO-/AutoEq-`.txt`-Import & -Export.
- **7.1 Binaural HRTF Spatial Audio** mit interaktivem Lautsprecher-Radar.
- **Hybride AI-Rauschunterdrückung**: integriertes **RNNoise** (~85,5 KB) + dynamisches Laden eigener `.onnx`-Modelle (`onnxruntime.dll`), Hintergrund-/Transientenunterdrückung, Auto-**Noise Gate**, **Kompressor**, **Smart Volume** und **ChatMix**.
- **Native Installation & Deinstallation** über Win32 SetupAPI (ohne WDK `devcon.exe`).

---

## Installation & Deinstallation

- **Installer (empfohlen)**: **`SonicCore-Setup-vX.Y.Z-x64.exe`** aus **[Releases](../../releases)** als Administrator ausführen (Deutsch, Englisch, Russisch, Ukrainisch).
- **Deinstallation**: *Windows-Einstellungen → Apps → SonicCore → Deinstallieren* oder per PowerShell (`scripts\uninstall-all.ps1 -RemoveConfig -DisableTestSigning`).

## Lizenz

[MIT License](LICENSE).
