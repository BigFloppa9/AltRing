<h1 align="center">AltRing</h1>

<p align="center"><b>A ring of file actions for Windows.</b><br>
Drag a file, hold Alt, drop it on an action.</p>

<p align="center"><a href="README.md">русский</a> · <b>English</b></p>

<p align="center">
  <img src="docs/assets/hero-en.png" width="100%" alt="AltRing rings for photo, video and the quick ring"><br>
  <sub><a href="docs/assets/showcase.mp4">Demo video (74 s)</a></sub>
</p>

<p align="center">
  <b><a href="../../releases">Download AltRing.exe</a></b> · Windows 10/11, about 38 MB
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

Interface languages: Russian, English, Spanish, German, French.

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

[Luma Ring](https://lumaring.app/) does a similar job on macOS. Speed is not compared: the two run on different systems and there are no measurements on the same hardware and files.

| | AltRing | Luma Ring |
|---|---|---|
| System | Windows 10/11 | macOS 14+, Apple Silicon |
| Price | free | $10 ($14 after 25 December 2026) |
| Source code | open, MIT | not published on its site |
| Download size | about 38 MB | about 20 MB |
| Key | Alt | Option |
| Clipboard history, app uninstaller | no | yes |

<sub>Luma Ring facts come from its website and releases page, December 2026.</sub>

## Network and data

- If **ffmpeg** is missing, the app installs it through `winget` on startup.
- Background removal downloads a model (44 MB) once, then runs locally on the CPU.
- Settings and the model are stored in `%LOCALAPPDATA%\Programs\AltRing`.

## How it works

```mermaid
flowchart LR
  A["Ring (win.rs)"] --> C["Actions (media.rs)"]
  B["CLI (cli.rs)"] --> C
  C --> D["ffmpeg"]
  C --> E["Photo, PDF, background"]
  A --> F["Mini editor (editor.rs)"]
```

## Building

You need Rust 1.97 (dependencies no longer build on 1.91).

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
