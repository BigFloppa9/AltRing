# Сборка AltRing

Один исходник, две сборки.

| Команда | Результат |
|---|---|
| `cargo win` или `./build.sh windows` | `AltRing.exe` (кольцо, Windows 10/11) |
| `cargo linux` или `./build.sh linux` | `altring` (консольная, Linux x86-64) |
| `./build.sh all` | обе сборки в `dist/` |

Нужно: Rust 1.97+, для Windows-сборки на Linux ещё `rustup target add x86_64-pc-windows-gnu` и `gcc-mingw-w64-x86-64`.
Если Rust ставится без rustup (conda): положить `rust-std-x86_64-pc-windows-gnu` рядом со стандартной библиотекой, подробности в `resources/build-windows-exe-on-linux.md`.

Тесты: `cargo test --release` (на Linux; проверяют логику, кольцо рисуется в PNG).

Linux-сборка: `altring --help`, `altring действия`, например `altring bg фото.jpg`, `altring clean фото.jpg`, `altring volume песня.mp3 6`.
Окно-кольцо, редактор, рабочий стол, OCR Windows и просмотр PDF есть только в Windows-сборке.

Linux-бинарник `altring` (без расширения) - консольная программа без окна: `chmod +x altring && ./altring --help`. Для работы на Windows он не нужен.
