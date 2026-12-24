// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI

@main
struct NScriptApp: App {
    @StateObject private var app = AppModel()

    var body: some Scene {
        WindowGroup {
            RootView()
                .environmentObject(app)
                .tint(Theme.accent)
        }
    }
}

/// Either a game, the help before the first game, or the library.
struct RootView: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.scenePhase) private var scenePhase

    var body: some View {
        content
            // The play screen is black, so it needs the light status bar of the dark look.
            .preferredColorScheme(app.playing == nil ? nil : ColorScheme.dark)
            .task { await app.start() }
            .onChange(of: scenePhase) { _, phase in
                app.playing?.scene(phase)
                if phase == .active {
                    Task { await app.reload() }
                }
            }
    }

    @ViewBuilder private var content: some View {
        if let playing = app.playing {
            PlayScreen(model: playing)
        } else if app.waitsForHelp != nil {
            TouchHelp(button: "Start playing") { app.helpWasRead() }
        } else {
            LibraryRoot()
        }
    }
}
