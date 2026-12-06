//
//  InstagramParser.swift
//  InstaSave
//
//  Прямой парсер публичных страниц Instagram (подход B).
//
//  Извлекает прямые ссылки на медиа из публично доступных endpoint-ов,
//  используя заголовки мобильного браузера. Cookies НЕ используются.
//
//  Порядок попыток: embed → основная страница (OG) → API-заглушка.
//  Если везде login-wall — возвращаем `.loginRequired`.
//
//  Полный порт логики из:
//    * ui-android/.../parser/InstagramParser.kt
//    * core/src/parser/instagram.rs
//
//  ВНИМАНИЕ: HTML-сущности в строковых литералах записаны через
//  Unicode-escape `\u{26}` (это символ `&`), чтобы их содержимое не было
//  случайно декодировано инструментами при редактировании файла.
//

import Foundation

/// Данные о найденном медиа.
struct MediaInfo {
    let shortcode: String
    let kind: String
    let videoUrl: String?
    let audioUrl: String?
    let thumbnailUrl: String?
    let width: Int?
    let height: Int?
    let isVideo: Bool
    let source: String
}

/// Результат разбора ссылки.
enum ParseResult {
    case success(MediaInfo)
    case loginRequired
    case failure(String)
}

/// Нормализованный результат разбора одной страницы.
private struct Parsed {
    var videoUrl: String?
    var audioUrl: String?
    var thumbnailUrl: String?
    var width: Int?
    var height: Int?
}

/// Прямой парсер публичных страниц Instagram (без авторизации и cookies).
final class InstagramParser {

    // MARK: - Константы

    /// Мобильный User-Agent (iPhone Safari) — так Instagram чаще отдаёт контент.
    static let mobileUserAgent =
        "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) " +
        "AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1"

    /// Публичный web app-id Instagram (используется мобильным вебом).
    static let igAppID = "936619743392459"

    private let session: URLSession
    private let shortcodeRegex: NSRegularExpression

    init(session: URLSession? = nil) {
        if let session = session {
            self.session = session
        } else {
            let config = URLSessionConfiguration.default
            config.timeoutIntervalForRequest = 30
            config.timeoutIntervalForResource = 60
            config.requestCachePolicy = .reloadIgnoringLocalCacheData
            self.session = URLSession(configuration: config)
        }

        // (?i)instagram\.com/(?:reels?|p|tv)/([A-Za-z0-9_-]{5,})
        self.shortcodeRegex = try! NSRegularExpression(
            pattern: "(?i)instagram\\.com/(?:reels?|p|tv)/([A-Za-z0-9_-]{5,})"
        )
    }

    // MARK: - Публичный API

    /// Разобрать ссылку и вернуть найденное медиа (или причину отказа).
    func parse(url: String) async -> ParseResult {
        guard let code = Self.shortcode(from: url, regex: shortcodeRegex) else {
            return .failure(
                "Не удалось распознать ссылку. Вставьте ссылку на Reels, пост или IGTV."
            )
        }

        let lower = url.lowercased()
        let kind: String
        if lower.contains("/reel/") || lower.contains("/reels/") {
            kind = "reel"
        } else if lower.contains("/tv/") {
            kind = "igtv"
        } else {
            kind = "post"
        }

        let endpoints: [(String, String)] = [
            ("https://www.instagram.com/\(kind)/\(code)/embed/captioned/", "embed"),
            ("https://www.instagram.com/\(kind)/\(code)/embed/", "embed"),
            ("https://www.instagram.com/\(kind)/\(code)/", "og"),
            ("https://www.instagram.com/\(kind)/\(code)/?__a=1&__d=dis", "api"),
        ]

        var sawLoginWall = false
        for (endpoint, source) in endpoints {
            guard let html = await fetch(endpoint) else { continue }
            if Self.looksLikeLoginWall(html) {
                sawLoginWall = true
                continue
            }
            let parsed = parseHtml(html)
            if parsed.videoUrl != nil || parsed.thumbnailUrl != nil {
                return .success(
                    MediaInfo(
                        shortcode: code,
                        kind: kind,
                        videoUrl: parsed.videoUrl,
                        audioUrl: parsed.audioUrl,
                        thumbnailUrl: parsed.thumbnailUrl,
                        width: parsed.width,
                        height: parsed.height,
                        isVideo: parsed.videoUrl != nil,
                        source: source
                    )
                )
            }
        }

        if sawLoginWall {
            return .loginRequired
        }
        return .failure(
            "Видео не найдено. Возможно, публикация удалена или содержит только фото."
        )
    }

