<h1 align="center">AltRing</h1>

<p align="center"><b>A ring of file actions for Windows.</b><br>
Drag a file, hold Alt, drop it on an action.</p>

<p align="center"><a href="README.md">Русский</a> · <b>English</b></p>

<p align="center">
  <img src="docs/assets/hero-en.png" width="100%" alt="AltRing rings for photo, video and the quick ring"><br>
  <sub><a href="docs/assets/showcase.mp4">Demo video (74 s)</a></sub>
</p>

<p align="center">
  <b><a href="https://github.com/BigFloppa9/AltRing/releases/latest/download/AltRing.exe">Download AltRing.exe</a></b> · Windows 10/11, about 38 MB
</p>

## How to use

1. Get `AltRing.exe` from [Releases](../../releases) and run it. An icon appears in the tray.
2. Start dragging a file and hold **Alt**: the ring appears.
3. Drop the file on an action. The result is saved next to the original.

**Win + Alt** without a file opens the quick ring: point and release the keys.

## Features

| What you drag | Actions |
|---|---|
| **Photo** | JPG / PNG / WebP, shrink, resize, crop, rotate, filters, collage, pin on top, draw, PDF, strip metadata, remove background, QR |
| **Video** | MP4 / GIF / MP3, H.264 / HEVC / AV1 compression or fit to 10 / 25 / 50 MB, trim, speed, crop, sound, player, split, join, frames |
| **Audio** | MP3 / WAV / M4A / FLAC, shrink, trim, speed, volume, normalize, player, split, join |
| **PDF** | merge, split, rotate, shrink, sign, reorder pages |
| **Folder** | sort by type, date, extension or rules with undo, ZIP |
| **Any file** | ZIP, duplicate, copy path or name, copy to…, move, terminal |
| **No file** | color picker, music, focus, lock, keep awake, themes, accents, materials |

<table>
  <tr>
    <td><img src="docs/assets/photo-en.png" alt="Photo"></td>
    <td><img src="docs/assets/video-en.png" alt="Video"></td>
    <td><img src="docs/assets/pdf-en.png" alt="PDF"></td>
  </tr>
  <tr align="center"><td>Photo</td><td>Video</td><td>PDF</td></tr>
  <tr>
    <td><img src="docs/assets/audio-en.png" alt="Audio"></td>
    <td><img src="docs/assets/folder-en.png" alt="Folder"></td>
    <td><img src="docs/assets/quick-en.png" alt="Win + Alt"></td>
  </tr>
  <tr align="center"><td>Audio</td><td>Folder</td><td>Win + Alt</td></tr>
</table>

Interface languages: Russian, English, Spanish, German, French, Italian.

## Your own modules

AltRing can be extended with your own buttons and windows. A module is a single `.lua` file.

- Buttons for photos, video, audio and other files, windows with sliders and switches, processing through ffmpeg.
- Built-in buttons can be hidden, renamed and reordered, and the accent colour changed.
- Install by dragging the `.lua` into the ring, or tray → Modules → from a file or a link. A module with the same name is replaced.
- Modules run in a sandbox: no network, no launching programs, no access to other files.

An example with a graph, spectrum and listening: [equalizer](examples/modules/equalizer.lua). Start your own from the [template](examples/modules/template.lua); the API is described in [docs/MODULES.md](docs/MODULES.md) (in Russian).

## Compared with ImageMagick

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/time-en-dark.svg">
  <img alt="Processing time: AltRing vs ImageMagick" src="docs/assets/time-en-light.svg">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/mem-en-dark.svg">
  <img alt="Peak memory: AltRing vs ImageMagick" src="docs/assets/mem-en-light.svg">
</picture>

| Output size, MB | AltRing | ImageMagick |
|---|---|---|
| PNG → JPG | 3.7 | 3.5 |
| Resize 50% | 4.1 | 3.8 |
| Rotate 90° | 17.5 | 15.1 |

AltRing is faster at resizing and rotating and uses less memory, but its files are 6–16% larger. The two tools use different compression settings.

<sub>CLI build, Linux x86-64, 1 Xeon core at 2.1 GHz, 4000×2250 PNG (22.8 MB), median of 7 runs, ImageMagick 6.9.13, background removal module left out. The ring itself and Windows were not measured.</sub>

## Compared with Luma Ring

