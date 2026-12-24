// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI

/// The buttons of the play screen.
enum PlayControl: String, Identifiable {
    case games
    case automatic
    case skip
    case older
    case menu
    case hide

    var id: String { rawValue }

    var title: LocalizedStringKey {
        switch self {
        case .games: return "Games"
        case .automatic: return "Auto"
        case .skip: return "Skip"
        case .older: return "Older text"
        case .menu: return "Game menu"
        case .hide: return "Hide text"
        }
    }

    var symbol: String {
        switch self {
        case .games: return "square.grid.2x2"
        case .automatic: return "play.circle"
        case .skip: return "forward.end"
        case .older: return "text.alignleft"
        case .menu: return "list.bullet.rectangle"
        case .hide: return "eye.slash"
        }
    }
}

struct ControlButton: View {
    let control: PlayControl
    @ObservedObject var model: PlayModel
    let older: () -> Void

    private var isOn: Bool {
        switch control {
        case .automatic: return model.state?.isAutomatic ?? false
        case .skip: return model.state?.isSkipping ?? false
        default: return false
        }
    }

    var body: some View {
        Button(action: press) {
            VStack(spacing: 4) {
                Image(systemName: control.symbol).font(.title3)
                Text(control.title)
                    .font(.caption)
                    .lineLimit(1)
                    .minimumScaleFactor(0.6)
            }
            .frame(maxWidth: 76, minHeight: 56, maxHeight: 62)
            .foregroundStyle(isOn ? Theme.color(0x00382B) : Theme.color(0xE6ECE9))
            .background(isOn ? Theme.color(0x86DCC1) : Color.clear, in: RoundedRectangle(cornerRadius: 12))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(control.title))
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }

    private func press() {
        switch control {
        case .games: Task { await model.leave() }
        case .automatic: model.toggleAutomatic()
        case .skip: model.toggleSkip()
        case .older: older()
        case .menu: model.menu()
        case .hide: model.hideText()
        }
    }
}

/// Upright: the text under the picture and five buttons at the bottom.
struct UprightParts: View {
    @ObservedObject var model: PlayModel
    let layout: PlayLayout
    /// The height of the home indicator.
    let bottom: CGFloat
    let showsText: Bool
    let older: () -> Void

    private let controls: [PlayControl] = [.games, .automatic, .skip, .older, .menu]

    var body: some View {
        VStack(spacing: 0) {
            Spacer(minLength: 0)
            if showsText {
                TextPanel(model: model)
                    .frame(height: layout.text.height)
            }
            Rectangle().fill(Theme.color(0x26302C)).frame(height: 1)
            HStack(spacing: 4) {
                ForEach(controls) { control in
                    ControlButton(control: control, model: model, older: older)
                        .frame(maxWidth: .infinity)
                }
            }
            .padding(.horizontal, 8)
            .frame(height: PlayLayout.barHeight - 1)
            .dynamicTypeSize(...DynamicTypeSize.xxLarge)
        }
        .padding(.bottom, bottom)
    }
}

/// The present page. A tap on it goes on.
private struct TextPanel: View {
    @ObservedObject var model: PlayModel
    @AppStorage(SettingsKey.textSize) private var textSize = 20.0
    /// Follows the text size that the player chose in the system.
    @ScaledMetric(relativeTo: .body) private var systemScale: CGFloat = 1

    var body: some View {
        GeometryReader { space in
            ScrollView {
                Text(model.state?.page ?? "")
                    .font(.system(size: CGFloat(textSize) * systemScale))
                    .lineSpacing(6)
                    .foregroundStyle(Color.white)
                    .padding(.horizontal, 22)
                    .padding(.vertical, 14)
                    .frame(maxWidth: .infinity, minHeight: space.size.height, alignment: .bottomLeading)
                    .contentShape(Rectangle())
                    .onTapGesture { model.next() }
                    .accessibilityAddTraits(.isButton)
                    .accessibilityHint(Text("Next text."))
            }
            .defaultScrollAnchor(.bottom)
        }
    }
}

/// Sideways: the buttons in the black bars, or behind a small handle if the bars are narrow.
struct WideControls: View {
    @ObservedObject var model: PlayModel
    let layout: PlayLayout
    let buttons: ButtonsSide
    /// The camera is on the right, so Games and Game menu go there.
    let twoAreRight: Bool
    let older: () -> Void
    @State private var isOpen = false

    private let two: [PlayControl] = [.games, .menu]
    private let four: [PlayControl] = [.automatic, .skip, .older, .hide]
    private let all: [PlayControl] = [.games, .automatic, .skip, .older, .hide, .menu]

    private var left: [PlayControl] {
        switch buttons {
        case .both: return twoAreRight ? four : two
        case .left: return all
        case .right: return []
        }
    }

    private var right: [PlayControl] {
        switch buttons {
        case .both: return twoAreRight ? two : four
        case .left: return []
        case .right: return all
        }
    }

    var body: some View {
        Group {
            if layout.side >= PlayLayout.minimumSide {
                HStack(spacing: 0) {
                    column(left).frame(width: layout.side)
                    Spacer(minLength: 0).allowsHitTesting(false)
                    column(right).frame(width: layout.side)
                }
            } else {
                overlay
            }
        }
        .dynamicTypeSize(...DynamicTypeSize.xLarge)
    }

    private func column(_ controls: [PlayControl]) -> some View {
        VStack(spacing: 0) {
            ForEach(controls) { control in
                if control != controls.first {
                    Spacer(minLength: 0)
                }
                ControlButton(control: control, model: model, older: older)
            }
        }
        .padding(.vertical, controls.count > 4 ? 6 : 16)
    }

    private var overlay: some View {
        VStack(alignment: .trailing, spacing: 8) {
            Button {
                isOpen.toggle()
            } label: {
                Image(systemName: isOpen ? "xmark" : "ellipsis")
                    .foregroundStyle(Color.white)
                    .frame(width: 44, height: 44)
                    .background(Color.black.opacity(0.55), in: Circle())
            }
            .accessibilityLabel(Text(isOpen ? "Close controls" : "Show controls"))
            if isOpen {
                ScrollView {
                    VStack(spacing: 2) {
                        ForEach(all) { control in
                            ControlButton(control: control, model: model, older: older)
                        }
                    }
                    .padding(4)
                }
                .frame(width: 84)
                .background(Color.black.opacity(0.65), in: RoundedRectangle(cornerRadius: 14))
            }
        }
        .padding(12)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: buttons == .left ? .topLeading : .topTrailing)
    }
}
