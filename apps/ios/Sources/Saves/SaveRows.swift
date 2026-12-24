// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI
import UIKit

/// The place where "Continue" goes on.
struct LastPlaceRow: View {
    let game: Game
    let at: Int64

    var body: some View {
        HStack(spacing: 14) {
            if let path = game.lastPicture {
                FileImage(path: path, stamp: at)
                    .frame(width: 92, height: 69)
                    .clipShape(RoundedRectangle(cornerRadius: 6))
                    .accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: 4) {
                Text("Last place").fontWeight(.bold)
                Text(momentText(at)).font(.subheadline).foregroundStyle(Theme.sub)
            }
        }
    }
}

struct SlotRow: View {
    let slot: Slot
    let delete: () -> Void

    var body: some View {
        HStack {
            VStack(alignment: .leading, spacing: 4) {
                Text("Slot \(slot.number)").fontWeight(.bold)
                if let savedAt = slot.savedAt {
                    Text(momentText(savedAt)).font(.subheadline).foregroundStyle(Theme.sub)
                }
            }
            Spacer()
            Menu {
                Button(role: .destructive, action: delete) {
                    Label("Delete", systemImage: "trash")
                }
            } label: {
                Image(systemName: "ellipsis")
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel(Text("More for slot \(slot.number)"))
        }
    }
}

/// The share sheet of the system.
struct ShareSheet: UIViewControllerRepresentable {
    let url: URL

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: [url], applicationActivities: nil)
    }

    func updateUIViewController(_ controller: UIActivityViewController, context: Context) {}
}
