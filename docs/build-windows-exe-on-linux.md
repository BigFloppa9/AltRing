# Сборка AltRing.exe в среде Claude (Linux -> Windows)

В чате нет rustup, поэтому Rust берётся из conda-forge (домен conda.anaconda.org разрешён), линкер из apt.

1. Скачать repodata: https://conda.anaconda.org/conda-forge/{linux-64,noarch}/repodata.json
2. Взять пакеты одной версии (на момент работы 1.100.1): `rust` (linux-64), `rust-std-x86_64-pc-windows-gnu` (noarch), `rust-std-x86_64-unknown-linux-gnu` (noarch).
3. Распаковать .conda: `unzip` -> `pkg-*.tar.zst` -> `tar -I zstd -xf` в одну папку (apt: zstd).
4. Стандартную библиотеку Windows перенести: `Library/lib/rustlib/x86_64-pc-windows-gnu` -> `lib/rustlib/`.
5. `apt-get install gcc gcc-mingw-w64-x86-64`.
6. `PATH=<папка>/bin:$PATH cargo build --release --target x86_64-pc-windows-gnu`
   Нужен `.cargo/config.toml`: `[target.x86_64-pc-windows-gnu] linker = "x86_64-w64-mingw32-gcc"`.
7. Тесты логики (без окон) идут на Linux: `cargo test`. Код окон (`src/win.rs`) проверяется только сборкой.
8. Предпросмотр кольца рисует тест `draw::tests::preview` в /tmp/preview.png - его нужно смотреть глазами до выдачи.