    // MARK: - Сеть

    private func fetch(_ urlString: String) async -> String? {
        guard let url = URL(string: urlString) else { return nil }
        var request = URLRequest(url: url)
        request.setValue(Self.mobileUserAgent, forHTTPHeaderField: "User-Agent")
        request.setValue(
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            forHTTPHeaderField: "Accept"
        )
        request.setValue("en-US,en;q=0.9", forHTTPHeaderField: "Accept-Language")
        request.setValue("https://www.instagram.com/", forHTTPHeaderField: "Referer")
        request.setValue(Self.igAppID, forHTTPHeaderField: "X-IG-App-ID")

        do {
            let (data, response) = try await session.data(for: request)
            guard let http = response as? HTTPURLResponse,
                  (200..<300).contains(http.statusCode) else {
                return nil
            }
            return String(data: data, encoding: .utf8)
        } catch {
            return nil
        }
    }

    // MARK: - Разбор

    private func parseHtml(_ html: String) -> Parsed {
        let direct = parseFrom(html)
        if direct.videoUrl != nil { return direct }
        // embed-страница отдаёт JSON с экранированием (`\"video_url\":\"...\"`),
        // поэтому повторяем разбор на раскодированном HTML.
        let loose = parseFrom(
            html.replacingOccurrences(of: "\\\"", with: "\"")
                .replacingOccurrences(of: "\\/", with: "/")
        )
        return Parsed(
            videoUrl: loose.videoUrl ?? direct.videoUrl,
            audioUrl: direct.audioUrl ?? loose.audioUrl,
            thumbnailUrl: direct.thumbnailUrl ?? loose.thumbnailUrl,
            width: direct.width ?? loose.width,
            height: direct.height ?? loose.height
        )
    }

    private func parseFrom(_ html: String) -> Parsed {
        var parsed = Parsed()

        // OG-теги (в т.ч. secure-варианты, которые Instagram отдаёт чаще).
        parsed.videoUrl = ogMeta(html, "og:video")
            ?? ogMeta(html, "og:video:secure_url")
            ?? ogMeta(html, "og:video:url")
        parsed.thumbnailUrl = ogMeta(html, "og:image")
            ?? ogMeta(html, "og:image:secure_url")
        parsed.width = ogMeta(html, "og:video:width").flatMap { Int($0) }
        parsed.height = ogMeta(html, "og:video:height").flatMap { Int($0) }

        // Встроенный JSON: "video_url" / "playable_url" / "display_url".
        if parsed.videoUrl == nil { parsed.videoUrl = extractJsonString(html, "video_url") }
        if parsed.videoUrl == nil { parsed.videoUrl = extractJsonString(html, "playable_url") }
        if parsed.thumbnailUrl == nil { parsed.thumbnailUrl = extractJsonString(html, "display_url") }

        // Массив "video_versions":[{...,"url":"..."}].
        if parsed.videoUrl == nil, let v = firstVideoVersion(html) {
            parsed.videoUrl = v.0
            parsed.width = parsed.width ?? v.1
            parsed.height = parsed.height ?? v.2
        }

        // Карусель (sidecar): первое видео среди детей.
        if parsed.videoUrl == nil, let side = firstSidecarVideo(html) {
            parsed.videoUrl = side.0
            parsed.width = parsed.width ?? side.1
            parsed.height = parsed.height ?? side.2
        }

        parsed.videoUrl = normalizeUrl(parsed.videoUrl)
        parsed.thumbnailUrl = normalizeUrl(parsed.thumbnailUrl)
        return parsed
    }

