// SPDX-License-Identifier: GPL-2.0-or-later

import NScriptEngine
import QuartzCore
import SwiftUI
import UIKit

/// The place where the engine draws the game and where touches on it go.
struct GameSurface: UIViewRepresentable {
    let game: UInt64
    /// The game is loaded. Before that the call that hands over the layer would block.
    let isReady: Bool
    let model: PlayModel

    func makeUIView(context: Context) -> GameView {
        let view = GameView(game: game)
        view.isReady = isReady
        model.surface = view
        return view
    }

    func updateUIView(_ view: GameView, context: Context) {
        view.isReady = isReady
    }

    static func dismantleUIView(_ view: GameView, coordinator: ()) {
        view.detach()
    }
}

final class GameView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }

    private let game: UInt64
    /// The size in pixels that the engine has, or `nil` if it has no layer.
    private var attached: CGSize?
    private var isDetached = false
    private var fingers: [ObjectIdentifier: Int32] = [:]

    var isReady = false {
        didSet {
            if isReady != oldValue { setNeedsLayout() }
        }
    }

    init(game: UInt64) {
        self.game = game
        super.init(frame: .zero)
        isMultipleTouchEnabled = true
        backgroundColor = .black
        isAccessibilityElement = true
        accessibilityLabel = String(localized: "Game picture")
        accessibilityTraits = .allowsDirectInteraction
    }

    required init?(coder: NSCoder) {
        fatalError("GameView is only made in code")
    }

    private var scale: CGFloat {
        window?.screen.scale ?? traitCollection.displayScale
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        setNeedsLayout()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard isReady, !isDetached, window != nil, let metal = layer as? CAMetalLayer else { return }
        // The system lays out for its screenshots in the background, where Metal must rest.
        guard UIApplication.shared.applicationState != .background else { return }
        let scale = self.scale
        let size = CGSize(
            width: (bounds.width * scale).rounded(), height: (bounds.height * scale).rounded())
        guard size.width > 0, size.height > 0, size != attached else { return }
        contentScaleFactor = scale
        metal.contentsScale = scale
        metal.drawableSize = size
        attached = size
        // Returns when the engine draws on the new size. The view keeps the layer alive.
        nscript_set_layer(
            game, Unmanaged.passUnretained(metal).toOpaque(),
            UInt32(size.width), UInt32(size.height), Float(scale))
    }

    /// Takes the layer back. When it returns, the engine no longer uses it.
    func detach() {
        isDetached = true
        if attached != nil {
            attached = nil
            nscript_set_layer(game, nil, 0, 0, 1)
        }
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            var finger: Int32 = 0
            while fingers.values.contains(finger) { finger += 1 }
            fingers[ObjectIdentifier(touch)] = finger
            send(touch, phase: 0, finger: finger)
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        forward(touches, phase: 1, ends: false)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        forward(touches, phase: 2, ends: true)
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        forward(touches, phase: 3, ends: true)
    }

    private func forward(_ touches: Set<UITouch>, phase: Int32, ends: Bool) {
        for touch in touches {
            let key = ObjectIdentifier(touch)
            guard let finger = fingers[key] else { continue }
            if ends { fingers[key] = nil }
            send(touch, phase: phase, finger: finger)
        }
    }

    private func send(_ touch: UITouch, phase: Int32, finger: Int32) {
        guard !isDetached else { return }
        let place = touch.location(in: self)
        nscript_touch(game, phase, finger, Float(place.x * scale), Float(place.y * scale))
    }
}
