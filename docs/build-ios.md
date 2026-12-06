# Сборка под iOS

iOS-приложение — нативное, на **Swift + SwiftUI**. Как и Android, в MVP оно
использует **подход B** (прямой парсинг публичной страницы) и сохраняет результат
в системную галерею (**Photos**).

> Почему на iOS нет подхода A (yt-dlp)?
> Песочница iOS запрещает запуск сторонних бинарников и встраивание
> Python-рантайма (как это делает `youtubedl-android`). Поэтому на iOS
> реализован только нативный парсер без авторизации и cookies.

---

## Требования

| Компонент | Версия |
|-----------|--------|
| macOS | 13 Ventura или новее |
| Xcode | 15+ |
| XcodeGen | 2.38+ (`brew install xcodegen`) |
| iOS (устройство) | 16.0+ |

Rust-ядро (`core`) для базовой сборки **не требуется** — iOS-приложение
самодостаточно. Общий Rust-код можно подключить позже (см. раздел ниже).

---

## Структура iOS-модуля

```text
ui-ios/
├─ project.yml                       # Спецификация XcodeGen
├─ InstaSave/
│  ├─ InstaSaveApp.swift             # @main — точка входа
│  ├─ ContentView.swift              # SwiftUI-экран (аналог Compose-экрана)
│  ├─ Info.plist                     # Разрешения (NSPhotoLibraryAddUsageDescription)
│  ├─ Assets.xcassets/               # Каталог ассетов (иконка)
│  └─ Download/
│     ├─ InstagramParser.swift       # Подход B: embed → OG → JSON (без cookies)
│     ├─ FileDownloader.swift        # Потоковая загрузка с прогрессом
│     ├─ PhotoLibrarySaver.swift     # Сохранение в галерею (Photos)
│     └─ DownloadViewModel.swift     # Логика экрана
└─ ...
```

---

## Сборка

```bash
# 1. Сгенерировать .xcodeproj из project.yml
cd ui-ios
xcodegen generate

# 2. Открыть проект
open InstaSave.xcodeproj
```

Далее в Xcode: выберите симулятор (например, **iPhone 15**) и нажмите **Run** (⌘R).

### Сборка из командной строки

```bash
# Симулятор
cd ui-ios
xcodebuild -scheme InstaSave \
  -destination 'platform=iOS Simulator,name=iPhone 15' \
  build

# Устройство (нужен Apple Developer Team ID в project.yml → DEVELOPMENT_TEAM)
xcodebuild -scheme InstaSave \
  -destination 'generic/platform=iOS' \
  -allowProvisioningUpdates \
  build
```

### Сборка одним скриптом

В [`ui-ios/build.sh`](../ui-ios/build.sh) собраны все шаги (генерация проекта + сборка):

```bash
cd ui-ios
chmod +x build.sh
./build.sh            # под симулятор
./build.sh device     # архив под устройство (нужен DEVELOPMENT_TEAM)
```

---

## Сборка в облаке (без собственного Mac)

iOS-билд можно получить на облачном macOS-раннере **GitHub Actions** — это
единственный способ собрать приложение без физического Mac.

### Шаг 1. Создайте пустой репозиторий на GitHub

На [github.com/new](https://github.com/new) создайте репозиторий (например,
`InstaSave`). **Не** добавляйте README/.gitignore/LICENSE — они уже есть локально.

### Шаг 2. Запушьте код

Локальный репозиторий уже инициализирован (ветка `main`, первый коммит сделан).
Выполните (замените `USER` на ваш логин GitHub):

```bash
git remote add origin https://github.com/USER/InstaSave.git
git push -u origin main
```

> Файл [`.gitignore`](../.gitignore) уже исключает крупные артефакты
> (`target/`, `dist-linux/`, sidecar-бинарники), поэтому репозиторий лёгкий.

### Шаг 3. Запустите сборку

* Откройте вкладку **Actions** → выберите workflow **Build iOS** → **Run workflow**.
* Сборка также запускается автоматически при пуше изменений в `ui-ios/**`.

### Шаг 4. Скачайте артефакт

По завершении сборки откройте её в **Actions** и внизу скачайте артефакт
**`InstaSave-iOS`**, содержащий:
* `InstaSave-simulator.app.zip` — запускаемый `.app` для симулятора iOS.
* `InstaSave-device-unsigned.app.zip` — `.app` под устройство **без подписи**.

> Установка на реальный iPhone/iPad требует подписи Apple Developer
> (сертификат + provisioning profile). Для этого добавьте в репозиторий секреты
> (`BUILD_CERTIFICATE_BASE64`, `P12_PASSWORD`, `PROVISIONING_PROFILE_BASE64`)
> и шаг импорта сертификата, либо собирайте локально на Mac с `./build.sh device`.

---

## Разрешения

Приложение запрашивает доступ к галерее **только для добавления** медиа.
Соответствующий ключ задан в [`Info.plist`](../ui-ios/InstaSave/Info.plist):

```xml
<key>NSPhotoLibraryAddUsageDescription</key>
<string>Приложению нужен доступ, чтобы сохранять скачанные видео в вашу галерею.</string>
```

Разрешение запрашивается в момент первой загрузки через
`PHPhotoLibrary.requestAuthorization(for: .addOnly)`.

---

## Как это работает

1. Пользователь вставляет ссылку на Reels / пост / IGTV.
2. [`InstagramParser`](../ui-ios/InstaSave/Download/InstagramParser.swift) последовательно
   запрашивает `embed` → основную страницу (OG) → API-заглушку, используя заголовки
   мобильного браузера. **Cookies не передаются.**
3. Если найден прямой `video_url` — [`FileDownloader`](../ui-ios/InstaSave/Download/FileDownloader.swift)
   скачивает progressive MP4 с отображением прогресса.
4. [`PhotoLibrarySaver`](../ui-ios/InstaSave/Download/PhotoLibrarySaver.swift)
   сохраняет файл в галерею.
5. Если везде login-wall — показывается честное сообщение о необходимости входа.

---

## Диагностика

* **Ссылка не распознаётся** → проверьте формат (`instagram.com/reel/…`, `/p/…`, `/tv/…`).
* **«Требуется вход»** → Instagram отдаёт login-wall для этого контента; скачать без
  авторизации нельзя (приложение принципиально не использует cookies).
* **Видео не появляется в галерее** → проверьте доступ: Настройки → InstaSave → Фото.
* **`No such module` при `xcodegen`** → обновите XcodeGen (`brew upgrade xcodegen`).

---

## Подключение общего Rust-ядра (задел на будущее)

В MVP iOS и Android используют собственные нативные парсеры (подход B). Позже
общую логику можно вынести в Rust-ядро `core` и подключить к iOS как XCFramework.

```bash
# На macOS, с установленным Xcode и rustup
bash scripts/build-ios-core.sh
# результат: core/target/InstaSaveCore.xcframework
```

Далее нужно:
1. Сгенерировать Swift-биндинги (UniFFI или `cbindgen` + C-заголовки).
2. Добавить `InstaSaveCore.xcframework` в таргет `InstaSave` (project.yml → `dependencies`).
3. Заменить нативные реализации на вызовы ядра.

Это устранит дублирование логики между платформами.