    /// Полностью раскодировать URL из вложенного JSON: убирает `\/`,
    /// `\u0026`, `\u003D` (в т.ч. многократно) и HTML-сущность амперсанда.
    private func normalizeUrl(_ input: String?) -> String? {
        guard var v = input else { return nil }
        for _ in 0..<3 {
            v = v
                .replacingOccurrences(of: "\\/", with: "/")
                .replacingOccurrences(of: "\\u0026", with: "\u{26}")
                .replacingOccurrences(of: "\\u003D", with: "=")
                .replacingOccurrences(of: "\\u003d", with: "=")
        }
        return v.replacingOccurrences(of: "\u{26}amp;", with: "\u{26}")
    }

    private func ogMeta(_ html: String, _ prop: String) -> String? {
        let patterns = [
            "(?is)<meta[^>]+property=[\"']\(prop)[\"'][^>]+content=[\"']([^\"']+)[\"']",
            "(?is)<meta[^>]+content=[\"']([^\"']+)[\"'][^>]+property=[\"']\(prop)[\"']",
        ]
        let fullRange = NSRange(location: 0, length: html.utf16.count)
        for pattern in patterns {
            guard let re = try? NSRegularExpression(pattern: pattern),
                  let match = re.firstMatch(in: html, range: fullRange),
                  match.numberOfRanges > 1,
                  let range = Range(match.range(at: 1), in: html) else {
                continue
            }
            return htmlUnescape(String(html[range]))
        }
        return nil
    }

    private func extractJsonString(_ html: String, _ key: String) -> String? {
        let needle = "\"\(key)\":\""
        guard let startRange = html.range(of: needle) else { return nil }
        let rest = html[startRange.upperBound...]
        var end = rest.startIndex
        var prev: Character = " "
        while end < rest.endIndex {
            let c = rest[end]
            if c == "\"" && prev != "\\" { break }
            prev = c
            end = rest.index(after: end)
        }
        let raw = String(rest[rest.startIndex..<end])
        let value = jsonUnescape(raw)
        return value.isEmpty ? nil : value
    }

    /// Возвращает (url, width, height) первого элемента `video_versions`.
    private func firstVideoVersion(_ html: String) -> (String, Int?, Int?)? {
        let key = "\"video_versions\":"
        guard let r = html.range(of: key) else { return nil }
        let after = String(html[r.upperBound...])
        guard let arrayText = Self.extractJsonArray(after),
              let data = arrayText.data(using: .utf8),
              let arr = try? JSONSerialization.jsonObject(with: data) as? [[String: Any]],
              let first = arr.first,
              let url = first["url"] as? String, !url.isEmpty else {
            return nil
        }
        let w = first["width"] as? Int
        let h = first["height"] as? Int
        return (jsonUnescape(url), w, h)
    }

    /// Первое видео из карусели `edge_sidecar_to_children`.
    private func firstSidecarVideo(_ html: String) -> (String, Int?, Int?)? {
        let key = "\"edge_sidecar_to_children\":"
        guard let r = html.range(of: key) else { return nil }
        let tail = String(html[r.upperBound...])
        guard let objText = Self.extractJsonObject(tail),
              let data = objText.data(using: .utf8),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let edges = obj["edges"] as? [[String: Any]] else {
            return nil
        }
        for edge in edges {
            guard let node = edge["node"] as? [String: Any],
                  (node["is_video"] as? Bool) == true,
                  let url = node["video_url"] as? String, !url.isEmpty else {
                continue
            }
            let dims = node["dimensions"] as? [String: Any]
            let w = dims?["width"] as? Int
            let h = dims?["height"] as? Int
            return (jsonUnescape(url), w, h)
        }
        return nil
    }

    // MARK: - Извлечение сбалансированных JSON-фрагментов

    /// Извлечь сбалансированный JSON-массив, начиная с первого `[`.
    private static func extractJsonArray(_ s: String) -> String? {
        extractBalanced(s, open: "[", close: "]")
    }

    /// Извлечь сбалансированный JSON-объект, начиная с первого `{`.
    private static func extractJsonObject(_ s: String) -> String? {
        extractBalanced(s, open: "{", close: "}")
    }

