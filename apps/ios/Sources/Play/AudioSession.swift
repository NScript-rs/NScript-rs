// SPDX-License-Identifier: GPL-2.0-or-later

import AVFoundation

/// Games play also with the silent switch on, like a music or video app.
enum AudioSession {
    private static let queue = DispatchQueue(label: "nscript.audio")

    static func activate() {
        // Off the main thread, as the system can take a while.
        queue.async {
            let session = AVAudioSession.sharedInstance()
            try? session.setCategory(.playback, mode: .default, options: [])
            try? session.setActive(true)
        }
    }

    static func deactivate() {
        queue.async {
            try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        }
    }
}
