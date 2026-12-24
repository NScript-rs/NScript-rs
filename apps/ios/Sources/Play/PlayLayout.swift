// SPDX-License-Identifier: GPL-2.0-or-later

import Foundation

/// Where the parts of the play screen are, in points of the whole screen.
struct PlayLayout {
    /// The height of the row of buttons when the phone is upright.
    static let barHeight: CGFloat = 76
    /// The narrowest black bar that holds a button.
    static let minimumSide: CGFloat = 68

    let isWide: Bool
    let picture: CGRect
    /// Upright: the place for the text, between the picture and the buttons.
    let text: CGRect
    /// Sideways: the width of each black bar.
    let side: CGFloat

    /// `aspect` is the width of the game by its height.
    init(size: CGSize, top: CGFloat, bottom: CGFloat, aspect: CGFloat, showsText: Bool) {
        isWide = size.width > size.height
        if isWide {
            var height = size.height
            var width = (height * aspect).rounded()
            if width > size.width {
                width = size.width
                height = (width / aspect).rounded()
            }
            side = ((size.width - width) / 2).rounded(.down)
            picture = CGRect(
                x: side, y: ((size.height - height) / 2).rounded(.down),
                width: width, height: height)
            text = .zero
        } else {
            let room = max(size.height - top - bottom - PlayLayout.barHeight, 1)
            // Some text must stay visible under a tall picture.
            let most = showsText ? room * 0.75 : room
            var width = size.width
            var height = (width / aspect).rounded()
            if height > most {
                height = most.rounded()
                width = (height * aspect).rounded()
            }
            let y = showsText ? top : (top + (room - height) / 2).rounded()
            picture = CGRect(
                x: ((size.width - width) / 2).rounded(), y: y, width: width, height: height)
            text = showsText
                ? CGRect(x: 0, y: picture.maxY, width: size.width, height: max(room - height, 0))
                : .zero
            side = 0
        }
    }
}
