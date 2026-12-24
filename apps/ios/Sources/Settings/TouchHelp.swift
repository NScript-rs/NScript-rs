// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI

/// How to play by touch. Shown once before the first game, and from the settings.
struct TouchHelp: View {
    /// Without it there is no button at the bottom.
    let button: LocalizedStringKey?
    let action: () -> Void

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    Text("How to play by touch")
                        .font(.title.weight(.heavy))
                        .accessibilityAddTraits(.isHeader)
                    rows.padding(.top, 16)
                }
                .frame(maxWidth: 520, alignment: .leading)
                .frame(maxWidth: .infinity)
                .padding(24)
            }
            if let button {
                Button(action: action) {
                    Label(button, systemImage: "play")
                }
                .buttonStyle(PrimaryButtonStyle())
                .frame(maxWidth: 520)
                .padding(24)
            }
        }
        .background(Theme.background.ignoresSafeArea())
        .foregroundStyle(Theme.ink)
    }

    private var rows: some View {
        VStack(alignment: .leading, spacing: 0) {
            TouchRow(symbol: "circle.circle", title: "Tap", detail: "Next text.")
            TouchRow(
                symbol: "target", title: "Hold",
                detail: "Skips until you lift your finger.")
            TouchRow(
                symbol: "hand.tap", title: "Tap with two fingers",
                detail: "Opens the menu of the game, like a right click.")
            TouchRow(symbol: "arrow.down", title: "Swipe down", detail: "Shows older text.")
            TouchRow(
                symbol: "rectangle.grid.1x2", title: "Slide to a choice",
                detail: "The choice under your finger lights up. Lift to choose it. A tap just beside a small button also counts.")
        }
    }
}

private struct TouchRow: View {
    let symbol: String
    let title: LocalizedStringKey
    let detail: LocalizedStringKey

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 18) {
                Image(systemName: symbol)
                    .font(.largeTitle)
                    .foregroundStyle(Theme.accent)
                    .frame(width: 60)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.headline)
                    Text(detail).font(.subheadline).foregroundStyle(Theme.sub)
                }
                Spacer(minLength: 0)
            }
            .padding(.vertical, 16)
            Divider()
        }
        .accessibilityElement(children: .combine)
    }
}
