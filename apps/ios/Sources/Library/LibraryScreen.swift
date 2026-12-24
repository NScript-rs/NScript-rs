// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI

/// All games, the one played last as a big card on top.
struct LibraryScreen: View {
    @EnvironmentObject private var app: AppModel
    @State private var removing: Game?

    private let columns = [GridItem(.adaptive(minimum: 150, maximum: 260), spacing: 14, alignment: .top)]

    /// The list comes with the game played last first.
    private var recent: Game? {
        guard let first = app.games.first, first.continuedAt != nil, first.error == nil else {
            return nil
        }
        return first
    }

    private var others: [Game] {
        recent == nil ? app.games : Array(app.games.dropFirst())
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                LibraryHeader()
                if app.games.isEmpty {
                    if app.isReady {
                        EmptyLibrary()
                    }
                } else {
                    cards
                }
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 40)
        }
        .background(Theme.background.ignoresSafeArea())
        .foregroundStyle(Theme.ink)
        .confirmationDialog(
            "Remove this game?", isPresented: asksRemove, titleVisibility: .visible,
            presenting: removing
        ) { game in
            Button("Remove", role: .destructive) {
                Task { await app.remove(game.id) }
            }
        } message: { game in
            Text("\(game.name) and its saves will be deleted.")
        }
    }

    @ViewBuilder private var cards: some View {
        if let recent {
            ContinueCard(game: recent, remove: { removing = recent })
                .frame(maxWidth: 480)
                .frame(maxWidth: .infinity)
                .padding(.bottom, 12)
        }
        LazyVGrid(columns: columns, alignment: .leading, spacing: 20) {
            ForEach(others) { game in
                GameTile(game: game, remove: { removing = game })
            }
        }
    }

    private var asksRemove: Binding<Bool> {
        Binding(get: { removing != nil }, set: { if !$0 { removing = nil } })
    }
}

private struct LibraryHeader: View {
    @EnvironmentObject private var app: AppModel

    var body: some View {
        HStack {
            Text("Games")
                .font(.largeTitle.weight(.heavy))
                .accessibilityAddTraits(.isHeader)
            Spacer()
            Button {
                app.path.append(.settings(nil))
            } label: {
                Image(systemName: "gearshape").font(.title2).frame(width: 44, height: 44)
            }
            .accessibilityLabel(Text("Settings"))
            Button {
                app.showsAdd = true
            } label: {
                Image(systemName: "plus").font(.title2.weight(.semibold)).frame(width: 44, height: 44)
            }
            .accessibilityLabel(Text("Add a game"))
            .disabled(!app.isReady)
        }
        .padding(.top, 8)
    }
}

private struct EmptyLibrary: View {
    @EnvironmentObject private var app: AppModel

    var body: some View {
        VStack(spacing: 20) {
            Text("NScript plays NScripter and ONScripter visual novels that you bring.")
                .multilineTextAlignment(.center)
                .foregroundStyle(Theme.sub)
            Button {
                app.showsAdd = true
            } label: {
                Label("Add a game", systemImage: "plus")
            }
            .buttonStyle(PrimaryButtonStyle())
        }
        .frame(maxWidth: 420)
        .frame(maxWidth: .infinity)
        .padding(.top, 80)
    }
}
