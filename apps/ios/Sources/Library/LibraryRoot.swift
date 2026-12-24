// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI

/// The library with the screens that are pushed over it and the sheet that adds games.
struct LibraryRoot: View {
    @EnvironmentObject private var app: AppModel
    /// A game to play when the sheet is gone.
    @State private var playAfterSheet: String?

    var body: some View {
        NavigationStack(path: $app.path) {
            LibraryScreen()
                // Also the word on the back button of the next screen.
                .navigationTitle(Text("Games"))
                .toolbar(.hidden, for: .navigationBar)
                .navigationDestination(for: Route.self) { route in
                    RouteView(route: route)
                }
        }
        .sheet(isPresented: $app.showsAdd, onDismiss: sheetClosed) {
            AddSheet(play: { id in
                playAfterSheet = id
                app.showsAdd = false
            })
        }
        .alert("Something went wrong", isPresented: showsError) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(app.error ?? "")
        }
    }

    private var showsError: Binding<Bool> {
        Binding(get: { app.error != nil }, set: { if !$0 { app.error = nil } })
    }

    private func sheetClosed() {
        Task { await app.reload() }
        if let id = playAfterSheet {
            playAfterSheet = nil
            app.play(id, resumes: false)
        }
    }
}

private struct RouteView: View {
    let route: Route

    var body: some View {
        switch route {
        case .saves(let id):
            SavesScreen(id: id)
        case .settings(let id):
            SettingsScreen(id: id)
        case .about:
            AboutScreen()
        case .help:
            TouchHelp(button: nil, action: {})
        }
    }
}
