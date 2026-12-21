@echo off
chcp 65001 >nul
set "BAT=%~f0"
powershell -NoProfile -ExecutionPolicy Bypass -Command "iex (((Get-Content -LiteralPath $env:BAT -Raw -Encoding UTF8) -split '(?m)^#PS\r?$')[1])"
pause
exit /b
#PS
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = 'Tls12'
$tc = 'stable-x86_64-pc-windows-gnu'
$msys = 'C:\msys64'
$mingw = "$msys\mingw64\bin"

function Ask($what, $size) {
    $a = Read-Host "Установить $what ($size)? Y/n"
    if ($a -match '^\s*(n|no|н|нет)\s*$') { throw "Без «$what» сборка невозможна." }
}
function Check($step) { if ($LASTEXITCODE -ne 0) { throw "Не получилось: $step (код $LASTEXITCODE)" } }

try {
    Set-Location -LiteralPath (Split-Path -LiteralPath $env:BAT)
    if (-not (Test-Path Cargo.toml)) { throw 'Build.bat должен лежать рядом с Cargo.toml.' }
    $env:Path = "$env:USERPROFILE\.cargo\bin;$mingw;$env:Path"

    if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) {
        Ask 'Rust' 'скачать примерно 250 МБ, на диске около 1 ГБ'
        $init = "$env:TEMP\rustup-init.exe"
        Invoke-WebRequest 'https://win.rustup.rs/x86_64' -OutFile $init -UseBasicParsing
        & $init -y --default-host x86_64-pc-windows-gnu --default-toolchain stable --profile minimal
        Check 'установка Rust'
    }

    $ver = $null
    if ((rustup toolchain list) -match $tc) { if ((rustup run $tc rustc --version) -match '(\d+\.\d+\.\d+)') { $ver = [version]$Matches[1] } }
    if (-not $ver -or $ver -lt [version]'1.97.0') {
        Ask "набор инструментов $tc (Rust 1.97+)" 'скачать примерно 250 МБ'
        rustup toolchain install $tc --profile minimal
        Check 'установка набора инструментов'
    }

    if (-not (Test-Path "$msys\usr\bin\bash.exe")) {
        if (-not (Get-Command winget -ErrorAction SilentlyContinue)) { throw 'Нет winget. Установите MSYS2 с https://www.msys2.org в C:\msys64 и запустите Build.bat снова.' }
        Ask 'MSYS2' 'скачать примерно 90 МБ, на диске около 400 МБ'
        winget install -e --id MSYS2.MSYS2 --accept-package-agreements --accept-source-agreements
        Check 'установка MSYS2'
    }

    if (-not (Test-Path "$mingw\x86_64-w64-mingw32-gcc.exe") -or -not (Test-Path "$mingw\windres.exe")) {
        Ask 'компилятор MinGW-w64 (gcc, binutils)' 'скачать примерно 100 МБ, на диске около 600 МБ'
        & "$msys\usr\bin\bash.exe" -lc 'pacman -Sy --needed --noconfirm mingw-w64-x86_64-gcc mingw-w64-x86_64-binutils'
        Check 'установка MinGW-w64'
    }
    if (-not (Test-Path "$mingw\x86_64-w64-mingw32-windres.exe")) { Copy-Item "$mingw\windres.exe" "$mingw\x86_64-w64-mingw32-windres.exe" }

    if (-not (Test-Path target)) { Write-Host 'Первая сборка скачает библиотеки (около 50 МБ) и займёт на диске до 2 ГБ.' }
    cargo "+$tc" build --release --target x86_64-pc-windows-gnu
    Check 'сборка'

    $def = (New-Object -ComObject Shell.Application).Namespace('shell:Downloads').Self.Path
    $dir = (Read-Host "Куда положить AltRing.exe? (Enter: $def)").Trim().Trim('"')
    if (-not $dir) { $dir = $def }
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    Copy-Item target\x86_64-pc-windows-gnu\release\AltRing.exe $dir -Force
    Write-Host "Готово: $(Join-Path $dir 'AltRing.exe')" -ForegroundColor Green
} catch {
    Write-Host "Ошибка: $($_.Exception.Message)" -ForegroundColor Red
}
