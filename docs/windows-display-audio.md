# Windows Annotate with system audio

In the Windows fork, enable **Labs → Annotate with system audio**. Choose the silent copy’s frame rate on the left (30 FPS by default, including a 24 FPS option) and the larger movie’s target on the right (60 FPS by default). For other integer targets from 1 to 500, use `hex settings set labs.display_fps 120` or `hex settings set labs.compact_fps 24`.

Start and stop a display annotation with F9 or your configured shortcut. Allow time for export after stopping. The annotation folder contains

- `recording.mp4` — silent H.264, up to 1920 pixels on the long side
- `screen.mp4` — H.264, up to 3840 pixels on the long side, with stereo AAC from the default Windows playback device at the start of capture
- `audio.wav` — the usual separate microphone recording

The display’s refresh rate, frame changes and encoder throughput limit the actual rate. The large movie uses variable frame timing. The feature is off by default. It requires a trusted FFmpeg build with AAC and H.264 support beside Hex or on PATH. If loopback or FFmpeg cannot start, check which files were written before sharing. All playback, including notifications and calls, may be audible in `screen.mp4`. Keep that file private when sharing an annotation. Copy it elsewhere before the annotation media expires.

## По-русски

Включите **Labs → Аннотации с системным звуком**. Слева выберите частоту для копии без звука (по умолчанию 30 FPS, можно выбрать 24), справа — для видео со звуком (по умолчанию 60 FPS). Нажмите F9 для начала и ещё раз для остановки. Дождитесь окончания обработки.

В папке аннотации будут три файла. В `recording.mp4` сохраняется видео без звука до 1080p, в `screen.mp4` — видео до 4K со стереозвуком основного устройства воспроизведения Windows, в `audio.wav` — микрофон. Частота зависит от монитора, нагрузки и изменений на экране. Для обработки нужен FFmpeg рядом с Hex или в PATH.

В запись могут попасть звонки и уведомления. Для отправки без звука выбирайте только `recording.mp4`. Чтобы сохранить оригинал надолго, скопируйте `screen.mp4` до автоматической очистки медиа аннотаций.
