//
//  FileDownloader.swift
//  InstaSave
//
//  Потоковый загрузчик прямого видео (progressive MP4 из парсера, подход B).
//  Сообщает прогресс 0…100 через замыкание и умеет отменять загрузку.
//

import Foundation

/// Ошибки загрузки.
enum DownloadError: LocalizedError {
    case badURL
    case http(Int)
    case empty
    /// Произвольное понятное пользователю сообщение.
    case message(String)

    var errorDescription: String? {
        switch self {
        case .badURL: return "Некорректная ссылка на видео."
        case .http(let code): return "Сервер вернул HTTP \(code)."
        case .empty: return "Пустой ответ от сервера."
        case .message(let text): return text
        }
    }
}

/// Потоковый загрузчик файла с прогрессом.
final class FileDownloader: NSObject {

    /// User-Agent настольного браузера — используется при скачивании медиа.
    static let userAgent =
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 " +
        "(KHTML, like Gecko) Chrome/122.0 Safari/537.36"

    /// Одна долгоживущая сессия с делегатом для отслеживания прогресса.
    private lazy var session: URLSession = {
        let config = URLSessionConfiguration.default
        config.timeoutIntervalForRequest = 60
        config.timeoutIntervalForResource = 600
        return URLSession(configuration: config, delegate: self, delegateQueue: nil)
    }()

    private var progressHandler: ((Double) -> Void)?
    private var continuation: CheckedContinuation<URL, Error>?
    private var destination: URL?
    private var lastPercent = -1
    private var currentTask: URLSessionDownloadTask?

    /// Скачать `url` в файл `dest`, сообщая прогресс 0…100 через `onProgress`.
    @discardableResult
    func download(
        url: String,
        dest: URL,
        onProgress: @escaping (Double) -> Void
    ) async throws -> URL {
        guard let u = URL(string: url) else { throw DownloadError.badURL }

        var request = URLRequest(url: u)
        request.setValue(Self.userAgent, forHTTPHeaderField: "User-Agent")
        request.setValue("https://www.instagram.com/", forHTTPHeaderField: "Referer")
        request.setValue("*/*", forHTTPHeaderField: "Accept")

        try? FileManager.default.createDirectory(
            at: dest.deletingLastPathComponent(),
            withIntermediateDirectories: true
        )

        self.destination = dest
        self.progressHandler = onProgress
        self.lastPercent = -1

        return try await withCheckedThrowingContinuation { cont in
            self.continuation = cont
            let task = self.session.downloadTask(with: request)
            self.currentTask = task
            task.resume()
        }
    }

    /// Отменить активную загрузку.
    func cancel() {
        currentTask?.cancel()
    }

    private func finish(_ result: Result<URL, Error>) {
        guard let cont = continuation else { return }
        continuation = nil
        currentTask = nil
        progressHandler = nil
        cont.resume(with: result)
    }
}

// MARK: - URLSessionDownloadDelegate

extension FileDownloader: URLSessionDownloadDelegate {

    func urlSession(
        _ session: URLSession,
        downloadTask: URLSessionDownloadTask,
        didWriteData bytesWritten: Int64,
        totalBytesWritten: Int64,
        totalBytesExpectedToWrite: Int64
    ) {
        guard totalBytesExpectedToWrite > 0 else { return }
        let percent = Int(totalBytesWritten * 100 / totalBytesExpectedToWrite)
        if percent != lastPercent {
            lastPercent = percent
            progressHandler?(Double(percent))
        }
    }

    func urlSession(
        _ session: URLSession,
        downloadTask: URLSessionDownloadTask,
        didFinishDownloadingTo location: URL
    ) {
        guard let dest = destination else { return }
        do {
            if FileManager.default.fileExists(atPath: dest.path) {
                try FileManager.default.removeItem(at: dest)
            }
            try FileManager.default.moveItem(at: location, to: dest)
        } catch {
            finish(.failure(error))
        }
    }

    func urlSession(
        _ session: URLSession,
        task: URLSessionTask,
        didCompleteWithError error: Error?
    ) {
        if let error = error {
            finish(.failure(error))
            return
        }
        if let http = task.response as? HTTPURLResponse,
           !(200..<300).contains(http.statusCode) {
            finish(.failure(DownloadError.http(http.statusCode)))
            return
        }
        guard let dest = destination else {
            finish(.failure(DownloadError.empty))
            return
        }
        progressHandler?(100)
        finish(.success(dest))
    }
}
