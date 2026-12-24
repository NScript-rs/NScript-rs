// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI

/// A game in the grid.
struct GameTile: View {
    @EnvironmentObject private var app: AppModel
    let game: Game
    let remove: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Button(action: open) {
                GamePicture(game: game, path: game.cover)
                    .clipShape(RoundedRectangle(cornerRadius: 10))
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text(game.name))
            HStack(alignment: .top, spacing: 0) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(game.name).font(.subheadline.weight(.bold))
                    detail
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                MoreButton(game: game, remove: remove)
            }
        }
        .contextMenu { GameActions(game: game, remove: remove) }
    }

    @ViewBuilder private var detail: some View {
        if let error = game.error {
            Text(error).font(.footnote).foregroundStyle(Theme.danger)
        } else {
            Text(playedText(game.continuedAt)).font(.footnote).foregroundStyle(Theme.sub)
        }
    }

    private func open() {
        if let error = game.error {
            app.error = error
        } else {
            app.play(game.id, resumes: game.continuedAt != nil)
        }
    }
}

/// What one can do with a game.
struct GameActions: View {
    @EnvironmentObject private var app: AppModel
    let game: Game
    let remove: () -> Void

    var body: some View {
        if game.error == nil {
            if game.continuedAt != nil {
                Button {
                    app.play(game.id, resumes: true)
                } label: {
                    Label("Continue", systemImage: "play")
                }
            }
            Button {
                app.play(game.id, resumes: false)
            } label: {
                Label("Start from the beginning", systemImage: "arrow.counterclockwise")
            }
            Button {
                app.path.append(.saves(game.id))
            } label: {
                Label("Saves", systemImage: "square.and.arrow.down")
            }
        }
        Button {
            app.path.append(.settings(game.id))
        } label: {
            Label("Settings of this game", systemImage: "slider.horizontal.3")
        }
        Button(role: .destructive, action: remove) {
            Label("Remove", systemImage: "trash")
        }
    }
}

struct MoreButton: View {
    let game: Game
    let remove: () -> Void

    var body: some View {
        Menu {
            GameActions(game: game, remove: remove)
        } label: {
            Image(systemName: "ellipsis")
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .accessibilityLabel(Text("More for \(game.name)"))
    }
}
