// SPDX-License-Identifier: GPL-2.0-or-later

import AVFoundation
import SwiftUI
import UIKit

/// The sheets over a game.
enum PlaySheet: String, Identifiable {
    case pages
    case log

    var id: String { rawValue }
}

/// The game, its text and its buttons. Always black.
struct PlayScreen: View {
    @ObservedObject var model: PlayModel
    @AppStorage(SettingsKey.showsText) private var showsText = true
    @AppStorage(SettingsKey.side) private var side = ButtonsSide.both.rawValue
    @State private var sheet: PlaySheet?
    @State private var cutoutIsRight = false
    @State private var isWide = false

    var body: some View {
        GeometryReader { safe in
            GeometryReader { full in
                content(size: full.size, insets: safe.safeAreaInsets)
            }
            .ignoresSafeArea()
        }
        .background(Color.black.ignoresSafeArea())
        .statusBarHidden(isWide)
        .persistentSystemOverlays(isWide ? .hidden : .automatic)
        .defersSystemGestures(on: isWide ? Edge.Set.all : Edge.Set())
        .sheet(item: $sheet) { which in
            LinesSheet(model: model, which: which)
        }
        .task { await model.start() }
        .onAppear { readOrientation() }
        .onReceive(rotations) { _ in
            // The interface turns a moment after the device.
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) { readOrientation() }
        }
        .onReceive(interruptions) { note in
            interrupted(note)
        }
    }

    private func content(size: CGSize, insets: EdgeInsets) -> some View {
        let width = model.state?.width ?? 0
        let height = model.state?.height ?? 0
        let aspect: CGFloat = width > 0 && height > 0 ? CGFloat(width) / CGFloat(height) : 4 / 3
        let layout = PlayLayout(
            size: size, top: insets.top, bottom: insets.bottom, aspect: aspect,
            showsText: showsText)
        let hasCutout = insets.leading > 20 || insets.trailing > 20
        return ZStack(alignment: .topLeading) {
            picture
                .frame(width: layout.picture.width, height: layout.picture.height)
                .position(x: layout.picture.midX, y: layout.picture.midY)
            if layout.isWide {
                WideControls(
                    model: model, layout: layout,
                    buttons: ButtonsSide(rawValue: side) ?? .both,
                    twoAreRight: hasCutout && cutoutIsRight,
                    older: { sheet = .pages })
            } else {
                UprightParts(
                    model: model, layout: layout, bottom: insets.bottom, showsText: showsText,
                    older: { sheet = .pages })
            }
            PlayNotices(model: model, showLog: { sheet = .log })
                .frame(width: layout.picture.width, height: layout.picture.height)
                .position(x: layout.picture.midX, y: layout.picture.midY)
        }
        .frame(width: size.width, height: size.height, alignment: .topLeading)
        .onAppear { isWide = layout.isWide }
        .onChange(of: layout.isWide) { _, wide in
            isWide = wide
            readOrientation()
        }
    }

    @ViewBuilder private var picture: some View {
        if let game = model.game {
            GameSurface(game: game, isReady: model.stage == .playing, model: model)
        } else {
            Color.black
        }
    }

    private var rotations: NotificationCenter.Publisher {
        NotificationCenter.default.publisher(for: UIDevice.orientationDidChangeNotification)
    }

    private var interruptions: NotificationCenter.Publisher {
        NotificationCenter.default.publisher(for: AVAudioSession.interruptionNotification)
    }

    private func readOrientation() {
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        // With the interface landscape left, the top of the phone is on the right.
        cutoutIsRight = scene?.interfaceOrientation == .landscapeLeft
    }

    private func interrupted(_ note: Notification) {
        guard let raw = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt,
              let kind = AVAudioSession.InterruptionType(rawValue: raw)
        else { return }
        let began = kind == .began
        // The notice can come on another thread.
        DispatchQueue.main.async { model.interrupted(began) }
    }
}
