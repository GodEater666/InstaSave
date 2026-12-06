package com.instasave

import android.app.Application
import com.yausername.youtubedl_android.YoutubeDL

/**
 * Точка инициализации yt-dlp (подход A). Обязательно до первого запуска загрузки.
 *
 * Важно: yt-dlp инициализируется без cookies и без какого-либо входа.
 */
class InstaSaveApp : Application() {
    override fun onCreate() {
        super.onCreate()
        runCatching {
            YoutubeDL.getInstance().init(this)
        }.onFailure {
            // Инициализация может не требоваться при использовании только парсера (подход B).
            android.util.Log.w("InstaSave", "yt-dlp init failed: ${it.message}")
        }
    }
}
