# Сборка под Linux (x64 / ARM64)

Приложение использует то же Rust-ядро и тот же Tauri-фронтенд, что и Windows,
поэтому отдельный код для Linux не нужен — достаточно собрать проект на Linux-хосте.

## Требования

| Компонент | Версия | Зачем |
|-----------|--------|-------|
| Rust (stable) | 1.75+ | Ядро, CLI и бэкенд Tauri |
| Node.js | 18+ | Сборка Tauri CLI/frontend |
| WebKitGTK | 4.1 | Рендеринг окна Tauri |
| системные библиотеки | см. ниже | Сборка/линковка Tauri |
| yt-dlp | последняя | Подход A (скачивание) |
| ffmpeg | последняя | Склейка video+audio (DASH) |

### Установка системных зависимостей

**Debian / Ubuntu:**
```bash
sudo apt update
sudo apt install -y \
  build-essential curl wget file libssl-dev \
  libwebkit2gtk-4.1-dev libgtk-3-dev \
  libayatana-appindicator3-dev librsvg2-dev \
  libsoup-3.0-dev pkg-config
```

**Fedora / RHEL:**
```bash
sudo dnf install -y \
  gcc gcc-c++ make curl wget file openssl-devel \
  webkit2gtk4.1-devel gtk3-devel \
  libappindicator-gtk3-devel librsvg2-devel \
  libsoup3-devel pkg-config
```

**Arch:**
```bash
sudo pacman -S --needed base-devel curl wget file openssl \
  webkit2gtk-4.1 gtk3 libappindicator-gtk3 librsvg libsoup3 pkgconf
```

### Установка Rust и Node

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"

# Node.js 18+ (через nvm или системный пакет)
sudo apt install -y nodejs npm   # либо nvm
```

## 1. Сборка Rust-ядра и CLI

```bash
cd core
cargo build --release
# бинарник: core/target/release/instasave-cli
```

## 2. Внешние бинарники (yt-dlp + ffmpeg)

Скачайте Linux-версии в папку sidecar-бинарников Tauri одной командой:

```bash
# из корня репозитория
bash scripts/fetch-binaries-linux.sh
```

Скрипт определит архитектуру и положит файлы с нужным target-triple:

```text
ui-windows/src-tauri/binaries/yt-dlp-x86_64-unknown-linux-gnu
ui-windows/src-tauri/binaries/ffmpeg-x86_64-unknown-linux-gnu
```

> При упаковке Tauri кладёт их рядом с исполняемым файлом без суффикса
> (`yt-dlp`, `ffmpeg`) — именно там их ищет ядро
> ([`YtDlp::locate()`](../core/src/ytdlp/mod.rs) и
> [`locate_ffmpeg()`](../core/src/download/ffmpeg.rs)).

Альтернативно бинарники можно взять из PATH системы (`/usr/bin/yt-dlp`,
`/usr/bin/ffmpeg`) или указать пути через переменные окружения
`INSTASAVE_YTDLP` и `FFMPEG_PATH`.

## 3. Использование CLI

```bash
# Скачать Reels в указанную папку
./core/target/release/instasave-cli \
    "https://www.instagram.com/reel/XXXXXXXXXXX/" \
    --out "$HOME/Videos/InstaSave"

# Только извлечь данные без скачивания (отладка парсера)
./core/target/release/instasave-cli "https://www.instagram.com/p/XXXXXXXXXXX/" --info

# Через прокси
./core/target/release/instasave-cli "<url>" --out "<dir>" --proxy "socks5://127.0.0.1:1080"
```

## 4. Сборка GUI (Tauri)

```bash
cd ui-windows
npm install
npm run tauri build
```

Результат в `ui-windows/src-tauri/target/release/bundle/`:

```text
bundle/deb/InstaSave_*.deb          # Debian/Ubuntu
bundle/rpm/InstaSave-*.rpm          # Fedora/RHEL
bundle/appimage/InstaSave_*.AppImage
```

### Ограничение целевых форматов

По умолчанию `tauri.conf.json` собирает `"targets": "all"`. Собрать только нужное:

```bash
# только AppImage
npm run tauri build -- --bundles appimage
# только deb
npm run tauri build -- --bundles deb
# только rpm
npm run tauri build -- --bundles rpm
```

## 5. Запуск из исходников (dev)

```bash
# терминал 1: подготовить sidecar-бинарники (один раз)
bash scripts/fetch-binaries-linux.sh

# запуск приложения в dev-режиме
cd ui-windows
npm install
npm run dev
```

## Особенности платформы, учтённые в коде

* **Папка сохранения по умолчанию** ([`default_save_dir()`](../ui-windows/src-tauri/src/main.rs)):
  `$XDG_VIDEOS_DIR/InstaSave`, иначе `$HOME/Videos/InstaSave`.
* **Флаг «без консольного окна»** применяется только на Windows (`CREATE_NO_WINDOW`),
  на Linux он не используется.
* **Поиск бинарников** учитывает отсутствие `.exe` на Linux
  ([`ffmpeg.rs`](../core/src/download/ffmpeg.rs), [`ytdlp/mod.rs`](../core/src/ytdlp/mod.rs)).
* **Иконки** — в `bundle.icon` добавлены PNG (`32x32.png`, `128x128.png`,
  `128x128@2x.png`, `icon.png`), обязательные для Linux-бандлера.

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

* `error: failed to run custom build command for ... gtk` → не установлены
  `libwebkit2gtk-4.1-dev` / `libgtk-3-dev` (или их аналоги).
* `Package webkit2gtk-4.1 was not found` → на старых дистрибутивах
  доступна только `webkit2gtk-4.0`; используйте Tauri 2 с WebKitGTK 4.1
  или обновите дистрибутив.
* AppImage не стартует → проверьте, что установлен FUSE
  (`sudo apt install -y libfuse2`).
* `ffmpeg не найден` → положите бинарник рядом с приложением или задайте
  `FFMPEG_PATH`; для DASH-потоков FFmpeg обязателен.
* `yt-dlp не найден` → задайте `INSTASAVE_YTDLP` или положите `yt-dlp` в PATH;
  без него сработает fallback-парсинг.
* Ошибка «login required» от yt-dlp → это ожидаемый login-wall; приложение
  покажет честное сообщение о работе без авторизации.
