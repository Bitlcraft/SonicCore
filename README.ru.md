<div align="center">

# SonicCore — Native Audio Studio

**Быстрый, полностью нативный аудио-микшер, DSP-движок и WDM WaveRT-драйвер для Windows 10/11**  
Написан на **Rust + C++ WDM** — **без Electron, браузерных движков и Python.**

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

[🇺🇸 English](README.md) · **🇷🇺 Русский** · [🇺🇦 Українська](README.uk.md) · [🇩🇪 Deutsch](README.de.md) · [🇨🇳 简体中文](README.zh-CN.md)

</div>

---

> [!IMPORTANT]
> **АРХИВНЫЙ РЕПОЗИТОРИЙ — Актуальная версия: [SonicCore — VB-CABLE Edition](https://github.com/Bitlcraft/SonicCore-VBCable-Edition)**  
> Данная версия с самоподписанным драйвером (`SonicCoreVad.sys`) переведена в архив. Используйте новую редакцию **[VB-CABLE Edition](https://github.com/Bitlcraft/SonicCore-VBCable-Edition)**:
> - **Без собственных драйверов ядра и БЕЗ тестового режима Windows** (без надписи «Тестовый режим»)
> - **100% совместимость с античитами** (Riot Vanguard, FACEIT AC, BattlEye, EAC)
> - На базе **WHQL VB-Audio Virtual Cable + Windows 10/11 WASAPI Process Loopback** (перетаскивание программ без обрывов звука в браузере и без щелчков)

> [!WARNING]
> **Временная подпись драйвера (`Test Signing`) и античиты**  
> Виртуальный kernel-драйвер (`SonicCoreVad.sys`) подписан **временным локальным тестовым сертификатом** (без платной коммерческой подписи EV Code Signing / Microsoft WHQL). Поэтому при установке включается **Тестовый режим Windows** (`bcdedit /set testsigning on`, появляется водяной знак «Тестовый режим» и нужна 1 перезагрузка).  
> - **Без Тестового режима Windows не загрузит `SonicCoreVad.sys`** и виртуальные устройства не появятся.  
> - **На тестовый режим могут жаловаться и не запускаться античиты** (особенно kernel-античиты уровня **Valorant Vanguard**, **FACEIT AC** и др.).  
> - Удалить всё можно в любой момент штатным деинсталлятором Windows или скриптом `uninstall-all.ps1` — он также предложит отключить Тестовый режим обратно (`bcdedit /set testsigning off`).

---

## Скриншоты интерфейса

<div align="center">

| 6-канальный микшер и маршрутизация приложений | Эквалайзер и 7.1 HRTF Spatial Audio |
| :---: | :---: |
| ![Микшер](docs/images/mixer.png) | ![Эквалайзер и Spatial Audio](docs/images/channel-game.png) |

| Микрофон и гибридный AI-шумодав | Диспетчер устройств, фоллбэк и хоткеи |
| :---: | :---: |
| ![Микрофон и AI-шумодав](docs/images/channel-mic.png) | ![Диспетчер устройств](docs/images/device-manager.png) |

</div>

---

## Архитектура

| Компонент | Технология | Назначение |
| :--- | :--- | :--- |
| **Драйвер ядра** | C++ WDM / PortCls WaveRT (`SonicCoreVad.sys`) | Создаёт 5 независимых аудиоустройств Windows (`Game`, `Chat`, `Media`, `Aux`, `Mic`), до 7.1 Surround и 24-bit / 96 kHz |
| **Служба Windows** | Rust-сервис (`SonicCoreSvc`, `AUTO_START`) | Работает в `Session 0` с приоритетом MMCSS *Pro Audio* — DSP, синхронизация громкости, фоллбэк и игровые профили работают даже без открытого окна |
| **DSP-движок** | Чистый Rust без аллокаций (`soniccore-dsp`) | 10-полосный параметрический EQ, 7.1 Binaural HRTF Spatial, RNNoise + `.onnx`-шумодав, Noise Gate, Компрессор, Smart Volume, ChatMix, anti-aliasing Hermite ресемплер |
| **GPU-интерфейс и трей** | Нативный Rust GUI (`eframe` / `egui` / `wgpu`) | Адаптивная сетка `520×420`–4K, трей и мини-микшер, тихий автозапуск (`--tray`), RU/EN, перетаскивание аудиосессий приложений |
| **Установка без WDK** | Встроенный Win32 SetupAPI в `soniccore-service.exe` | Устанавливает и удаляет `ROOT\SonicCoreVad` на любом ПК без `devcon.exe` из WDK |

---

## Ключевые возможности

- **5 виртуальных каналов**: `SonicCore Game`, `SonicCore Chat`, `SonicCore Media`, `SonicCore Aux`, `SonicCore Mic`.
- **Двусторонняя синхронизация громкости**: регулировка громкости/мута в Windows, YASB или клавишами клавиатуры синхронно двигает ползунок канала в SonicCore (и обратно).
- **10-полосный параметрический EQ + AutoEq**: интерактивный график, макрорегуляторы (Бас / Голос / Высокие), импорт и экспорт **EqualizerAPO / AutoEq `.txt`**.
- **7.1 Binaural HRTF Spatial Audio**: интерактивный радар колонок, режимы наушников и динамиков, баланс Производительность ↔ Погружение и Расстояние.
- **Гибридный AI-шумодав**: встроенный **RNNoise** (`nnnoiseless`, ~85.5 КБ весов внутри бинарника) + загрузка кастомных `.onnx`-моделей (`ort` + `onnxruntime.dll`), подавление фона («Фон») и щелчков («Удар»), авто-пороговый **Noise Gate**, **Компрессор**, **Smart Volume** и **ChatMix**.
- **Умный диспетчер устройств**: список приоритетов, резервное переключение при старте и отключении гарнитуры, автопереключение профилей под запущенные игры, глобальные хоткеи.

---

## Установка (Windows 10 / 11 x64)

Скачайте релиз на странице **[Releases](../../releases)**:

### Вариант 1: Обычный установщик (рекомендуется)
1. Запустите **`SonicCore-Setup-vX.Y.Z-x64.exe`** от имени Администратора (доступны Русский, English, Deutsch, Українська).
2. Выберите компоненты (драйвер и служба, автозапуск в трее `--tray`, ярлык на рабочий стол).
3. Если **Test Signing** был выключен, установщик включит `bcdedit /set testsigning on` и предложит **1 перезагрузку**.

### Вариант 2: Портативный ZIP-архив
1. Распакуйте **`SonicCore-vX.Y.Z-win64.zip`**.
2. В PowerShell от Администратора выполните:
   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\install-all.ps1 -SkipBuild
   ```

---

## Работа в фоне (закрытое окно vs выход)

- **Закрытие на крестик `[X]`**: окно сворачивается в системный трей — **работает 100% функций**.
- **Полный выход (`Трей → Выход`) или до входа в систему**:
  - **Продолжают работать сами**: драйвер, все 5 каналов, весь DSP (EQ, Spatial, шумодав, Smart Volume, ChatMix), резервное переключение устройств и авто-профили игр (`SonicCoreSvc` в `Session 0`).
  - **Требуют UI в трее (`--tray`)**: иконка трея и мини-микшер, глобальные хоткеи (`RegisterHotKey`) и авто-перехват *новых* запущенных приложений (`IAudioSessionManager2` в пользовательской `Session 1`).

---

## Удаление

- **Через Windows**: *Параметры → Приложения → Установленные приложения → SonicCore → Удалить*.  
  Остановит UI и `SonicCoreSvc`, удалит устройство и пакет драйвера, почистит `MMDevices` и автозапуск, а также спросит, удалить ли пресеты (`%ProgramData%\SonicCore`) и отключить ли **Test Signing** (`bcdedit /set testsigning off`).
- **Через PowerShell**:
  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\uninstall-all.ps1 -RemoveConfig -DisableTestSigning
  ```

---

## Сборка из исходников

Требуется: Rust (`x86_64-pc-windows-msvc`), Visual Studio C++ Build Tools + Windows WDK `10.0.26100.0`, опционально Inno Setup 6.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\download-models.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-release.ps1 -Version 0.1.0
```

---

## Лицензия

Проект распространяется под лицензией [MIT](LICENSE).
