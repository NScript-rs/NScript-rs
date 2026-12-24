// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI

/// The screens that are pushed over the library.
enum Route: Hashable {
    case saves(String)
    /// The id of a game also shows the settings of that game.
    case settings(String?)
    case about
    case help
}

struct PlayRequest {
    let id: String
    let resumes: Bool
}

/// The list of games and which screen is shown.
@MainActor
final class AppModel: ObservableObject {
    @Published var games: [Game] = []
    /// The first list has come, so copies may start.
    @Published var isReady = false
    @Published var playing: PlayModel?
    /// The game that starts after the help about touches.
    @Published var waitsForHelp: PlayRequest?
    @Published var path: [Route] = []
    @Published var showsAdd = false
    @Published var error: String?
    private var hasStarted = false

    func start() async {
        guard !hasStarted else { return }
        hasStarted = true
        Paths.prepare()
        let language = Bundle.main.preferredLocalizations.first ?? "en"
        try? await Engine.run(["call": "language", "code": language])
        // Before anything is copied, as this deletes unfinished copies.
        try? await Engine.run(["call": "tidy", "folders": Paths.folders])
        await reload()
        isReady = true
        openFromArguments()
    }

    func reload() async {
        guard hasStarted else { return }
        do {
            games = try await Engine.value(["call": "library", "folders": Paths.folders])
        } catch {
            self.error = error.localizedDescription
        }
    }

    func game(_ id: String) -> Game? {
        games.first { $0.id == id }
    }

    func play(_ id: String, resumes: Bool) {
        let request = PlayRequest(id: id, resumes: resumes)
        if UserDefaults.standard.bool(forKey: SettingsKey.sawTouchHelp) {
            begin(request)
        } else {
            waitsForHelp = request
        }
    }

    func helpWasRead() {
        UserDefaults.standard.set(true, forKey: SettingsKey.sawTouchHelp)
        if let request = waitsForHelp {
            waitsForHelp = nil
            begin(request)
        }
    }

    func remove(_ id: String) async {
        do {
            try await Engine.run(["call": "removeGame", "folders": Paths.folders, "id": id])
            UserDefaults.standard.removeObject(forKey: SettingsKey.encoding(id))
        } catch {
            self.error = error.localizedDescription
        }
        await reload()
    }

    private func begin(_ request: PlayRequest) {
        playing = PlayModel(id: request.id, resumes: request.resumes) { [weak self] in
            self?.playing = nil
            Task { await self?.reload() }
        }
    }

    /// `-open <id>` and `-screen <name>` let tests and screenshots go to a screen at once.
    private func openFromArguments() {
        let defaults = UserDefaults.standard
        if let id = defaults.string(forKey: "open"), let game = game(id) {
            begin(PlayRequest(id: id, resumes: game.continuedAt != nil))
            return
        }
        switch defaults.string(forKey: "screen") {
        case "settings": path = [.settings(nil)]
        case "about": path = [.about]
        case "add": showsAdd = true
        case "saves":
            if let first = games.first {
                path = [.saves(first.id)]
            }
        default: break
        }
    }
}
