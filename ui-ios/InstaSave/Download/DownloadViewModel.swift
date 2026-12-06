//
//  DownloadViewModel.swift
//  InstaSave
//
//  Логика экрана загрузки. Оркестрирует подход B (прямой парсинг публичной
//  страницы) и сохранение результата в системную галерею.
//
//  На iOS подход A (yt-dlp) недоступен: песочница запрещает запуск внешних
//  бинарников/Python-рантайма, поэтому используется только нативный парсер.
//

import Foundation
import SwiftUI

/// Состояние экрана.
@MainActor
final class DownloadViewModel: ObservableObject {

    @Published var url: String = ""
    @Published var busy: Bool = false
    @Published var progress: Double = 0
    @Published var status: String = "Готов к работе"
    @Published var error: String?

    private let parser = InstagramParser()
    private let downloader = FileDownloader()

    var canInteract: Bool { !busy }

    func onUrlChange(_ value: String) {
        url = value
        error = nil
    }

    /// Проверить ссылку без скачивания.
    func check() async {
        let trimmed = url.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            error = "Вставьте ссылку на публикацию Instagram."
            return
        }

        busy = true
        error = nil
        status = "Проверяем доступность…"

        switch await parser.parse(url: trimmed) {
        case .success(let info):
            if info.isVideo {
                let dims: String
                if let w = info.width, let h = info.height {
                    dims = "\(w)x\(h)"
                } else {
                    dims = "размер неизвестен"
                }
                status = "Найдено видео (\(info.source)): \(dims)"
            } else {
                status = "Найдено фото (\(info.source))"
                error = "В этой публикации нет видео — только изображение. " +
                    "Скачивание видео невозможно."
            }
        case .loginRequired:
            status = "Требуется вход"
            error = loginRequiredMessage
        case .failure(let message):
            status = "Ошибка"
            error = message
        }

        busy = false
    }

    /// Скачать публичное видео и сохранить в галерею.
    func download() async {
        let trimmed = url.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            error = "Вставьте ссылку на публикацию Instagram."
            return
        }
        guard !busy else { return }

        busy = true
        error = nil
        progress = 0
        status = "Загрузка…"

        do {
            let saved = try await doDownload(url: trimmed)
            progress = 100
            status = "Готово: \(saved)"
        } catch let e as PhotoSaveError {
            status = "Ошибка сохранения"
            error = e.errorDescription
        } catch let e as DownloadError {
            status = "Ошибка"
            error = e.errorDescription
        } catch let e as LoginRequiredError {
            status = "Требуется вход"
            error = e.errorDescription
        } catch {
            status = "Ошибка"
            self.error = error.localizedDescription
        }

        busy = false
    }

    // MARK: - Внутренняя логика

    private func doDownload(url: String) async throws -> String {
        let result = await parser.parse(url: url)

        let info: MediaInfo
        switch result {
        case .success(let value):
            info = value
        case .loginRequired:
            throw LoginRequiredError()
        case .failure(let message):
            throw DownloadError.message(message)
        }

        guard let videoUrl = info.videoUrl else {
            throw DownloadError.message(
                "В этой публикации нет видео (только фото). Скачивание видео невозможно."
            )
        }

        let workDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("instasave", isDirectory: true)
        try? FileManager.default.createDirectory(at: workDir, withIntermediateDirectories: true)
        let dest = workDir.appendingPathComponent("\(info.shortcode).mp4")

        try await downloader.download(url: videoUrl, dest: dest) { [weak self] p in
            Task { @MainActor in self?.progress = p }
        }

        try await PhotoLibrarySaver.saveVideo(at: dest)
        return "Сохранено в галерею (\(info.shortcode))"
    }

    private var loginRequiredMessage: String {
        "Этот контент требует входа. Приложение работает без авторизации и " +
            "не может скачать данный материал."
    }
}

/// Ошибка «требуется вход».
struct LoginRequiredError: LocalizedError {
    var errorDescription: String? {
        "Этот контент требует входа. Приложение работает без авторизации и " +
            "не может скачать данный материал."
    }
}