| | AltRing | [Luma Ring](https://lumaring.app/) |
|---|---|---|
| System | Windows 10/11 | macOS 14+, Apple Silicon |
| Price | free | &#36;10 (&#36;14 after 25 December 2026) |
| Source code | open, MIT | not published on its site |

AltRing also has, for example, hand-drawn PDF signatures, background removal, a frame for screenshots, hiding passwords and personal data with a mosaic, audio track choice and update checks.

<sub>Luma Ring facts come from its website and releases page, December 2026.</sub>

## Network and data

- If **ffmpeg** is missing, the app installs it through `winget` on startup.
- Background removal downloads a model (44 MB) once, then runs locally on the CPU.
- Settings and the model are stored in `%LOCALAPPDATA%\Programs\AltRing`.

## How it works

An arrow means "uses". Purple modules are the interface, green ones process files, dashed grey ones are external programs.

```mermaid
flowchart TB
  main["main.rs<br/>entry point"]
  cli["cli.rs<br/>command line"]
  subgraph ui["Interface (Windows)"]
    win["win.rs<br/>windows, tray, mouse"]
    draw["draw.rs<br/>ring and notifications"]
    editor["editor.rs<br/>editors"]
    items["items.rs<br/>menu items and languages"]
    icons["icons.rs<br/>icons"]
    desktop["desktop.rs<br/>desktop"]
    update["update.rs<br/>updates"]
    settings["settings.rs<br/>settings"]
    modules["modules.rs<br/>Lua modules"]
    panel["panel.rs<br/>module windows"]
    winrt["winrt.rs<br/>text recognition"]
  end
  subgraph work["File processing"]
    media["media.rs<br/>file actions"]
    photo["photo.rs<br/>photos"]
    bg["bg.rs<br/>background removal"]
    pdfshrink["pdfshrink.rs<br/>PDF shrink"]
    pdfsign["pdfsign.rs<br/>PDF signature"]
    privacy["privacy.rs<br/>personal data"]
  end
  subgraph ext["External programs"]
    ffmpeg["ffmpeg, ffplay"]
    curl["curl"]
    ocr["Windows OCR"]
  end
  main -->|Windows| win
  main -->|Linux| cli
  win --> draw & editor & items & icons & desktop & update & winrt & media & photo & pdfsign
  cli --> media & items
  draw --> icons & photo
  editor <--> draw
  editor --> items & media & pdfsign & privacy
  desktop --> win
  update --> media
  win --> settings & modules & panel
  modules --> media & photo & items
  panel --> modules & editor
  winrt --> privacy
  media <--> bg
  media --> photo & pdfshrink & pdfsign & privacy & winrt & items & editor
  bg --> photo
  media --> ffmpeg
  update --> curl
  bg --> curl
  winrt --> ocr
  classDef entry fill:#7f0afd,stroke:#7f0afd,color:#ffffff
  classDef gui fill:#7f0afd1f,stroke:#7f0afd,color:#7f0afd
  classDef proc fill:#2ea0431f,stroke:#2ea043,color:#2ea043
  classDef out fill:#8b949e1f,stroke:#8b949e,color:#8b949e,stroke-dasharray:4 3
  class main,cli entry
  class win,draw,editor,items,icons,desktop,update,winrt,settings,modules,panel gui
  class media,photo,bg,pdfshrink,pdfsign,privacy proc
  class ffmpeg,curl,ocr out
```

## Building

You need Rust 1.95 or newer: no exact version is required, any recent one works. The minimum is set by the dependencies, and `Build.bat` installs 1.97 or newer. Dependencies do not build on 1.91.

### Windows

Run `Build.bat` from the project folder. It checks for Rust and MinGW-w64, asks before each install and shows the approximate size (Enter means yes), builds the app and puts `AltRing.exe` in the folder you choose (Downloads by default). The script's messages are in Russian.

By hand, if Rust and MinGW-w64 are installed and `C:\msys64\mingw64\bin` is in PATH:

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
cargo +stable-x86_64-pc-windows-gnu build --release --target x86_64-pc-windows-gnu
```

### Building the exe on Linux

```sh
sudo apt install gcc-mingw-w64-x86-64 binutils-mingw-w64-x86-64
rustup target add x86_64-pc-windows-gnu
./build.sh windows
```

### Linux (command line, no ring)

```sh
./build.sh linux
./dist/altring --help
./dist/altring jpg photo.png
./dist/altring cut video.mp4 5 20
```

Video and audio need `ffmpeg`, background removal needs `curl`. The program help text is in Russian.

Tests: `cargo test --release`

## License

[MIT](LICENSE)
