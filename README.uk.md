<div align="center">

# SonicCore — Native Audio Studio

**Швидкий, повністю нативний аудіо-мікшер, DSP-рушій і WDM WaveRT-драйвер для Windows 10/11**  
Створений на **Rust + C++ WDM** — **без Electron, браузерних рушіїв і Python.**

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

[🇺🇸 English](README.md) · [🇷🇺 Русский](README.ru.md) · **🇺🇦 Українська** · [🇩🇪 Deutsch](README.de.md) · [🇨🇳 简体中文](README.zh-CN.md)

</div>

---

> [!IMPORTANT]
> **АРХІВНИЙ РЕПОЗИТОРІЙ — Актуальна версія: [SonicCore — VB-CABLE Edition](https://github.com/Bitlcraft/SonicCore-VBCable-Edition)**  
> Цю версію із самопідписаним драйвером (`SonicCoreVad.sys`) перенесено в архів. Використовуйте нову редакцію **[VB-CABLE Edition](https://github.com/Bitlcraft/SonicCore-VBCable-Edition)** (без `Test Signing`, 100% сумісно з античітами).

> [!WARNING]
> **Тимчасовий підпис драйвера (`Test Signing`) та античити**  
> Віртуальний драйвер ядра (`SonicCoreVad.sys`) підписано **тимчасовим локальним тестовим сертифікатом** (без комерційного EV Code Signing / Microsoft WHQL). Під час встановлення вмикається **Тестовий режим Windows** (`bcdedit /set testsigning on`, з'являється напис «Тестовий режим» і потрібне 1 перезавантаження).  
> - **Без Тестового режиму Windows не завантажить `SonicCoreVad.sys`.**  
> - **Через активний Test Signing можуть скаржитися або не запускатися античити** (зокрема kernel-античити на кшталт **Valorant Vanguard**, **FACEIT AC** тощо).  
> - У будь-який момент усе можна чисто видалити через штатний деінсталятор Windows або `uninstall-all.ps1` із вибором вимкнення Тестового режиму (`bcdedit /set testsigning off`).

---

## Скріншоти інтерфейсу

<div align="center">

| 6-канальний мікшер і маршрутизація програм | Еквалайзер і 7.1 HRTF Spatial Audio |
| :---: | :---: |
| ![Мікшер](docs/images/mixer.png) | ![Еквалайзер та Spatial Audio](docs/images/channel-game.png) |

| Мікрофон і гібридний AI-шумодав | Диспетчер пристроїв, фолбек і гарячі клавіші |
| :---: | :---: |
| ![Мікрофон і AI-шумодав](docs/images/channel-mic.png) | ![Диспетчер пристроїв](docs/images/device-manager.png) |

</div>

---

## Основні можливості

- **5 віртуальних аудіоканалів Windows**: `SonicCore Game`, `SonicCore Chat`, `SonicCore Media`, `SonicCore Aux`, `SonicCore Mic` (до 7.1 Surround, 24-bit / 44.1–96 kHz).
- **Двостороння синхронізація гучності** з системним мікшером Windows, YASB і мультимедійними клавішами.
- **10-смуговий параметричний EQ** з макрорегуляторами та імпортом/експортом **EqualizerAPO / AutoEq `.txt`**.
- **7.1 Binaural HRTF Spatial Audio** з інтерактивним радаром динаміків.
- **Гібридний AI-шумодав**: вбудований **RNNoise** (~85.5 КБ всередині сервісу) + підтримка кастомних `.onnx`-моделей (`onnxruntime.dll`), придушення фону та імпульсних кліків, авто-калібрування **Noise Gate**, **Компресор**, **Smart Volume** і **ChatMix**.
- **Розумний диспетчер пристроїв**: пріоритети навушників/динаміків, резервне перемикання, автопрофілі ігор, автозапуск у трей (`--tray`) та глобальні гарячі клавіші.
- **Вбудований інсталятор/деінсталятор драйвера** через Win32 SetupAPI без WDK `devcon.exe`.

---

## Встановлення та видалення

Завантажте реліз у **[Releases](../../releases)**:
1. Запустіть **`SonicCore-Setup-vX.Y.Z-x64.exe`** від імені Адміністратора (або розпакуйте `SonicCore-vX.Y.Z-win64.zip` і запустіть `scripts\install-all.ps1 -SkipBuild`).
2. Видалення доступне через *Настройки Windows → Програми → SonicCore → Видалити* або `scripts\uninstall-all.ps1 -RemoveConfig -DisableTestSigning`.

## Ліцензія

[MIT License](LICENSE).
