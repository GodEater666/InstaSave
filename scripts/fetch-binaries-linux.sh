#!/usr/bin/env bash
# Загрузка Linux-бинарников yt-dlp и ffmpeg в формате Tauri sidecar.
#
# Tauri требует, чтобы имя файла заканчивалось target-triple платформы:
#   binaries/yt-dlp-x86_64-unknown-linux-gnu
#   binaries/ffmpeg-x86_64-unknown-linux-gnu
# При упаковке они кладутся рядом с исполняемым файлом уже без суффикса
# (yt-dlp, ffmpeg) — именно там их ищет Rust-ядро (см. core/src/ytdlp, core/src/download/ffmpeg.rs).
#
# Использование:
#   bash scripts/fetch-binaries-linux.sh
set -euo pipefail

# --- Определяем target triple ---
ARCH="$(uname -m)"
case "$ARCH" in
  x86_64)         TRIPLE="x86_64-unknown-linux-gnu";  FF_ARCH="amd64" ;;
  aarch64|arm64)  TRIPLE="aarch64-unknown-linux-gnu"; FF_ARCH="arm64" ;;
  *)
    echo "Неподдерживаемая архитектура: $ARCH" >&2
    exit 1
    ;;
esac

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="$ROOT/ui-windows/src-tauri/binaries"
mkdir -p "$DEST"

echo "==> Target triple : $TRIPLE"
echo "==> Назначение    : $DEST"

need() { command -v "$1" >/dev/null 2>&1 || { echo "Не найдено: $1" >&2; exit 1; }; }
need curl
need tar

# --- 1) yt-dlp (официальный Linux-бинарник) ---
echo "==> Скачиваю yt-dlp..."
curl -fL --retry 3 --retry-delay 2 \
  -o "$DEST/yt-dlp-$TRIPLE" \
  "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp"
chmod +x "$DEST/yt-dlp-$TRIPLE"

# --- 2) ffmpeg (статическая сборка johnvansickle) ---
echo "==> Скачиваю ffmpeg (static, ${FF_ARCH})..."
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
curl -fL --retry 3 --retry-delay 2 \
  -o "$TMP/ffmpeg.tar.xz" \
  "https://johnvansickle.com/ffmpeg/releases/ffmpeg-release-${FF_ARCH}-static.tar.xz"
tar -xf "$TMP/ffmpeg.tar.xz" -C "$TMP"
cp "$TMP"/ffmpeg-*-static/ffmpeg "$DEST/ffmpeg-$TRIPLE"
chmod +x "$DEST/ffmpeg-$TRIPLE"

echo "==> Готово. Содержимое $DEST:"
ls -l "$DEST"
