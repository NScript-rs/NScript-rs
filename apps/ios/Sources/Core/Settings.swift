// SPDX-License-Identifier: GPL-2.0-or-later

import Foundation

/// The keys in UserDefaults, and what the engine gets from them.
enum SettingsKey {
    static let showsText = "showsText"
    static let textSize = "textSize"
    static let smooth = "smooth"
    static let skip = "skip"
    static let side = "buttonsSide"
    static let sawTouchHelp = "sawTouchHelp"

    static func encoding(_ id: String) -> String { "encoding." + id }
}

/// What "Skip" passes over.
enum SkipChoice: String, CaseIterable {
    case asGame
    case newText
    case readText

    /// `nil` leaves it to the game.
    var skipsNewText: Bool? {
        switch self {
        case .asGame: return nil
        case .newText: return true
        case .readText: return false
        }
    }
}

/// Where the buttons are beside the picture.
enum ButtonsSide: String, CaseIterable {
    case both
    case left
    case right
}

/// The request that starts a game with the present settings.
func openRequest(id: String, resumes: Bool) -> [String: Any] {
    let defaults = UserDefaults.standard
    var request: [String: Any] = [
        "call": "open",
        "folders": Paths.folders,
        "id": id,
        "resumes": resumes,
        "smooth": defaults.object(forKey: SettingsKey.smooth) as? Bool ?? true,
    ]
    request["japaneseFont"] = Paths.resource("BIZUDGothic-Regular", "ttf")
    request["chineseFont"] = Paths.resource("NotoSansSC-Regular", "otf")
    request["soundfont"] = Paths.resource("TimGM6mb", "sf2")
    let skip = SkipChoice(rawValue: defaults.string(forKey: SettingsKey.skip) ?? "") ?? .asGame
    if let skips = skip.skipsNewText {
        request["skipsNewText"] = skips
    }
    if let encoding = defaults.string(forKey: SettingsKey.encoding(id)), !encoding.isEmpty {
        request["encoding"] = encoding
    }
    return request
}
