package com.instasave.ui

import android.app.Application
import android.net.Uri
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.instasave.download.FileDownloader
import com.instasave.download.YtDlpRunner
import com.instasave.parser.InstagramParser
import com.instasave.storage.MediaStoreSaver
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

/**
 * ViewModel экрана загрузки. Оркестрирует подходы A (yt-dlp) и B (парсер).
 */
class DownloadViewModel(app: Application) : AndroidViewModel(app) {

    data class UiState(
        val url: String = "",
        val folderTreeUri: Uri? = null,
        val folderLabel: String = "Галерея → Movies/InstaSave",
        val busy: Boolean = false,
        val progress: Float = 0f,
        val status: String = "Готов к работе",
        val error: String? = null,
    )

    private val _state = MutableStateFlow(UiState())
    val state: StateFlow<UiState> = _state.asStateFlow()

    fun onUrlChange(value: String) = _state.update { it.copy(url = value, error = null) }

    fun onFolderPicked(uri: Uri?) = _state.update {
        it.copy(
            folderTreeUri = uri,
            folderLabel = uri?.lastPathSegment ?: "Галерея → Movies/InstaSave",
        )
    }

    /** Проверить ссылку без скачивания. */
    fun check() {
        val url = _state.value.url.trim()
        if (url.isEmpty()) {
            _state.update { it.copy(error = "Вставьте ссылку на публикацию Instagram.") }
            return
        }
        _state.update { it.copy(busy = true, error = null, status = "Проверяем доступность…") }
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) { InstagramParser().parse(url) }
            when (result) {
                is InstagramParser.ParseResult.Success -> _state.update {
                    val info = result.info
                    if (info.isVideo) {
                        val dims = if (info.width != null && info.height != null) {
                            "${info.width}x${info.height}"
                        } else {
                            "размер неизвестен"
                        }
                        it.copy(busy = false, status = "Найдено видео (${info.source}): $dims")
                    } else {
                        it.copy(
                            busy = false,
                            status = "Найдено фото (${info.source})",
                            error = "В этой публикации нет видео — только изображение. " +
                                "Скачивание видео невозможно.",
                        )
                    }
                }
                InstagramParser.ParseResult.LoginRequired -> _state.update {
                    it.copy(
                        busy = false,
                        status = "Требуется вход",
                        error = YtDlpRunner.LoginRequiredException().message,
                    )
                }
                is InstagramParser.ParseResult.Failure -> _state.update {
                    it.copy(busy = false, status = "Ошибка", error = result.message)
                }
            }
        }
    }

    /** Скачать публичное видео. */
    fun download() {
        val snapshot = _state.value
        val url = snapshot.url.trim()
        if (url.isEmpty()) {
            _state.update { it.copy(error = "Вставьте ссылку на публикацию Instagram.") }
            return
        }
        if (snapshot.busy) return

        _state.update { it.copy(busy = true, error = null, progress = 0f, status = "Загрузка…") }
        viewModelScope.launch {
            try {
                val saved = withContext(Dispatchers.IO) { doDownload(url, snapshot.folderTreeUri) }
                _state.update {
                    it.copy(busy = false, progress = 100f, status = "Готово: $saved")
                }
            } catch (e: YtDlpRunner.LoginRequiredException) {
                _state.update { it.copy(busy = false, status = "Требуется вход", error = e.message) }
            } catch (e: Exception) {
                _state.update {
                    it.copy(busy = false, status = "Ошибка", error = e.message ?: "Неизвестная ошибка")
                }
            }
        }
    }

    private fun doDownload(url: String, treeUri: Uri?): String {
        val ctx = getApplication<Application>()
        val workDir = File(ctx.cacheDir, "instasave").apply { mkdirs() }

        val localFile: File = try {
            // Подход A: yt-dlp без cookies (лучшее качество).
            val path = YtDlpRunner(ctx).download(url, workDir.absolutePath) { p, _ ->
                _state.update { it.copy(progress = p) }
            }
            File(path)
        } catch (e: Exception) {
            // Подход B: при ЛЮБОЙ ошибке yt-dlp пробуем прямой парсинг страницы.
            // (Раньше fallback работал только на LoginRequired, из-за чего прочие
            // ошибки yt-dlp — например «Unable to extract» — обрывали загрузку.)
            parseAndDownload(url, workDir)
        }

        // Сохранение в выбранную папку или в галерею.
        val uri = if (treeUri != null) {
            MediaStoreSaver.saveToTree(ctx, treeUri, localFile, localFile.name)
        } else {
            MediaStoreSaver.saveToMediaStore(ctx, localFile, localFile.name)
        }
        return uri?.toString() ?: localFile.name
    }

    private fun parseAndDownload(url: String, workDir: File): File {
        return when (val result = InstagramParser().parse(url)) {
            is InstagramParser.ParseResult.Success -> {
                val videoUrl = result.info.videoUrl
                    ?: throw YtDlpRunner.DownloadException(
                        "В этой публикации нет видео (только фото). Скачивание видео невозможно."
                    )
                val dest = File(workDir, "${result.info.shortcode}.mp4")
                FileDownloader().download(videoUrl, dest) { p ->
                    _state.update { it.copy(progress = p) }
                }
                dest
            }
            InstagramParser.ParseResult.LoginRequired ->
                throw YtDlpRunner.LoginRequiredException()
            is InstagramParser.ParseResult.Failure ->
                throw YtDlpRunner.DownloadException(result.message)
        }
    }
}
