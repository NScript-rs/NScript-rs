// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI
import UniformTypeIdentifiers

/// What the file picker is open for.
private enum Picking {
    case folder
    case archive

    var types: [UTType] {
        switch self {
        case .folder:
            return [UTType.folder]
        case .archive:
            let sevenZip = UTType(filenameExtension: "7z") ?? UTType.data
            let rar = UTType(filenameExtension: "rar") ?? UTType.data
            return [UTType.zip, sevenZip, rar]
        }
    }
}

/// The sheet that adds a game.
struct AddSheet: View {
    let play: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(\.scenePhase) private var scenePhase
    @StateObject private var model = AddModel()
    @State private var picking = Picking.folder
    @State private var showsPicker = false
    @State private var wasInBackground = false

    var body: some View {
        VStack(spacing: 0) {
            header
            content
        }
        .background(Theme.background.ignoresSafeArea())
        .foregroundStyle(Theme.ink)
        .presentationDetents([.medium, .large])
        .interactiveDismissDisabled(model.isBusy)
        .fileImporter(isPresented: $showsPicker, allowedContentTypes: picking.types) { result in
            picked(result)
        }
        .onChange(of: scenePhase) { _, phase in
            if phase == .background {
                wasInBackground = true
            } else if phase == .active && wasInBackground {
                wasInBackground = false
                // The system can close the port while the app is away.
                if model.isReceiving {
                    model.startReceiver()
                }
            }
        }
        .onDisappear { model.cancel() }
    }

    private var header: some View {
        HStack {
            Text("Add a game")
                .font(.title2.weight(.heavy))
                .accessibilityAddTraits(.isHeader)
            Spacer()
            Button {
                model.cancel()
                dismiss()
            } label: {
                Image(systemName: "xmark").font(.title3).frame(width: 44, height: 44)
            }
            .accessibilityLabel(Text("Close"))
        }
        .foregroundStyle(Theme.ink)
        .padding(.leading, 24)
        .padding(.trailing, 12)
        .padding(.top, 12)
    }

    @ViewBuilder private var content: some View {
        switch model.step {
        case .choose:
            AddChoices(
                folder: { pick(.folder) },
                archive: { pick(.archive) },
                computer: { model.startReceiver() })
        case .working(let title):
            AddProgress(model: model, title: title)
        case .receiving:
            ReceiverView(state: model.receiver)
        case .check(let game):
            CheckView(game: game, play: { play(game.id) }, later: { dismiss() })
        case .failed(let message):
            AddFailed(message: message, back: { model.cancel() })
        }
    }

    private func pick(_ kind: Picking) {
        picking = kind
        showsPicker = true
    }

    private func picked(_ result: Result<URL, Error>) {
        switch result {
        case .success(let url):
            switch picking {
            case .folder: model.copyFolder(url)
            case .archive: model.openArchive(url)
            }
        case .failure(let error):
            model.step = .failed(error.localizedDescription)
        }
    }
}
