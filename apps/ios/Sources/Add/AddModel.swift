// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI
import UIKit

/// Where the adding of a game is.
enum AddStep {
    case choose
    case working(String)
    case receiving
    case check(Game)
    case failed(String)
}

/// Adds a game from a folder, an archive or a computer.
@MainActor
final class AddModel: ObservableObject {
    @Published var step = AddStep.choose
    @Published var done: Int64 = 0
    @Published var total: Int64 = 0
    @Published var receiver: ReceiverState?
    private var copyFlag: CancelFlag?
    private var importNumber: UInt64?
    private var poll: Task<Void, Never>?

    var isBusy: Bool {
        if case .working = step { return true }
        return false
    }

    var isReceiving: Bool {
        if case .receiving = step { return true }
        return false
    }

    func copyFolder(_ url: URL) {
        let flag = CancelFlag()
        copyFlag = flag
        startWorking(String(localized: "Copying"))
        let background = BackgroundTask("copy")
        let report: @Sendable (Int64, Int64) -> Void = { [weak self] done, total in
            Task { @MainActor in
                self?.done = done
                self?.total = total
            }
        }
        Task {
            do {
                let id = try await inBackground {
                    try AddModel.copyAndAdopt(url, flag: flag, progress: report)
                }
                if let id {
                    await added(id)
                }
            } catch {
                step = .failed(error.localizedDescription)
            }
            background.end()
        }
    }

    /// Runs off the main thread. Returns `nil` if the player stopped it.
    nonisolated private static func copyAndAdopt(
        _ source: URL, flag: CancelFlag, progress: (Int64, Int64) -> Void
    ) throws -> String? {
        let hasAccess = source.startAccessingSecurityScopedResource()
        defer {
            if hasAccess { source.stopAccessingSecurityScopedResource() }
        }
        let path: String = try Engine.callNow(["call": "newFolder", "folders": Paths.folders])
        let incoming = URL(fileURLWithPath: path, isDirectory: true)
        do {
            let finished = try FolderCopy.copy(
                from: source, to: incoming, cancel: flag,
                copyFile: { from, to in
                    try coordinatedRead(from) { actual in
                        try FileManager.default.copyItem(at: actual, to: to)
                    }
                },
                progress: progress)
            guard finished else {
                try? FileManager.default.removeItem(at: incoming)
                return nil
            }
            let request: [String: Any] = [
                "call": "adopt", "folders": Paths.folders, "path": path,
                "name": source.lastPathComponent,
            ]
            let id: String = try Engine.callNow(request)
            return id
        } catch {
            try? FileManager.default.removeItem(at: incoming)
            throw error
        }
    }

    func openArchive(_ url: URL) {
        startWorking(String(localized: "Unpacking"))
        let flag = CancelFlag()
        copyFlag = flag
        let background = BackgroundTask("import")
        poll = Task {
            do {
                // The engine opens the file at once, so access is only needed until then.
                let number = try await inBackground { () -> UInt64 in
                    try AddModel.startImport(url)
                }
                importNumber = number
                if flag.isSet {
                    endImport()
                } else {
                    try await watchImport(number)
                }
            } catch {
                endImport()
                if !flag.isSet {
                    step = .failed(error.localizedDescription)
                }
            }
            background.end()
        }
    }

    nonisolated private static func startImport(_ url: URL) throws -> UInt64 {
        let hasAccess = url.startAccessingSecurityScopedResource()
        defer {
            if hasAccess { url.stopAccessingSecurityScopedResource() }
        }
        var number: UInt64 = 0
        try coordinatedRead(url) { actual in
            number = try Engine.callNow([
                "call": "startImport", "folders": Paths.folders, "path": actual.path,
                "name": url.lastPathComponent,
            ])
        }
        return number
    }

    private func watchImport(_ number: UInt64) async throws {
        while importNumber == number {
            let state: ImportState = try await Engine.value(["call": "importState", "import": number])
            guard importNumber == number else { return }
            done = state.done
            total = state.total
            if let id = state.id {
                endImport()
                await added(id)
                return
            }
            if let error = state.error {
                throw EngineError(message: error)
            }
            try await Task.sleep(nanoseconds: 200_000_000)
        }
    }

    private func endImport() {
        if let number = importNumber {
            importNumber = nil
            Engine.send(["call": "endImport", "import": number])
        }
    }

    func startReceiver() {
        step = .receiving
        receiver = nil
        UIApplication.shared.isIdleTimerDisabled = true
        poll?.cancel()
        poll = Task { await watchReceiver() }
    }

    private func watchReceiver() async {
        do {
            var state: ReceiverState = try await Engine.value(
                ["call": "startReceiver", "folders": Paths.folders])
            while !Task.isCancelled {
                receiver = state
                if let id = state.games.last {
                    stopReceiver()
                    await added(id)
                    return
                }
                try await Task.sleep(nanoseconds: 500_000_000)
                state = try await Engine.value(["call": "receiverState"])
            }
        } catch {
            // A cancelled sleep also ends here.
            if !Task.isCancelled {
                stopReceiver()
                step = .failed(error.localizedDescription)
            }
        }
    }

    private func stopReceiver() {
        poll?.cancel()
        poll = nil
        UIApplication.shared.isIdleTimerDisabled = false
        Engine.send(["call": "stopReceiver"])
    }

    /// Stops whatever runs and goes back to the choice.
    func cancel() {
        copyFlag?.set()
        copyFlag = nil
        endImport()
        if isReceiving {
            stopReceiver()
        }
        step = .choose
    }

    private func startWorking(_ title: String) {
        done = 0
        total = 0
        step = .working(title)
    }

    private func added(_ id: String) async {
        do {
            let games: [Game] = try await Engine.value(["call": "library", "folders": Paths.folders])
            if let game = games.first(where: { $0.id == id }) {
                step = .check(game)
            } else {
                step = .choose
            }
        } catch {
            step = .failed(error.localizedDescription)
        }
    }
}
