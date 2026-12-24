// SPDX-License-Identifier: GPL-2.0-or-later

import Foundation

/// Where the app keeps things, and the files that it brings along.
enum Paths {
    /// Documents, so that players can also copy games in with the Files app or the Finder.
    static var games: URL {
        FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
    }

    /// What the app keeps about the games.
    static var data: URL {
        let support = FileManager.default.urls(
            for: .applicationSupportDirectory, in: .userDomainMask)[0]
        return support.appendingPathComponent("data", isDirectory: true)
    }

    static var folders: [String: String] {
        ["games": games.path, "data": data.path]
    }

    static func prepare() {
        try? FileManager.default.createDirectory(at: data, withIntermediateDirectories: true)
    }

    static func resource(_ name: String, _ kind: String) -> String? {
        Bundle.main.path(forResource: name, ofType: kind)
    }
}
