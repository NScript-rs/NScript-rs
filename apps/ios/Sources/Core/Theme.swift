// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI
import UIKit

/// The colours of the design, which follow the light or dark look of the system.
enum Theme {
    static let background = pair(0xEBEFED, 0x0F1512)
    static let card = pair(0xFFFFFF, 0x1B2420)
    static let ink = pair(0x14201C, 0xE3ECE7)
    static let sub = pair(0x52615B, 0xA5B3AC)
    static let accent = pair(0x0B6651, 0x86DCC1)
    static let onAccent = pair(0xFFFFFF, 0x00382B)
    static let danger = pair(0xA3271B, 0xFFB4A9)
    static let warning = pair(0x9A5B00, 0xF0BE6A)

    static func color(_ hex: Int) -> Color {
        Color(uiColor: uiColor(hex))
    }

    private static func pair(_ light: Int, _ dark: Int) -> Color {
        let lightColor = uiColor(light)
        let darkColor = uiColor(dark)
        return Color(uiColor: UIColor { traits in
            traits.userInterfaceStyle == .dark ? darkColor : lightColor
        })
    }

    private static func uiColor(_ hex: Int) -> UIColor {
        UIColor(
            red: CGFloat((hex >> 16) & 0xFF) / 255,
            green: CGFloat((hex >> 8) & 0xFF) / 255,
            blue: CGFloat(hex & 0xFF) / 255,
            alpha: 1)
    }
}

/// The large button at the bottom of a screen.
struct PrimaryButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.headline)
            .foregroundStyle(Theme.onAccent)
            .frame(maxWidth: .infinity, minHeight: 52)
            .background(Theme.accent, in: RoundedRectangle(cornerRadius: 14))
            .opacity(configuration.isPressed ? 0.7 : 1)
    }
}
