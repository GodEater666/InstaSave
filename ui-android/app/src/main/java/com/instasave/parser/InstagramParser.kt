package com.instasave.parser

import android.util.Log
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONArray
import org.json.JSONObject
import java.net.Proxy
import java.util.concurrent.TimeUnit

/**
 * Прямой парсер публичных страниц Instagram (подход B).
 *
 * Извлекает прямые ссылки на медиа из публично доступных endpoint-ов,
 * используя заголовки мобильного браузера. Cookies НЕ используются.
 *
 * Порядок попыток: embed → основная страница (OG).
 * Если везде login-wall — возвращаем [ParseResult.LoginRequired].
 */
class InstagramParser(
    proxy: Proxy? = null,
) {
    private val client: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(30, TimeUnit.SECONDS)
        .apply { if (proxy != null) proxy(proxy) }
        .build()

    private val shortcodeRegex =
        Regex("""(?i)instagram\.com/(?:reels?|p|tv)/([A-Za-z0-9_-]{5,})""")

    /** Данные о найденном медиа. */
    data class MediaInfo(
        val shortcode: String,
        val kind: String,
        val videoUrl: String?,
        val audioUrl: String?,
        val thumbnailUrl: String?,
        val width: Int?,
        val height: Int?,
        val isVideo: Boolean,
        val source: String,
    )

    sealed class ParseResult {
        data class Success(val info: MediaInfo) : ParseResult()
        data object LoginRequired : ParseResult()
        data class Failure(val message: String) : ParseResult()
    }

    fun parse(url: String): ParseResult {
        val match = shortcodeRegex.find(url)
            ?: return ParseResult.Failure(
                "Не удалось распознать ссылку. Вставьте ссылку на Reels, пост или IGTV."
            )
        val code = match.groupValues[1]
        val lower = url.lowercase()
        val kind = when {
            lower.contains("/reel/") || lower.contains("/reels/") -> "reel"
            lower.contains("/tv/") -> "igtv"
            else -> "post"
        }

        val endpoints = listOf(
            "https://www.instagram.com/$kind/$code/embed/captioned/" to "embed",
            "https://www.instagram.com/$kind/$code/embed/" to "embed",
            "https://www.instagram.com/$kind/$code/" to "og",
            "https://www.instagram.com/$kind/$code/?__a=1&__d=dis" to "api",
        )

        var sawLoginWall = false
        for ((endpoint, source) in endpoints) {
            val html = fetch(endpoint) ?: continue
            if (looksLikeLoginWall(html)) {
                sawLoginWall = true
                Log.d(TAG, "[$source] login-wall, длина=${html.length}")
                continue
            }
            val parsed = parseHtml(html)
            Log.d(
                TAG,
                "[$source] длина=${html.length} videoUrl=${parsed.videoUrl != null} " +
                    "thumb=${parsed.thumbnailUrl != null}",
            )
            if (parsed.videoUrl != null || parsed.thumbnailUrl != null) {
                return ParseResult.Success(
                    MediaInfo(
                        shortcode = code,
                        kind = kind,
                        videoUrl = parsed.videoUrl,
                        audioUrl = parsed.audioUrl,
                        thumbnailUrl = parsed.thumbnailUrl,
                        width = parsed.width,
                        height = parsed.height,
                        isVideo = parsed.videoUrl != null,
                        source = source,
                    )
                )
            }
        }

        return if (sawLoginWall) ParseResult.LoginRequired
        else ParseResult.Failure(
            "Видео не найдено. Возможно, публикация удалена или содержит только фото."
        )
    }

    // ---------- Сеть ----------

    private fun fetch(url: String): String? = runCatching {
        val request = Request.Builder()
            .url(url)
            .header("User-Agent", MOBILE_UA)
            .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
            .header("Accept-Language", "en-US,en;q=0.9")
            .header("Referer", "https://www.instagram.com/")
            .header("X-IG-App-ID", IG_APP_ID)
            .build()
        client.newCall(request).execute().use { resp ->
            if (!resp.isSuccessful) {
                Log.d(TAG, "GET $url -> HTTP ${resp.code}")
                return@use null
            }
            val body = resp.body?.string()
            Log.d(
                TAG,
                "GET $url -> HTTP ${resp.code}, ${body?.length ?: 0} байт, " +
                    "video_url=${body?.contains("video_url")} " +
                    "og:video=${body?.contains("og:video")} " +
                    "login=${body?.contains("/accounts/login")}",
            )
            body
        }
    }.getOrNull()

    // ---------- Разбор ----------

    data class Parsed(
        val videoUrl: String? = null,
        val audioUrl: String? = null,
        val thumbnailUrl: String? = null,
        val width: Int? = null,
        val height: Int? = null,
    )

    private fun parseHtml(html: String): Parsed {
        val direct = parseFrom(html)
        if (direct.videoUrl != null) return direct
        // embed-страница отдаёт JSON с экранированием (`\"video_url\":\"...\"`),
        // поэтому повторяем разбор на раскодированном HTML.
        val loose = parseFrom(html.replace("\\\"", "\"").replace("\\/", "/"))
        return Parsed(
            videoUrl = loose.videoUrl ?: direct.videoUrl,
            thumbnailUrl = direct.thumbnailUrl ?: loose.thumbnailUrl,
            width = direct.width ?: loose.width,
            height = direct.height ?: loose.height,
        )
    }

    private fun parseFrom(html: String): Parsed {
        // OG-теги (в т.ч. secure-варианты, которые Instagram отдаёт чаще).
        var videoUrl = ogMeta(html, "og:video")
            ?: ogMeta(html, "og:video:secure_url")
            ?: ogMeta(html, "og:video:url")
        var thumb = ogMeta(html, "og:image")
            ?: ogMeta(html, "og:image:secure_url")
        var width = ogMeta(html, "og:video:width")?.toIntOrNull()
        var height = ogMeta(html, "og:video:height")?.toIntOrNull()

        // Встроенный JSON: "video_url" / "playable_url" / "display_url".
        if (videoUrl == null) videoUrl = extractJsonString(html, "video_url")
        if (videoUrl == null) videoUrl = extractJsonString(html, "playable_url")
        if (thumb == null) thumb = extractJsonString(html, "display_url")

        // Массив "video_versions":[{...,"url":"..."}].
        if (videoUrl == null) {
            val v = firstVideoVersion(html)
            if (v != null) {
                videoUrl = v.first
                width = width ?: v.second
                height = height ?: v.third
            }
        }

        // Карусель (sidecar): первое видео среди детей.
        if (videoUrl == null) {
            val side = firstSidecarVideo(html)
            if (side != null) {
                videoUrl = side.first
                width = width ?: side.second
                height = height ?: side.third
            }
        }

        return Parsed(
            videoUrl = normalizeUrl(videoUrl),
            thumbnailUrl = normalizeUrl(thumb),
            width = width,
            height = height,
        )
    }

    /**
     * Полностью раскодировать URL, извлечённый из вложенного JSON:
     * убирает `\/`, `\u0026`, `\u003D` (в т.ч. многократно) и `&`.
     */
    private fun normalizeUrl(input: String?): String? {
        var v = input ?: return null
        for (i in 0 until 3) {
            v = v
                .replace("\\/", "/")
                .replace("\\u0026", "&")
                .replace("\\u003D", "=")
                .replace("\\u003d", "=")
        }
        return v.replace("&" + "amp;", "&")
    }

    private fun ogMeta(html: String, prop: String): String? {
        val patterns = listOf(
            Regex("""(?is)<meta[^>]+property=["']$prop["'][^>]+content=["']([^"']+)["']"""),
            Regex("""(?is)<meta[^>]+content=["']([^"']+)["'][^>]+property=["']$prop["']"""),
        )
        for (p in patterns) {
            val m = p.find(html) ?: continue
            return htmlUnescape(m.groupValues[1])
        }
        return null
    }

    private fun extractJsonString(html: String, key: String): String? {
        val needle = "\"$key\":\""
        val start = html.indexOf(needle)
        if (start < 0) return null
        val from = start + needle.length
        var end = from
        while (end < html.length) {
            if (html[end] == '"' && html[end - 1] != '\\') break
            end++
        }
        val raw = html.substring(from, end)
        return jsonUnescape(raw).ifEmpty { null }
    }

    /** Возвращает (url, width, height) первого элемента `video_versions`. */
    private fun firstVideoVersion(html: String): Triple<String, Int?, Int?>? {
        val key = "\"video_versions\":"
        val kpos = html.indexOf(key)
        if (kpos < 0) return null
        val arrayText = extractJsonArray(html.substring(kpos + key.length)) ?: return null
        val arr = runCatching { JSONArray(arrayText) }.getOrNull() ?: return null
        if (arr.length() == 0) return null
        val obj = arr.optJSONObject(0) ?: return null
        val url = obj.optString("url").takeIf { it.isNotEmpty() } ?: return null
        val w = if (obj.has("width")) obj.optInt("width") else null
        val h = if (obj.has("height")) obj.optInt("height") else null
        return Triple(jsonUnescape(url), w, h)
    }

    private fun extractJsonArray(s: String): String? {
        val start = s.indexOf('[')
        if (start < 0) return null
        var depth = 0
        var inStr = false
        var escaped = false
        for (i in start until s.length) {
            val c = s[i]
            if (inStr) {
                when {
                    escaped -> escaped = false
                    c == '\\' -> escaped = true
                    c == '"' -> inStr = false
                }
            } else {
                when (c) {
                    '"' -> inStr = true
                    '[' -> depth++
                    ']' -> {
                        depth--
                        if (depth == 0) return s.substring(start, i + 1)
                    }
                }
            }
        }
        return null
    }

    /** Первое видео из карусели `edge_sidecar_to_children`. */
    private fun firstSidecarVideo(html: String): Triple<String, Int?, Int?>? {
        val key = "\"edge_sidecar_to_children\":"
        val kpos = html.indexOf(key)
        if (kpos < 0) return null
        val tail = html.substring(kpos + key.length)
        val objStart = tail.indexOf('{')
        if (objStart < 0) return null
        val objText = extractJsonObject(tail.substring(objStart)) ?: return null
        val obj = runCatching { JSONObject(objText) }.getOrNull() ?: return null
        val edges = obj.optJSONArray("edges") ?: return null
        for (i in 0 until edges.length()) {
            val node = edges.optJSONObject(i)?.optJSONObject("node") ?: continue
            if (!node.optBoolean("is_video", false)) continue
            val url = node.optString("video_url").takeIf { it.isNotEmpty() } ?: continue
            val dims = node.optJSONObject("dimensions")
            val w = if (dims != null && dims.has("width")) dims.optInt("width") else null
            val h = if (dims != null && dims.has("height")) dims.optInt("height") else null
            return Triple(jsonUnescape(url), w, h)
        }
        return null
    }

    /** Извлечь сбалансированный JSON-объект, начиная с первого `{`. */
    private fun extractJsonObject(s: String): String? {
        val start = s.indexOf('{')
        if (start < 0) return null
        var depth = 0
        var inStr = false
        var escaped = false
        for (i in start until s.length) {
            val c = s[i]
            if (inStr) {
                when {
                    escaped -> escaped = false
                    c == '\\' -> escaped = true
                    c == '"' -> inStr = false
                }
            } else {
                when (c) {
                    '"' -> inStr = true
                    '{' -> depth++
                    '}' -> {
                        depth--
                        if (depth == 0) return s.substring(start, i + 1)
                    }
                }
            }
        }
        return null
    }

    private fun htmlUnescape(s: String): String = s
        .replace("&" + "amp;", "&")
        .replace("&" + "quot;", "\"")
        .replace("&#039;", "'")
        .replace("&" + "lt;", "<")
        .replace("&" + "gt;", ">")

    private fun jsonUnescape(s: String): String {
        val sb = StringBuilder(s.length)
        var i = 0
        while (i < s.length) {
            val c = s[i]
            if (c != '\\') {
                sb.append(c); i++; continue
            }
            if (i + 1 >= s.length) break
            when (s[i + 1]) {
                'u' -> {
                    if (i + 5 < s.length) {
                        val hex = s.substring(i + 2, i + 6)
                        val code = hex.toIntOrNull(16)
                        if (code != null) {
                            // Сурогатные пары.
                            if (code in 0xD800..0xDBFF && i + 11 < s.length &&
                                s[i + 6] == '\\' && s[i + 7] == 'u'
                            ) {
                                val lowHex = s.substring(i + 8, i + 12)
                                val low = lowHex.toIntOrNull(16)
                                if (low != null && low in 0xDC00..0xDFFF) {
                                    val combined = 0x10000 + ((code - 0xD800) shl 10) + (low - 0xDC00)
                                    sb.appendCodePoint(combined)
                                    i += 12
                                    continue
                                }
                            }
                            sb.append(code.toChar())
                            i += 6
                            continue
                        }
                    }
                    sb.append('u'); i += 2
                }
                '/' -> { sb.append('/'); i += 2 }
                '"' -> { sb.append('"'); i += 2 }
                '\\' -> { sb.append('\\'); i += 2 }
                'n' -> { sb.append('\n'); i += 2 }
                't' -> { sb.append('\t'); i += 2 }
                'r' -> { sb.append('\r'); i += 2 }
                'b' -> { sb.append('\b'); i += 2 }
                'f' -> { sb.append('\u000C'); i += 2 }
                else -> { sb.append(s[i + 1]); i += 2 }
            }
        }
        return sb.toString()
    }

    fun looksLikeLoginWall(html: String): Boolean {
        val lower = html.lowercase()
        if (lower.contains("/accounts/login") || lower.contains("\"require_login\":true")) {
            return true
        }
        val hasMedia = lower.contains("video_url") || lower.contains("og:video")
        return !hasMedia && lower.contains("log in") && html.length < 60_000
    }

    companion object {
        private const val TAG = "InstaSaveParser"

        const val MOBILE_UA =
            "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) " +
                "AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1"

        /** Публичный web app-id Instagram (используется мобильным вебом). */
        const val IG_APP_ID = "936619743392459"
    }
}
