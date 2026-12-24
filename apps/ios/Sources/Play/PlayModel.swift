// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI
import UIKit

/// One game while it is played.
@MainActor
final class PlayModel: ObservableObject {
    let id: String
    private let resumes: Bool
    private let onLeave: () -> Void

    /// The number of the game in the engine.
    @Published private(set) var game: UInt64?
    @Published private(set) var state: PlayState?
    @Published private(set) var openError: String?
    @Published private(set) var isClosing = false

    /// The view that shows the picture.
    weak var surface: GameView?

    private var hasStarted = false
    private var poll: Task<Void, Never>?
    private var isInBackground = false
    private var isInterrupted = false
    private var isPaused = false

    init(id: String, resumes: Bool, onLeave: @escaping () -> Void) {
        self.id = id
        self.resumes = resumes
        self.onLeave = onLeave
    }

    var stage: Stage {
        if openError != nil { return .failed }
        return state?.stage ?? .loading
    }

    var failure: String {
        openError ?? state?.message ?? ""
    }

    func start() async {
        guard !hasStarted else { return }
        hasStarted = true
        UIApplication.shared.isIdleTimerDisabled = true
        AudioSession.activate()
        do {
            let number: UInt64 = try await Engine.value(openRequest(id: id, resumes: resumes))
            if isClosing {
                Engine.send(["call": "close", "game": number])
                return
            }
            game = number
            updatePause()
            poll = Task { [weak self] in await self?.watch(number) }
        } catch {
            openError = error.localizedDescription
        }
    }

    /// Waits for one new state after the other.
    private func watch(_ number: UInt64) async {
        var revision: UInt64 = 0
        while !Task.isCancelled {
            let request: [String: Any] = [
                "call": "state", "game": number, "revision": revision, "wait": 1000,
            ]
            guard let next: PlayState = try? await Engine.value(request) else { return }
            if Task.isCancelled { return }
            if next.revision != revision {
                revision = next.revision
                state = next
            }
            if next.stage == .ended {
                await leave()
                return
            }
        }
    }

    /// Ends the game, which also saves the place, and goes back to the library.
    func leave() async {
        guard !isClosing else { return }
        isClosing = true
        poll?.cancel()
        // The picture must be given back before the game ends.
        surface?.detach()
        let background = BackgroundTask("close")
        if let game {
            try? await Engine.run(["call": "close", "game": game])
        }
        background.end()
        UIApplication.shared.isIdleTimerDisabled = false
        AudioSession.deactivate()
        onLeave()
    }

    func scene(_ phase: ScenePhase) {
        if phase == .background {
            isInBackground = true
        } else if phase == .active {
            isInBackground = false
            // The system does not always say that an interruption has ended.
            isInterrupted = false
            if !isClosing {
                AudioSession.activate()
            }
        }
        updatePause()
        surface?.setNeedsLayout()
    }

    func interrupted(_ began: Bool) {
        isInterrupted = began
        if !began {
            AudioSession.activate()
        }
        updatePause()
    }

    private func updatePause() {
        let wanted = isInBackground || isInterrupted
        guard wanted != isPaused, let game, !isClosing else { return }
        isPaused = wanted
        if wanted {
            let background = BackgroundTask("pause")
            Engine.send(["call": "pause", "game": game]) {
                Task { @MainActor in background.end() }
            }
        } else {
            Engine.send(["call": "resume", "game": game])
        }
    }

    private func command(_ call: String, _ arguments: [String: Any] = [:]) {
        guard let game, !isClosing else { return }
        var request = arguments
        request["call"] = call
        request["game"] = game
        Engine.send(request)
    }

    func next() { command("next") }
    func menu() { command("menu") }
    func hideText() { command("hideText") }
    func clearMessage() { command("clearMessage") }
    func toggleAutomatic() { command("automatic", ["on": !(state?.isAutomatic ?? false)]) }
    func toggleSkip() { command("skip", ["on": !(state?.isSkipping ?? false)]) }

    /// The older pages or the log, the oldest first.
    func lines(_ call: String) async -> [String] {
        guard let game else {
            return openError.map { [$0] } ?? []
        }
        return (try? await Engine.value(["call": call, "game": game])) ?? []
    }
}
