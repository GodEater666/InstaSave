#!/usr/bin/env bash
#
# Сборка общего Rust-ядра (core) под iOS в виде XCFramework.
#
# ЭТО ЗАДЕЛ на будущее: в MVP iOS-приложение использует нативный Swift-парсер
# (подход B), как и Android. Скрипт позволяет позже подключить общее ядро
# напрямую, чтобы не дублировать логику парсинга/загрузки.
#
# Требуется macOS с установленным Xcode и rustup.
#
# Использование:
#   bash scripts/build-ios-core.sh
#
# Результат: core/target/InstaSaveCore.xcframework
#
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
CORE_DIR="$ROOT_DIR/core"
OUT_DIR="$CORE_DIR/target"
LIB_NAME="instasave_core"

echo "==> Добавляем iOS-таргеты Rust (если ещё не добавлены)"
rustup target add aarch64-apple-ios \
                 aarch64-apple-ios-sim \
                 x86_64-apple-ios

echo "==> Собираем статические библиотеки ядра"
cd "$CORE_DIR"

cargo build --release --target aarch64-apple-ios
cargo build --release --target aarch64-apple-ios-sim
cargo build --release --target x86_64-apple-ios

DEVICE_LIB="$CORE_DIR/target/aarch64-apple-ios/release/lib${LIB_NAME}.a"
SIM_ARM_LIB="$CORE_DIR/target/aarch64-apple-ios-sim/release/lib${LIB_NAME}.a"
SIM_X86_LIB="$CORE_DIR/target/x86_64-apple-ios/release/lib${LIB_NAME}.a"

echo "==> Объединяем симуляторные слайсы (arm64 + x86_64) в fat-архив"
SIM_FAT="$OUT_DIR/lib${LIB_NAME}-sim.a"
lipo -create "$SIM_ARM_LIB" "$SIM_X86_LIB" -output "$SIM_FAT"

echo "==> Формируем XCFramework"
rm -rf "$OUT_DIR/InstaSaveCore.xcframework"
xcodebuild -create-xcframework \
    -library "$DEVICE_LIB" \
    -library "$SIM_FAT" \
    -output "$OUT_DIR/InstaSaveCore.xcframework"

echo "Готово: $OUT_DIR/InstaSaveCore.xcframework"
echo
echo "Дальше нужно сгенерировать Swift-биндинги (UniFFI/cbindgen) и"
echo "подключить XCFramework к таргету InstaSave в project.yml."
