// SPDX-License-Identifier: GPL-2.0-or-later

import Foundation

/// A game in the list. Everything about its script is missing if the script cannot be read.
struct Game: Decodable, Identifiable, Hashable {
    let id: String
    let title: String?
    let encoding: String?
    let width: Int?
    let height: Int?
    let archives: Int?
    let hasFont: Bool?
    let bytes: Int64?
    let error: String?
    let saves: Int
    /// Milliseconds since 1970. Missing if the game has no place to go on from.
    let continuedAt: Int64?
    let cover: String?
    let lastPicture: String?

    var name: String { title ?? id }
}

struct Slot: Decodable, Identifiable {
    let number: Int
    let savedAt: Int64?

    var id: Int { number }
}

struct ImportState: Decodable {
    let done: Int64
    let total: Int64
    let id: String?
    let error: String?
}

struct ReceiverState: Decodable {
    let address: String?
    let isConnected: Bool
    let isReceiving: Bool
    let done: Int64
    let total: Int64
    let file: String
    let games: [String]
    let error: String?
}

enum Stage: String, Decodable {
    case loading
    case playing
    case ended
    case failed
}

/// What the play screen shows around the picture.
struct PlayState: Decodable {
    let revision: UInt64
    let stage: Stage
    let title: String
    let width: Int
    let height: Int
    let page: String
    let finishedPages: Int
    let waitsFor: String
    let isAutomatic: Bool
    let isSkipping: Bool
    let menuIsOpen: Bool
    let message: String?
}

extension Date {
    init(milliseconds: Int64) {
        self.init(timeIntervalSince1970: TimeInterval(milliseconds) / 1000)
    }
}
