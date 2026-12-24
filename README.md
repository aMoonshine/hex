# Hex Portable for Windows

[Download the Windows x64 release](https://github.com/aMoonshine/hex/releases/latest) · [Русская версия](#по-русски)

This Windows x64 fork extends the [Anomaly Hex](https://github.com/anomalyco/hex) desktop dictation app.

- **GigaAM v4 Streaming** recognises Russian in chunks during dictation. In **General → Speech engine**, choose **GPU** to try Vulkan, **CPU** to use the processor, or **Auto** to use a healthy GPU. The optional `audiocpp-vulkan.dll` goes beside `audiocpp.dll`. Hex falls back to CPU if the Vulkan runtime is missing or fails to start.
- **A single key or a combination** can start dictation. Pick a free key such as `Ё` / backtick, a function key, Caps Lock, or a supported media key. You can also use a chord such as Ctrl+Space.
- **One portable folder** contains Hex and its runtime. The app creates `Data/`, `Profile/`, and `Temp/` beside `hex.exe` on first launch. The portable copy has automatic updates off.

## Quick start

1. Download the `Portable-win-x64.zip` asset from [Releases](https://github.com/aMoonshine/hex/releases/latest) and extract it to a writable folder.
2. Run `Start-Hex.vbs`, `Start-Hex.cmd`, or `hex.exe`. Keep `portable.mode` next to the executable.
3. First-run setup recommends **GigaAM v4 Streaming** for Russian and downloads its roughly 271 MB model. Click **Cancel** during setup to stop the download and open the model picker. You can also change the model under **Settings → General**.
4. Click the current key under **Hotkey**, then press one key or the combination you want. Choose **Hold** to speak while the key is held or **Tap** to start and stop with separate presses. Hex consumes the assigned single key when it triggers. Choose one you can spare while Hex is listening.

Choose **Rise and fall** under **General → Sounds**. Turn on **Launch at login** in General if you want this portable copy to start in the system tray when you sign in.

The portable build is unsigned. Compare its SHA-256 with `<archive>.zip.sha256` before running it.

## По-русски

Это Windows x64 форк [Anomaly Hex](https://github.com/anomalyco/hex) для голосового ввода. **GigaAM v4 Streaming** распознаёт русскую речь фрагментами во время диктовки. В разделе **Основные → Движок речи** выберите **GPU** для Vulkan, **CPU** для процессора или **Авто** для автоматического выбора. Для работы на видеокарте рядом с `audiocpp.dll` нужна `audiocpp-vulkan.dll`. Если библиотека отсутствует или Vulkan не запустился, Hex использует CPU. Для запуска можно выбрать **одну свободную клавишу** или сочетание. Программа, данные, профиль и временные файлы лежат в одной переносимой папке. Автообновление отключено.

1. Скачайте ZIP из [Releases](https://github.com/aMoonshine/hex/releases/latest) и распакуйте в папку, доступную для записи.
2. Запустите `Start-Hex.vbs`, `Start-Hex.cmd` или `hex.exe`. Оставьте рядом файл `portable.mode`.
3. При первой настройке для русского языка Hex предложит **GigaAM v4 Streaming** и скачает около 271 МБ. Нажмите **Отмена**, чтобы остановить загрузку и открыть список моделей. Модель также можно поменять в разделе **Настройки → Основные**.
4. Нажмите на текущую клавишу в строке **Горячая клавиша**, затем нажмите нужную клавишу или комбинацию. Например, `Ё`, F12, Caps Lock или Ctrl+Space. В режиме **Удерживать** говорите, пока клавиша нажата. В режиме **Нажать** первое нажатие начинает диктовку, второе завершает. Когда одиночная клавиша срабатывает, Hex перехватывает её.

Набор **Восходящий и нисходящий** доступен в **Основные → Звуки**. Чтобы эта переносимая копия открывалась в системном трее при входе в Windows, включите **Запускать при входе**. Сборка без цифровой подписи. Контрольная сумма лежит в файле `<archive>.zip.sha256`.

## License

Hex is distributed under the [MIT License](LICENSE). GigaAM v4 weights are downloaded from the [GGUF model repository](https://huggingface.co/amx-community/GigaAM-v4-GGUF). The Windows ZIP includes the CPU runtime from [audio.cpp](https://github.com/0xShug0/audio.cpp) and its license notices.

Maintained by Alex Yuts · [Agent Market](https://agentmarket.world/) · [X (@AlexYuts)](https://x.com/AlexYuts) · [Telegram (@AgentMarketWorld)](https://t.me/AgentMarketWorld) · [Threads (@alex.uhd)](https://www.threads.net/@alex.uhd)
