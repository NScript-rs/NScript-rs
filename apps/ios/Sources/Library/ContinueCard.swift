// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI

/// The game played last, with its last picture.
struct ContinueCard: View {
    @EnvironmentObject private var app: AppModel
    let game: Game
    let remove: () -> Void

    var body: some View {
        VStack(spacing: 0) {
            Button {
                app.play(game.id, resumes: true)
            } label: {
                GamePicture(game: game, path: game.lastPicture ?? game.cover)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text("Continue \(game.name)"))
            bottom
        }
        .background(Theme.color(0x10162C))
        .clipShape(RoundedRectangle(cornerRadius: 16))
        .contextMenu { GameActions(game: game, remove: remove) }
    }

    private var bottom: some View {
        HStack(spacing: 8) {
            VStack(alignment: .leading, spacing: 2) {
                Text(game.name).font(.headline)
                Text(stoppedText(game.continuedAt ?? 0))
                    .font(.subheadline)
                    .foregroundStyle(Theme.color(0xC4CBE0))
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Button {
                app.play(game.id, resumes: true)
            } label: {
                Label("Continue", systemImage: "play")
                    .font(.subheadline.weight(.bold))
                    .foregroundStyle(Theme.color(0x14201C))
                    .padding(.horizontal, 16)
                    .frame(minHeight: 44)
                    .background(Color.white, in: Capsule())
            }
            .buttonStyle(.plain)
            MoreButton(game: game, remove: remove)
                .tint(Color.white)
        }
        .foregroundStyle(Color.white)
        .padding(.leading, 16)
        .padding(.trailing, 8)
        .padding(.vertical, 12)
    }
}
