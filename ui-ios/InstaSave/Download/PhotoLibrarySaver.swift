//
//  PhotoLibrarySaver.swift
//  InstaSave
//
//  Сохранение готового видеофайла в системную галерею (Photos / Фото).
//  На iOS нет прямого доступа к файловой системе, поэтому результат
//  добавляется в медиатеку через Photos framework.
//

import Foundation
import Photos

/// Ошибки сохранения в галерею.
enum PhotoSaveError: LocalizedError {
    case denied
    case failed(String)

    var errorDescription: String? {
        switch self {
        case .denied:
            return "Нет доступа к галерее. Разрешите добавление фото в " +
                "Настройки → InstaSave → Фото."
        case .failed(let message):
            return "Не удалось сохранить видео в галерею: \(message)"
        }
    }
}

/// Сохранение видео в системную галерею.
enum PhotoLibrarySaver {

    /// Запросить разрешение на добавление в галерею и сохранить файл.
    static func saveVideo(at fileURL: URL) async throws {
        let status = await requestAddOnlyAuthorization()
        guard status == .authorized || status == .limited else {
            throw PhotoSaveError.denied
        }

        do {
            try await PHPhotoLibrary.shared().performChanges {
                let request = PHAssetCreationRequest.forAsset()
                let options = PHAssetResourceCreationOptions()
                options.shouldMoveFile = false
                request.addResource(with: .video, fileURL: fileURL, options: options)
            }
        } catch {
            throw PhotoSaveError.failed(error.localizedDescription)
        }
    }

    private static func requestAddOnlyAuthorization() async -> PHAuthorizationStatus {
        await withCheckedContinuation { continuation in
            PHPhotoLibrary.requestAuthorization(for: .addOnly) { status in
                continuation.resume(returning: status)
            }
        }
    }
}
