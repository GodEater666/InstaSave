# Сборка под Windows (x64)

## Требования

| Компонент | Версия | Зачем |
|-----------|--------|-------|
| Rust (MSVC toolchain) | 1.75+ | Ядро и CLI |
| Visual Studio Build Tools | 2022, «Desktop development with C++» | Линкер MSVC |
| Node.js | 18+ (только для Tauri UI) | Сборка frontend/бэкенда Tauri |
| yt-dlp.exe | последняя | Подход A |
| ffmpeg.exe | последняя | Склейка video+audio |

Установка Rust:
```powershell
winget install Rustlang.Rustup
rustup default stable-msvc
```

## 1. Сборка Rust-ядра и CLI

```powershell
cd core
cargo build --release
```
Результат:
```
core\target\release\instasave-cli.exe
```

## 2. Скачивание внешних бинарников

```powershell
# yt-dlp
Invoke-WebRequest -Uri "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe" `
  -OutFile ".\core\target\release\yt-dlp.exe"

# ffmpeg (static build)
Invoke-WebRequest -Uri "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip" `
  -OutFile "$env:TEMP\ffmpeg.zip"
Expand-Archive "$env:TEMP\ffmpeg.zip" -DestinationPath "$env:TEMP\ffmpeg"
Copy-Item "$env:TEMP\ffmpeg\ffmpeg-*\bin\ffmpeg.exe" ".\core\target\release\ffmpeg.exe"
```

## 3. Использование CLI

```powershell
# Скачать Reels в указанную папку (нативный выбор папки — в UI, в CLI через --out)
.\core\target\release\instasave-cli.exe `
    "https://www.instagram.com/reel/XXXXXXXXXXX/" `
    --out "C:\Downloads\InstaSave"

# Только извлечь ссылку без скачивания (отладка парсера)
.\core\target\release\instasave-cli.exe "https://www.instagram.com/p/XXXXXXXXXXX/" --info

# Через прокси
.\core\target\release\instasave-cli.exe "<url>" --out "<dir>" --proxy "socks5://127.0.0.1:1080"
```

## 4. Сборка GUI (Tauri)

```powershell
cd ui-windows
npm install
npm run tauri build
```
Результат:
```
ui-windows\src-tauri\target\release\bundle\msi\InstaSave_*.msi
ui-windows\src-tauri\target\release\bundle\nsis\InstaSave_*_x64-setup.exe
```

## 5. Упаковка sidecar-бинарников

Tauri «sidecar» — это бинарник, поставляемый вместе с приложением.
Положите `yt-dlp.exe` и `ffmpeg.exe` в `ui-windows/src-tauri/binaries/`
с суффиксом целевой платформы:
```
binaries/yt-dlp-x86_64-pc-windows-msvc.exe
binaries/ffmpeg-x86_64-pc-windows-msvc.exe
```
и объявите их в `tauri.conf.json` (см. пример в репозитории).

## Коды возврата CLI

| Код | Значение |
|-----|----------|
| 0 | Успех |
| 2 | Требуется авторизация (login-wall) |
| 3 | Не распознана ссылка |
| 4 | Медиа не найдено |
| 5 | Ошибка сети / 429 |
| 1 | Прочее |

## Диагностика

* `cargo build` падает на линкере → установите VS Build Tools (MSVC).
* `yt-dlp` возвращает «login required» → это ожидаемый login-wall; приложение
  покажет честное сообщение. Проверьте ссылку на публичность в браузере в режиме инкогнито.
* FFmpeg не найден → положите `ffmpeg.exe` рядом с ядром или задайте `FFMPEG_PATH`.
