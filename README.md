<h1 align="center">AltRing</h1>

<p align="center"><b>Кольцо действий над файлами для Windows.</b><br>
Перетаскивание файла с клавишей Alt открывает кольцо с доступными действиями.</p>

<p align="center"><b>русский</b> · <a href="README.en.md">English</a></p>

<p align="center">
  <img src="docs/assets/hero-ru.png" width="100%" alt="Кольца AltRing для фото, видео и быстрое кольцо"><br>
  <sub><a href="docs/assets/showcase.mp4">Видео работы (74 с)</a></sub>
</p>

<p align="center">
  <b><a href="../../releases">Скачать AltRing.exe</a></b> · Windows 10/11, около 38 МБ
</p>

## Как пользоваться

1. Скачать `AltRing.exe` из [Releases](../../releases) и запустить. Значок появится в трее.
2. Начать перетаскивать файл и зажать **Alt**: появится кольцо.
3. Отпустить файл на нужном действии. Результат ляжет рядом с исходником.

**Win + Alt** без файла открывает быстрое кольцо: достаточно навести курсор на действие и отпустить клавиши.

## Что умеет

| Объект | Действия |
|---|---|
| **Фото** | JPG / PNG / WebP, сжатие, размер, кадр, поворот, фильтры, коллаж, поверх окон, рисование, PDF, удаление метаданных и фона, QR |
| **Видео** | MP4 / GIF / MP3, сжатие H.264 / HEVC / AV1 или под 10 / 25 / 50 МБ, обрезка, скорость, кадр, звук, плеер, разрезать, склеить, кадры |
| **Аудио** | MP3 / WAV / M4A / FLAC, сжатие, обрезка, скорость, громкость, выравнивание, плеер, разрезать, склеить |
| **PDF** | объединить, разделить, повернуть, сжать, подписать, порядок страниц |
| **Папка** | сортировка по типу, дате, расширению или правилам с отменой, ZIP |
| **Любой файл** | ZIP, дубль, копировать путь или имя, копировать в…, перенести, терминал |
| **Без файла** | пипетка, музыка, фокус, блокировка, «не спать», темы, цвета, материалы |

<table>
  <tr>
    <td><img src="docs/assets/photo-ru.png" alt="Фото"></td>
    <td><img src="docs/assets/video-ru.png" alt="Видео"></td>
    <td><img src="docs/assets/pdf-ru.png" alt="PDF"></td>
  </tr>
  <tr align="center"><td>Фото</td><td>Видео</td><td>PDF</td></tr>
  <tr>
    <td><img src="docs/assets/audio-ru.png" alt="Аудио"></td>
    <td><img src="docs/assets/folder-ru.png" alt="Папка"></td>
    <td><img src="docs/assets/quick-ru.png" alt="Win + Alt"></td>
  </tr>
  <tr align="center"><td>Аудио</td><td>Папка</td><td>Win + Alt</td></tr>
</table>

Языки интерфейса: русский, English, Español, Deutsch, Français.

## Сравнение с ImageMagick

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/time-ru-dark.svg">
  <img alt="Время обработки: AltRing и ImageMagick" src="docs/assets/time-ru-light.svg">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/mem-ru-dark.svg">
  <img alt="Пиковая память: AltRing и ImageMagick" src="docs/assets/mem-ru-light.svg">
</picture>

| Размер результата, МБ | AltRing | ImageMagick |
|---|---|---|
| PNG → JPG | 3,7 | 3,5 |
| Размер 50% | 4,1 | 3,8 |
| Поворот 90° | 17,5 | 15,1 |

AltRing быстрее на изменении размера и повороте и расходует меньше памяти, но файлы у него на 6–16% больше. Настройки сжатия у программ разные.

<sub>Консольная сборка, Linux x86-64, 1 ядро Xeon 2.1 ГГц, PNG 4000×2250 (22,8 МБ), медиана 7 запусков, ImageMagick 6.9.13, без модуля удаления фона. Само кольцо и Windows не замерялись.</sub>

## Сравнение с Luma Ring

[Luma Ring](https://lumaring.app/) решает похожую задачу на macOS. Скорость здесь не сравнивается: программы работают на разных системах, а замеров на одинаковом железе и файлах нет.

| | AltRing | Luma Ring |
|---|---|---|
| Система | Windows 10/11 | macOS 14+, Apple Silicon |
| Цена | бесплатно | $10 (после 25.12.2026 $14) |
| Исходный код | открыт, MIT | на сайте не опубликован |
| Размер загрузки | около 38 МБ | около 20 МБ |
| Клавиша | Alt | Option |
| История буфера, удаление приложений | нет | есть |

<sub>Данные о Luma Ring взяты с её сайта и страницы релизов в декабре 2026.</sub>

## Сеть и данные

- Если нет **ffmpeg**, программа при запуске сама ставит его через `winget`.
- Для удаления фона один раз скачивается модель (44 МБ), дальше всё работает локально на процессоре.
- Настройки и модель лежат в `%LOCALAPPDATA%\Programs\AltRing`.

## Устройство

```mermaid
flowchart LR
  A["Кольцо (win.rs)"] --> C["Действия (media.rs)"]
  B["CLI (cli.rs)"] --> C
  C --> D["ffmpeg"]
  C --> E["Фото, PDF, фон"]
  A --> F["Мини-редактор (editor.rs)"]
```

## Сборка

Нужен Rust 1.97 (на 1.91 зависимости уже не собираются).

### Windows

Запустить `Build.bat` из папки проекта. Скрипт проверит Rust и MinGW-w64, перед каждой установкой спросит согласие и покажет примерный размер (Enter означает «да»), соберёт программу и положит `AltRing.exe` в выбранную папку (по умолчанию «Загрузки»).

Вручную, если Rust и MinGW-w64 уже установлены и `C:\msys64\mingw64\bin` есть в PATH:

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
cargo +stable-x86_64-pc-windows-gnu build --release --target x86_64-pc-windows-gnu
```

### Сборка exe из Linux

```sh
sudo apt install gcc-mingw-w64-x86-64 binutils-mingw-w64-x86-64
rustup target add x86_64-pc-windows-gnu
./build.sh windows
```

### Linux (консольная версия, без кольца)

```sh
./build.sh linux
./dist/altring --help
./dist/altring jpg photo.png
./dist/altring cut video.mp4 5 20
```

Для видео и аудио нужен `ffmpeg`, для удаления фона `curl`. Справка программы на русском.

Тесты: `cargo test --release`

## Лицензия

[MIT](LICENSE)
