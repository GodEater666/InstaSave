#!/usr/bin/env bash
#
# Сборка iOS-приложения InstaSave.
#
# ВАЖНО: этот скрипт работает ТОЛЬКО на macOS — iOS-приложения можно собирать
# исключительно с Xcode (требование Apple). На Windows/Linux запустить нельзя.
#
# Использование:
#   chmod +x build.sh
#   ./build.sh                 # сборка под симулятор
#   ./build.sh device          # архив под устройство (нужен DEVELOPMENT_TEAM)
#
set -euo pipefail

MODE="${1:-simulator}"
PROJECT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$PROJECT_DIR"

# --- Проверка платформы ---------------------------------------------------
if [[ "$(uname -s)" != "Darwin" ]]; then
    echo "ОШИБКА: сборка iOS возможна только на macOS (нужен Xcode)." >&2
    echo "Текущая ОС: $(uname -s)" >&2
    exit 1
fi

if ! command -v xcodebuild >/dev/null 2>&1; then
    echo "ОШИБКА: не найден xcodebuild. Установите Xcode из App Store и выполните:" >&2
    echo "  sudo xcode-select --switch /Applications/Xcode.app/Contents/Developer" >&2
    exit 1
fi

# --- XcodeGen -------------------------------------------------------------
if ! command -v xcodegen >/dev/null 2>&1; then
    echo "==> XcodeGen не найден, устанавливаю через Homebrew…"
    if ! command -v brew >/dev/null 2>&1; then
        echo "ОШИБКА: нет ни xcodegen, ни brew. Установите Homebrew (https://brew.sh)" >&2
        echo "или XcodeGen вручную: brew install xcodegen" >&2
        exit 1
    fi
    brew install xcodegen
fi

echo "==> Генерирую InstaSave.xcodeproj из project.yml"
xcodegen generate

# --- Сборка ---------------------------------------------------------------
if [[ "$MODE" == "device" ]]; then
    echo "==> Сборка архива под устройство (Release)"
    xcodebuild \
        -project InstaSave.xcodeproj \
        -scheme InstaSave \
        -configuration Release \
        -sdk iphoneos \
        -destination 'generic/platform=iOS' \
        -archivePath "$PROJECT_DIR/build/InstaSave.xcarchive" \
        -allowProvisioningUpdates \
        archive

    echo "==> Экспорт .ipa (экспорт описан в exportOptions.plist)"
    if [[ -f "$PROJECT_DIR/exportOptions.plist" ]]; then
        xcodebuild -exportArchive \
            -archivePath "$PROJECT_DIR/build/InstaSave.xcarchive" \
            -exportPath "$PROJECT_DIR/build/export" \
            -exportOptionsPlist "$PROJECT_DIR/exportOptions.plist" \
            -allowProvisioningUpdates
        echo "Готово: $PROJECT_DIR/build/export"
    else
        echo "Замечание: нет exportOptions.plist — .ipa не экспортирован,"
        echo "но .xcarchive готов: $PROJECT_DIR/build/InstaSave.xcarchive"
    fi
else
    echo "==> Сборка под симулятор (Debug)"
    xcodebuild \
        -project InstaSave.xcodeproj \
        -scheme InstaSave \
        -configuration Debug \
        -sdk iphonesimulator \
        -destination 'generic/platform=iOS Simulator' \
        -derivedDataPath "$PROJECT_DIR/build" \
        CODE_SIGNING_ALLOWED=NO \
        build

    echo "==> Запуск в симуляторе (открываю Xcode-проект)"
    echo "Готово. .app: $PROJECT_DIR/build/Build/Products/Debug-iphonesimulator/InstaSave.app"
    echo "Для запуска откройте проект: open InstaSave.xcodeproj (⌘R)"
fi
