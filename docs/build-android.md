# Сборка под Android

## Требования

| Компонент | Версия |
|-----------|--------|
| Android Studio | Hedgehog 2023.1+ |
| JDK | 17 |
| Android SDK | API 34 (compileSdk), minSdk 24 |
| NDK | 26.x (для Rust-ядра через JNI) |
| Rust + Android targets | `rustup target add aarch64-linux-android armv7-linux-androideabi` |
| cargo-ndk | `cargo install cargo-ndk` |

## Структура Android-модуля

```text
ui-android/
└─ app/
   ├─ build.gradle.kts
   └─ src/main/
      ├─ AndroidManifest.xml
      ├─ java/com/instasave/
      │  ├─ MainActivity.kt              # Compose UI
      │  ├─ parser/InstagramParser.kt    # Подход B (без cookies)
      │  ├─ download/YtDlpRunner.kt      # Подход A (youtubedl-android)
      │  ├─ download/DownloadManager.kt
      │  ├─ storage/MediaStoreSaver.kt   # Scoped Storage
      │  └─ ui/DownloadViewModel.kt
      └─ res/...
```

## Зависимости (Gradle)

В `app/build.gradle.kts`:
```kotlin
dependencies {
    implementation("androidx.core:core-ktx:1.12.0")
    implementation("androidx.activity:activity-compose:1.8.2")
    implementation(platform("androidx.compose:compose-bom:2024.02.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.7.0")

    // Подход B: HTTP + HTML/JSON
    implementation("com.squareup.okhttp3:okhttp:4.12.0")
    implementation("org.json:json:20231013")

    // Подход A: yt-dlp
    implementation("io.github.junkfood02.youtubedl-android:library:0.17.4")
    implementation("io.github.junkfood02.youtubedl-android:ffmpeg:0.17.4")
}
```

## Разрешения (AndroidManifest.xml)

```xml
<uses-permission android:name="android.permission.INTERNET" />
<uses-permission android:name="android.permission.ACCESS_NETWORK_STATE" />
<!-- Для API < 29 -->
<uses-permission android:name="android.permission.WRITE_EXTERNAL_STORAGE"
    android:maxSdkVersion="28" />
```

## Инициализация yt-dlp (в `Application.onCreate`)

```kotlin
YoutubeDL.getInstance().init(applicationContext)
```

## Сборка

```bash
# 1. Debug APK
cd ui-android
./gradlew assembleDebug
adb install -r app/build/outputs/apk/debug/app-debug.apk

# 2. Release (подписанный)
./gradlew assembleRelease
# APK: app/build/outputs/apk/release/app-release.apk
```

## Сборка Rust-ядра под Android (опционально)

Если нужно вызывать общее Rust-ядро через JNI/UniFFI:
```bash
cd core
cargo ndk -t arm64-v8a -t armeabi-v7a -o ../ui-android/app/src/main/jniLibs build --release
```
Полученные `.so` попадут в `jniLibs/<abi>/libinstasave_core.so`.

> Примечание: в MVP Android использует **нативный Kotlin-парсер** (подход B)
> и библиотеку `youtubedl-android` (подход A) — это быстрее и проще, чем JNI.
> JNI к Rust-ядру — задел на будущее для полного шаринга логики.

## Scoped Storage

* **API ≥ 29:** сохранение в `MediaStore` → коллекция `Movies/InstaSave/`.
* **API < 29:** запись в `Environment.getExternalStoragePublicDirectory(DIRECTORY_MOVIES)`.
* **Пользовательские пути:** через Storage Access Framework (SAF) — `ACTION_OPEN_DOCUMENT_TREE`.

Реализация: [`MediaStoreSaver.kt`](../ui-android/app/src/main/java/com/instasave/storage/MediaStoreSaver.kt).

## Диагностика

* `UnsatisfiedLinkError` → проверьте `abiFilters` и наличие `.so`.
* yt-dlp не стартует → вызовите `YoutubeDL.getInstance().init(context)` до первого запуска.
* Файл не виден в галерее → убедитесь, что запись идёт через `MediaStore`, а не в приватную папку.
