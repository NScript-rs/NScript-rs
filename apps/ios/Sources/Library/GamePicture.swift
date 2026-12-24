// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI
import UIKit

/// A picture of a game in 4:3, or a coloured tile with its title if there is none yet.
struct GamePicture: View {
    let game: Game
    let path: String?

    var body: some View {
        Color.clear
            .aspectRatio(4 / 3, contentMode: .fit)
            .overlay {
                if let path {
                    FileImage(path: path, stamp: game.continuedAt ?? 0)
                } else {
                    titleTile
                }
            }
            .clipped()
            .contentShape(Rectangle())
    }

    private var titleTile: some View {
        ZStack {
            tileColor
            Text(game.name)
                .font(.headline)
                .foregroundStyle(Color.white)
                .multilineTextAlignment(.center)
                .padding(8)
        }
    }

    /// The same colour for the same game every time.
    private var tileColor: Color {
        let colors = [0x1F4A3A, 0x1B2350, 0x6A1F33, 0x35546A, 0x5A3D6B, 0x6B4A1F]
        let sum = game.id.unicodeScalars.reduce(0) { ($0 + Int($1.value)) % 997 }
        return Theme.color(colors[sum % colors.count])
    }
}

/// An image file. The stamp changes when the file was written again.
struct FileImage: View {
    let path: String
    let stamp: Int64
    @State private var image: UIImage?

    var body: some View {
        ZStack {
            Color.black
            if let image {
                Image(uiImage: image).renderingMode(.original).resizable().scaledToFill()
            }
        }
        .task(id: "\(stamp) \(path)") {
            let path = self.path
            image = try? await inBackground { UIImage(contentsOfFile: path) }
        }
    }
}
