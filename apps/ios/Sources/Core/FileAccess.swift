// SPDX-License-Identifier: GPL-2.0-or-later

import Foundation

/// Reads a file that another app owns. This also downloads it first if it is only in iCloud.
func coordinatedRead(_ url: URL, _ body: (URL) throws -> Void) throws {
    var coordination: NSError?
    var failure: Error?
    NSFileCoordinator().coordinate(readingItemAt: url, options: [], error: &coordination) { actual in
        do {
            try body(actual)
        } catch {
            failure = error
        }
    }
    if let coordination { throw coordination }
    if let failure { throw failure }
}

/// Runs slow file work away from the main thread.
func inBackground<Value>(_ work: @escaping @Sendable () throws -> Value) async throws -> Value {
    try await withCheckedThrowingContinuation { (done: CheckedContinuation<Value, Error>) in
        DispatchQueue.global(qos: .userInitiated).async {
            done.resume(with: Result<Value, Error> { try work() })
        }
    }
}
