#!/usr/bin/env bash
# Сборка из одного исходника: ./build.sh windows | linux | all   (результат в dist/)
# Нужно: rust (для Windows ещё цель x86_64-pc-windows-gnu и пакет mingw-w64, см. BUILD.md)
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p dist
what="${1:-all}"
case "$what" in windows|win|linux|all) ;; *) echo "использование: $0 windows|linux|all"; exit 1 ;; esac
if [[ $what == windows || $what == win || $what == all ]]; then
  cargo build --release --target x86_64-pc-windows-gnu
  cp target/x86_64-pc-windows-gnu/release/AltRing.exe dist/AltRing.exe
  echo "dist/AltRing.exe"
fi
if [[ $what == linux || $what == all ]]; then
  cargo build --release --target x86_64-unknown-linux-gnu
  cp target/x86_64-unknown-linux-gnu/release/AltRing dist/altring
  echo "dist/altring"
fi
