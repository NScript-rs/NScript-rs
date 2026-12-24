// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI

/// The address to open on a computer, and what comes from it.
struct ReceiverView: View {
    let state: ReceiverState?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text("Open this address in the browser of a computer in the same Wi-Fi.")
                    .foregroundStyle(Theme.sub)
                if let state {
                    ReceiverAddress(address: state.address)
                    ReceiverStatus(state: state)
                } else {
                    ProgressView().frame(maxWidth: .infinity)
                }
                Text("Keep this screen open until the game has arrived.")
                    .font(.footnote)
                    .foregroundStyle(Theme.sub)
            }
            .padding(20)
        }
    }
}

private struct ReceiverAddress: View {
    let address: String?

    var body: some View {
        Group {
            if let address {
                Text(address)
                    .font(.title2.weight(.bold).monospaced())
                    .textSelection(.enabled)
            } else {
                Text("There is no network. Connect to Wi-Fi.")
                    .foregroundStyle(Theme.warning)
            }
        }
        .frame(maxWidth: .infinity)
        .padding(16)
        .background(Theme.card, in: RoundedRectangle(cornerRadius: 16))
    }
}

private struct ReceiverStatus: View {
    let state: ReceiverState

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if state.isReceiving {
                Text(state.file.isEmpty ? String(localized: "Receiving") : state.file)
                    .font(.subheadline)
                    .lineLimit(2)
                ProgressBar(done: state.done, total: state.total)
            } else {
                Text(state.isConnected ? "The computer is connected." : "Waiting for the computer.")
            }
            if let error = state.error {
                Text(error).foregroundStyle(Theme.danger)
            }
            ForEach(state.games, id: \.self) { game in
                Label(game, systemImage: "checkmark")
            }
        }
    }
}
