// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI

/// What was found in the game that just came.
struct CheckView: View {
    let game: Game
    let play: () -> Void
    let later: () -> Void

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                VStack(alignment: .leading, spacing: 4) {
                    Text(game.name).font(.title.weight(.heavy))
                    if let error = game.error {
                        Text(error).foregroundStyle(Theme.danger)
                    } else {
                        Text("This game can be played.").foregroundStyle(Theme.sub)
                        CheckList(game: game).padding(.top, 14)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(20)
            }
            buttons
        }
    }

    private var buttons: some View {
        VStack(spacing: 8) {
            if game.error == nil {
                Button(action: play) {
                    Label("Play", systemImage: "play")
                }
                .buttonStyle(PrimaryButtonStyle())
            }
            Button(action: later) {
                Text("Later").frame(maxWidth: .infinity, minHeight: 44)
            }
        }
        .padding(.horizontal, 20)
        .padding(.bottom, 12)
    }
}

private struct CheckList: View {
    let game: Game

    var body: some View {
        VStack(spacing: 0) {
            CheckRow(title: "Script", value: game.encoding ?? "")
            CheckRow(title: "Picture", value: "\(game.width ?? 0) × \(game.height ?? 0)")
            CheckRow(title: "Archives", value: "\(game.archives ?? 0)")
            CheckRow(title: "Size", value: sizeText(game.bytes ?? 0))
            if game.saves > 0 {
                CheckRow(
                    title: "Saves in the folder", value: "\(game.saves)",
                    note: "They are kept, and you can load them.")
            }
            font
        }
        .padding(.vertical, 4)
        .background(Theme.card, in: RoundedRectangle(cornerRadius: 16))
    }

    @ViewBuilder private var font: some View {
        if game.hasFont == true {
            CheckRow(title: "Font", value: String(localized: "Included"))
        } else {
            CheckRow(
                title: "Font", value: String(localized: "Not included"),
                note: "The app uses its own font.", isWarning: true)
        }
    }
}

private struct CheckRow: View {
    let title: LocalizedStringKey
    let value: String
    var note: LocalizedStringKey? = nil
    var isWarning = false

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 14) {
            Image(systemName: isWarning ? "exclamationmark.triangle" : "checkmark")
                .foregroundStyle(isWarning ? Theme.warning : Theme.accent)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 4) {
                HStack(alignment: .firstTextBaseline) {
                    Text(title).foregroundStyle(Theme.sub)
                    Spacer()
                    Text(value).fontWeight(.bold).multilineTextAlignment(.trailing)
                }
                if let note {
                    Text(note).font(.subheadline)
                }
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 12)
        .accessibilityElement(children: .combine)
    }
}
