// SPDX-License-Identifier: GPL-2.0-or-later

import Foundation
import NScriptEngine

/// What the engine says when a request fails.
struct EngineError: LocalizedError {
    let message: String
    var errorDescription: String? { message }
}

private struct Answer<Value: Decodable>: Decodable {
    let ok: Value?
    let error: String?
}

/// The answer of a request that returns nothing.
private struct Nothing: Decodable {}

/// Calls into the Rust engine. Calls can block, so none of them runs on the main thread.
enum Engine {
    /// Commands for a game keep their order, so that a resume never overtakes a pause.
    private static let commands = DispatchQueue(label: "nscript.commands", qos: .userInitiated)
    /// Everything else, among it the long wait for a new state.
    private static let others = DispatchQueue(
        label: "nscript.calls", qos: .userInitiated, attributes: .concurrent)

    /// Blocks. Only for code that is already off the main thread.
    static func callNow<Value: Decodable>(_ request: [String: Any]) throws -> Value {
        let answer: Answer<Value> = try decode(try encode(request))
        if let error = answer.error {
            throw EngineError(message: error)
        }
        guard let value = answer.ok else {
            throw EngineError(message: "The engine gave no answer.")
        }
        return value
    }

    /// A request with a result.
    static func value<Value: Decodable>(_ request: [String: Any]) async throws -> Value {
        try await withCheckedThrowingContinuation { (done: CheckedContinuation<Value, Error>) in
            others.async {
                done.resume(with: Result<Value, Error> { try callNow(request) })
            }
        }
    }

    /// A request without a result. Returns when the engine has carried it out.
    static func run(_ request: [String: Any]) async throws {
        try await withCheckedThrowingContinuation { (done: CheckedContinuation<Void, Error>) in
            commands.async {
                done.resume(with: Result<Void, Error> { try runNow(request) })
            }
        }
    }

    /// A command whose result does not matter, for example because the game is already closed.
    static func send(_ request: [String: Any], then finished: (@Sendable () -> Void)? = nil) {
        commands.async {
            try? runNow(request)
            if let finished {
                DispatchQueue.main.async(execute: finished)
            }
        }
    }

    private static func runNow(_ request: [String: Any]) throws {
        let answer: Answer<Nothing> = try decode(try encode(request))
        if let error = answer.error {
            throw EngineError(message: error)
        }
    }

    /// Gives the request to the engine and returns its answer.
    private static func encode(_ request: [String: Any]) throws -> Data {
        let body = try JSONSerialization.data(withJSONObject: request)
        let text = String(decoding: body, as: UTF8.self)
        let answer = text.withCString { nscript_call($0) }
        defer { nscript_free(answer) }
        return Data(String(cString: answer).utf8)
    }

    private static func decode<Value: Decodable>(_ data: Data) throws -> Answer<Value> {
        try JSONDecoder().decode(Answer<Value>.self, from: data)
    }
}
