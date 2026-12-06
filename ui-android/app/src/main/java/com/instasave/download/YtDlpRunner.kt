package com.instasave.download

import android.content.Context
import com.yausername.youtubedl_android.YoutubeDL
import com.yausername.youtubedl_android.YoutubeDLRequest
import java.io.File

/**
 * Обёртка yt-dlp (подход A) **без cookies**.
 *
 * Принципиально: не добавляем `--cookies` и `--cookies-from-browser`,
 * используем `--ignore-config`, чтобы конфиг не подхватил cookies.
 */
class YtDlpRunner(private val context: Context) {

    class LoginRequiredException : Exception(
        "Этот контент требует входа. Приложение работает без авторизации и не может скачать данный материал."
    )

    class DownloadException(message: String) : Exception(message)

    /**
     * Скачать видео в [outDir]. Возвращает путь к итоговому файлу.
     * [onProgress] вызывается с прогрессом 0..100 и ETA (сек).
     */
    fun download(
        url: String,
        outDir: String,
        onProgress: (Float, Long) -> Unit,
    ): String {
        File(outDir).mkdirs()

        val request = YoutubeDLRequest(url)
        // Флаги, исключающие cookies и лишний шум.
        request.addOption("--ignore-config")
        request.addOption("--no-warnings")
        request.addOption("--no-playlist")
        request.addOption("--no-cache-dir")
        request.addOption("--no-part")
        request.addOption("--merge-output-format", "mp4")
        request.addOption("-f", "bv*+ba/b[ext=mp4]/b")
        request.addOption("-o", "$outDir/%(id)s.%(ext)s")
        request.addOption("--print", "after_move:filepath")

        val response = try {
            YoutubeDL.getInstance().execute(request, null) { progress, etaInSeconds, _ ->
                onProgress(progress, etaInSeconds)
            }
        } catch (e: Exception) {
            throw mapError(e.message ?: e.toString())
        }

        // Ищем путь к файлу в выводе yt-dlp.
        val path = response.out
            .lineSequence()
            .map { it.trim() }
            .lastOrNull { it.endsWith(".mp4") && File(it).exists() }
            ?: findNewestMp4(outDir)
            ?: throw DownloadException("yt-dlp завершился, но файл не найден")

        return path
    }

    private fun findNewestMp4(dir: String): String? =
        File(dir).listFiles { f -> f.extension == "mp4" }
            ?.maxByOrNull { it.lastModified() }
            ?.absolutePath

    private fun mapError(message: String): Exception {
        val lower = message.lowercase()
        return when {
            lower.contains("login required") ||
                lower.contains("cookies") ||
                lower.contains("requested content is not available") ||
                lower.contains("not available") -> LoginRequiredException()
            lower.contains("rate-limit") || lower.contains("429") ->
                DownloadException("Instagram временно ограничил запросы. Подождите и повторите.")
            else -> DownloadException(message)
        }
    }
}
