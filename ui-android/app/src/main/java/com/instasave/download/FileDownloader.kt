package com.instasave.download

import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.File
import java.net.Proxy
import java.util.concurrent.TimeUnit

/**
 * Простой потоковый загрузчик (для progressive MP4 из парсера, подход B).
 */
class FileDownloader(proxy: Proxy? = null) {

    private val client = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(60, TimeUnit.SECONDS)
        .apply { if (proxy != null) proxy(proxy) }
        .build()

    /** Скачать [url] в [dest], сообщая прогресс 0..100 через [onProgress]. */
    fun download(url: String, dest: File, onProgress: (Float) -> Unit) {
        dest.parentFile?.mkdirs()
        val request = Request.Builder()
            .url(url)
            .header("User-Agent", UA)
            .header("Referer", "https://www.instagram.com/")
            .header("Accept", "*/*")
            .build()

        client.newCall(request).execute().use { resp ->
            android.util.Log.d(
                TAG,
                "GET ${url.substringBefore('?')} -> HTTP ${resp.code} " +
                    "ctype=${resp.header("Content-Type")} len=${resp.body?.contentLength()}",
            )
            if (!resp.isSuccessful) {
                throw YtDlpRunner.DownloadException("HTTP ${resp.code}")
            }
            val body = resp.body ?: throw YtDlpRunner.DownloadException("Пустой ответ")
            val total = body.contentLength()
            body.byteStream().use { input ->
                dest.outputStream().use { output ->
                    val buffer = ByteArray(64 * 1024)
                    var read = 0L
                    var lastPercent = -1
                    while (true) {
                        val n = input.read(buffer)
                        if (n < 0) break
                        output.write(buffer, 0, n)
                        read += n
                        if (total > 0) {
                            val percent = ((read * 100) / total).toInt()
                            if (percent != lastPercent) {
                                lastPercent = percent
                                onProgress(percent.toFloat())
                            }
                        }
                    }
                }
            }
        }
    }

    companion object {
        private const val TAG = "InstaSaveDownloader"
        const val UA =
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 " +
                "(KHTML, like Gecko) Chrome/122.0 Safari/537.36"
    }
}
