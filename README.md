# SonicCore — Native Windows Audio Studio

**Быстрая, полностью нативная замена SteelSeries Sonar для Windows 10/11 (x64)** на базе **Rust + C++ WDM/WaveRT драйвера ядра**, без Electron, браузерных движков и Python.

---

## Интерфейс

### Микшер (6 каналов + ChatMix + маршрутизация приложений)
![Микшер SonicCore](docs/images/mixer.png)

### Эквалайзер и 7.1 HRTF Spatial Audio (Игра / Чат / Медиа / Вспом.)
![Канал Игра — эквалайзер и 7.1 Spatial Audio](docs/images/channel-game.png)

### Микрофон и AI-шумоподавление (RNNoise + ONNX)
![Канал Микрофон — эквалайзер и AI-шумодав](docs/images/channel-mic.png)

### Диспетчер устройств, резервное переключение, автопрофили и хоткеи
![Диспетчер устройств SonicCore](docs/images/device-manager.png)

---

## Возможности

- **Нативный kernel-драйвер (`SonicCoreVad.sys`, C++ WDM/PortCls WaveRT)** — создаёт 5 независимых виртуальных аудиоустройств Windows без WDK `devcon.exe` на конечном ПК (установка и удаление встроены через Win32 SetupAPI):
  - `SonicCore Game` (до 7.1 Surround, 24-bit / 44.1–96 kHz)
  - `SonicCore Chat` (Stereo, 24-bit / 48 kHz)
  - `SonicCore Media` (до 7.1, 24-bit / 44.1–96 kHz)
  - `SonicCore Aux` (до 7.1, 24-bit / 44.1–96 kHz)
  - `SonicCore Mic` (виртуальный микрофон, 24-bit / 48 kHz)
- **Фоновая Windows-служба `SonicCoreSvc`** (`AUTO_START`, зависимость от `AudioSrv`, поток MMCSS *Pro Audio*):
  - 10-полосный параметрический эквалайзер (Biquad Peak/Shelf/Pass) + макрорегуляторы (Бас / Голос / Высокие) и импорт/экспорт **EqualizerAPO / AutoEq `.txt`**;
  - 7.1 Binaural HRTF **Spatial Audio** с интерактивным радаром (режимы наушников и динамиков, Производительность ↔ Погружение, Расстояние);
  - гибридный **AI-шумодав**: встроенный **RNNoise** (`nnnoiseless`, веса ~85.5 КБ скомпилированы внутри сервиса) + динамический загрузчик кастомных `.onnx`-моделей (`ort` + `onnxruntime.dll`), а также подавитель фона («Фон»), импульсных щелчков («Удар»), авто-калибруемый **Noise Gate**, **Компрессор**, **Smart Volume** и **ChatMix**;
  - сглаженный 4-точечный Hermite-ресемплер с anti-aliasing LPF и замкнутым PI-регулятором дрейфа;
  - **двусторонняя синхронизация громкости** и мута каждого виртуального канала (`SonicCore Game/Chat/Media/Aux/Mic`) с системным микшером Windows / YASB / клавишами громкости;
  - автопереключение физического устройства по списку приоритетов, резервный fallback при загрузке и отключении наушников, автопереключение игровых пресетов.
- **Лёгкий GPU-интерфейс (`soniccore-ui.exe`, Rust `eframe`/`egui` + `wgpu`)**:
  - адаптивная вёрстка от `520×420` до 4K, сворачивание в трей (иконка + мини-микшер), флаг `--tray` для автозапуска с Windows и защита от дублей окна;
  - drag-and-drop маршрутизация активных аудиосессий Windows между виртуальными каналами (`IAudioPolicyConfigFactory`);
  - RU / EN переключение языка интерфейса.

---

## Установка (для пользователей)

Скачайте установщик из раздела **[Releases](../../releases)**:

### Вариант 1: Обычный установщик (рекомендуется)
1. Запустите **`SonicCore-Setup-vX.Y.Z-x64.exe`** от имени Администратора.
2. Выберите нужные опции (установка драйвера/службы, автозапуск в трее, ярлык).
3. Если Windows **Test Signing** был выключен, установщик включит его автоматически и попросит **1 раз перезагрузить ПК** для загрузки kernel-драйвера.

### Вариант 2: Портативный архив (`SonicCore-vX.Y.Z-win64.zip`)
1. Распакуйте архив в удобную папку.
2. От имени Администратора выполните:
   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\install-all.ps1 -SkipBuild
   ```

> **Важно про «Тестовый режим» Windows (Test Signing):**  
> Архитектура x64 Windows запрещает загрузку драйверов ядра (`.sys`), не имеющих дорогостоящей коммерческой подписи EV Code Signing / Microsoft Hardware Dev Center attestation. Поэтому бесплатная open-source сборка подписывается локальным тестовым сертификатом и включает `bcdedit /set testsigning on` — отсюда водяной знак «Тестовый режим» на рабочем столе. **Без `testsigning on` тестово подписанный `SonicCoreVad.sys` Windows не загрузит** (также некоторые kernel-античиты уровня Valorant Vanguard / FACEIT AC не разрешают запуск при активном `testsigning`). При удалении SonicCore деинсталлятор сам предложит отключить Тестовый режим обратно (`bcdedit /set testsigning off`).

---

## Как работает в фоне / автозапуск

- **Драйвер `SonicCoreVad` и служба `SonicCoreSvc`** работают в системной `Session 0` постоянно с момента старта Windows, **даже если окно UI полностью закрыто**: продолжают работать все 5 виртуальных каналов, весь DSP (эквалайзер, Spatial 7.1, шумодав, Smart Volume, ChatMix), резервное переключение устройств и авто-профили игр.
- **UI-процесс в трее (`soniccore-ui.exe --tray`)** (включается тумблером *«Диспетчер устройств → Автозапуск приложения с Windows (в трее)»* или галочкой в установщике) нужен дополнительно только для системного трея, глобальных горячих клавиш (`RegisterHotKey`) и авто-перехвата *новых* запущенных приложений в пользовательской `Session 1`. При нажатии `[X]` окно просто сворачивается в трей.

---

## Удаление

- **Через Windows:** *Параметры → Приложения → Установленные приложения → SonicCore → Удалить* (или через меню Пуск).  
  Деинсталлятор остановит и удалит службу `SonicCoreSvc`, удалит виртуальное устройство `ROOT\SonicCoreVad` и пакет драйвера из DriverStore, очистит записи `MMDevices` и автозапуск, а также спросит, удалять ли сохранённые пресеты (`%ProgramData%\SonicCore`) и отключать ли `Test Signing`.
- **Через PowerShell (если ставили из исходников):**
  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\uninstall-all.ps1 -RemoveConfig -DisableTestSigning
  ```

---

## Сборка из исходников (Windows x64)

Требования:
- Rust toolchain (`x86_64-pc-windows-msvc`)
- Visual Studio C++ Build Tools + Windows WDK `10.0.26100.0` (для компиляции kernel `.sys`)
- Опционально **Inno Setup 6** (для сборки `SonicCore-Setup-*.exe`)

```powershell
# 1. Опционально скачать onnxruntime.dll в assets\models\
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\download-models.ps1

# 2. Собрать и подписать драйвер ядра, прогнать тесты и собрать release-бинарники
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-release.ps1 -Version 0.1.0
```

Готовые `SonicCore-Setup-v0.1.0-x64.exe` и `SonicCore-v0.1.0-win64.zip` появятся в папке `dist\`.

---

## Лицензия

Проект распространяется под лицензией [MIT](LICENSE).
