// SPDX-License-Identifier: GPL-2.0-or-later

import Foundation

/// "Today, 22:14", "Yesterday, 23:40" or "12 Dec, 18:15".
func momentText(_ milliseconds: Int64) -> String {
    let date = Date(milliseconds: milliseconds)
    let time = date.formatted(date: .omitted, time: .shortened)
    let calendar = Calendar.current
    if calendar.isDateInToday(date) {
        return String(localized: "Today, \(time)")
    }
    if calendar.isDateInYesterday(date) {
        return String(localized: "Yesterday, \(time)")
    }
    let day = date.formatted(.dateTime.day().month(.abbreviated))
    return "\(day), \(time)"
}

/// Under a game in the grid.
func playedText(_ milliseconds: Int64?) -> String {
    guard let milliseconds else {
        return String(localized: "Not started")
    }
    let date = Date(milliseconds: milliseconds)
    let calendar = Calendar.current
    if calendar.isDateInToday(date) {
        return String(localized: "Today")
    }
    if calendar.isDateInYesterday(date) {
        return String(localized: "Yesterday")
    }
    return date.formatted(.dateTime.day().month(.abbreviated))
}

/// Under the game to continue.
func stoppedText(_ milliseconds: Int64) -> String {
    let date = Date(milliseconds: milliseconds)
    if Calendar.current.isDateInToday(date) {
        let time = date.formatted(date: .omitted, time: .shortened)
        return String(localized: "Stopped at \(time)")
    }
    let moment = momentText(milliseconds)
    return String(localized: "Stopped: \(moment)")
}