    private static func extractBalanced(_ s: String, open: Character, close: Character) -> String? {
        let chars = Array(s)
        guard let start = chars.firstIndex(of: open) else { return nil }
        var depth = 0
        var inStr = false
        var escaped = false
        var i = start
        while i < chars.count {
            let c = chars[i]
            if inStr {
                if escaped {
                    escaped = false
                } else if c == "\\" {
                    escaped = true
                } else if c == "\"" {
                    inStr = false
                }
            } else {
                if c == "\"" {
                    inStr = true
                } else if c == open {
                    depth += 1
                } else if c == close {
                    depth -= 1
                    if depth == 0 {
                        return String(chars[start...i])
                    }
                }
            }
            i += 1
        }
        return nil
    }

    // MARK: - Unescape

    /// Раскодировать HTML-сущности (амперсанд записан как `\u{26}`).
    private func htmlUnescape(_ s: String) -> String {
        s.replacingOccurrences(of: "\u{26}amp;", with: "\u{26}")
            .replacingOccurrences(of: "\u{26}quot;", with: "\"")
            .replacingOccurrences(of: "\u{26}#039;", with: "'")
            .replacingOccurrences(of: "\u{26}apos;", with: "'")
            .replacingOccurrences(of: "\u{26}lt;", with: "<")
            .replacingOccurrences(of: "\u{26}gt;", with: ">")
    }

    private func jsonUnescape(_ s: String) -> String {
        var out = String()
        out.reserveCapacity(s.count)
        let chars = Array(s)
        var i = 0
        while i < chars.count {
            let c = chars[i]
            if c != "\\" {
                out.append(c)
                i += 1
                continue
            }
            if i + 1 >= chars.count { break }
            switch chars[i + 1] {
            case "u":
                if i + 5 < chars.count {
                    let hex = String(chars[(i + 2)...(i + 5)])
                    if let code = UInt16(hex, radix: 16) {
                        // Сурогатные пары.
                        if (0xD800...0xDBFF).contains(code), i + 11 < chars.count,
                           chars[i + 6] == "\\", chars[i + 7] == "u" {
                            let lowHex = String(chars[(i + 8)...(i + 11)])
                            if let low = UInt16(lowHex, radix: 16), (0xDC00...0xDFFF).contains(low) {
                                let combined = 0x10000
                                    + (UInt32(code - 0xD800) << 10)
                                    + UInt32(low - 0xDC00)
                                if let scalar = Unicode.Scalar(combined) {
                                    out.append(Character(scalar))
                                }
                                i += 12
                                continue
                            }
                        }
                        if let scalar = Unicode.Scalar(UInt32(code)) {
                            out.append(Character(scalar))
                        }
                        i += 6
                        continue
                    }
                }
                out.append("u")
                i += 2
            case "/": out.append("/"); i += 2
            case "\"": out.append("\""); i += 2
            case "\\": out.append("\\"); i += 2
            case "n": out.append("\n"); i += 2
            case "t": out.append("\t"); i += 2
            case "r": out.append("\r"); i += 2
            case "b": out.append("\u{08}"); i += 2
            case "f": out.append("\u{0C}"); i += 2
            default: out.append(chars[i + 1]); i += 2
            }
        }
        return out
    }

    // MARK: - Эвристика login-wall

    /// Страница является login-wall (требует вход).
    static func looksLikeLoginWall(_ html: String) -> Bool {
        let lower = html.lowercased()
        if lower.contains("/accounts/login") || lower.contains("\"require_login\":true") {
            return true
        }
        let hasMedia = lower.contains("video_url") || lower.contains("og:video")
        return !hasMedia && lower.contains("log in") && html.count < 60_000
    }

    // MARK: - Утилиты

    private static func shortcode(from url: String, regex: NSRegularExpression) -> String? {
        let range = NSRange(location: 0, length: url.utf16.count)
        guard let match = regex.firstMatch(in: url, range: range),
              match.numberOfRanges > 1,
              let r = Range(match.range(at: 1), in: url) else {
            return nil
        }
        return String(url[r])
    }
}
