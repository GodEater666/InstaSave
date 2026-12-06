//
//  ContentView.swift
//  InstaSave
//
//  Главный экран. Аналог InstaSaveScreen.kt (Jetpack Compose) на SwiftUI.
//

import SwiftUI

@MainActor
struct ContentView: View {
    @StateObject private var viewModel = DownloadViewModel()
    @FocusState private var urlFieldFocused: Bool

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    header
                    urlField
                    actionButtons
                    progressSection
                    if let error = viewModel.error {
                        errorText(error)
                    }
                    legalNote
                }
                .padding(20)
            }
            .navigationTitle("InstaSave")
            .toolbar {
                ToolbarItemGroup(placement: .keyboard) {
                    Spacer()
                    Button("Готово") { urlFieldFocused = false }
                }
            }
        }
    }

    // MARK: - Секции

    private var header: some View {
        Text(
            "Скачивание публичных видео Instagram без водяных знаков. " +
                "Работает без авторизации и без cookies."
        )
        .font(.footnote)
        .foregroundStyle(.secondary)
    }

    private var urlField: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Ссылка на Reels / пост / IGTV")
                .font(.caption)
                .foregroundStyle(.secondary)
            TextField(
                "https://www.instagram.com/reel/…",
                text: Binding(
                    get: { viewModel.url },
                    set: { viewModel.onUrlChange($0) }
                )
            )
            .textInputAutocapitalization(.never)
            .autocorrectionDisabled(true)
            .keyboardType(.URL)
            .focused($urlFieldFocused)
            .submitLabel(.done)
            .padding(12)
            .background(Color(uiColor: .secondarySystemBackground))
            .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
        }
    }

    private var actionButtons: some View {
        HStack(spacing: 12) {
            Button {
                urlFieldFocused = false
                Task { await viewModel.check() }
            } label: {
                Label("Проверить", systemImage: "magnifyingglass")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.bordered)
            .disabled(!viewModel.canInteract)

            Button {
                urlFieldFocused = false
                Task { await viewModel.download() }
            } label: {
                Label("Загрузить", systemImage: "arrow.down.circle")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.borderedProminent)
            .disabled(!viewModel.canInteract)
        }
    }

    private var progressSection: some View {
        VStack(alignment: .leading, spacing: 8) {
            ProgressView(value: min(max(viewModel.progress / 100, 0), 1))
                .progressViewStyle(.linear)

            HStack(spacing: 8) {
                if viewModel.busy {
                    ProgressView().controlSize(.small)
                }
                Text(viewModel.status)
                    .font(.footnote)
                    .foregroundStyle(.secondary)
            }
        }
    }

    private func errorText(_ message: String) -> some View {
        Text(message)
            .font(.footnote)
            .foregroundStyle(.red)
    }

    private var legalNote: some View {
        Text(
            "Приложение работает только с публично доступным контентом и " +
                "не обходит ограничения доступа."
        )
        .font(.caption2)
        .foregroundStyle(.tertiary)
        .padding(.top, 8)
    }
}

#Preview {
    ContentView()
}
