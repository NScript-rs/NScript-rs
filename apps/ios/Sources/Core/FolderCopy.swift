// SPDX-License-Identifier: GPL-2.0-or-later

import Foundation

/// Lets the screen stop a copy that runs on another thread.
final class CancelFlag {
    private let lock = NSLock()
    private var value = false

    var isSet: Bool {
        lock.lock()
        defer { lock.unlock() }
        return value
    }

    func set() {
        lock.lock()
        value = true
        lock.unlock()
    }
}

/// Copies a game folder file by file, so that the screen can show how far it is.
enum FolderCopy {
    /// `copyFile` can coordinate the read with the app that owns the file. `progress` gets
    /// the bytes that are done and all bytes. Returns `false` if it was stopped.
    static func copy(
        from source: URL,
        to target: URL,
        cancel: CancelFlag,
        copyFile: (URL, URL) throws -> Void,
        progress: (Int64, Int64) -> Void
    ) throws -> Bool {
        let manager = FileManager.default
        var files: [(path: String, size: Int64)] = []
        var total: Int64 = 0
        guard let entries = manager.enumerator(atPath: source.path) else {
            throw CocoaError(.fileReadNoPermission)
        }
        while let path = entries.nextObject() as? String {
            if cancel.isSet { return false }
            let type = entries.fileAttributes?[.type] as? FileAttributeType
            if type == .typeDirectory {
                try manager.createDirectory(
                    at: target.appendingPathComponent(path), withIntermediateDirectories: true)
            } else if type == .typeRegular {
                let size = (entries.fileAttributes?[.size] as? NSNumber)?.int64Value ?? 0
                files.append((path: path, size: size))
                total += size
            }
        }
        var done: Int64 = 0
        for file in files {
            if cancel.isSet { return false }
            progress(done, total)
            try copyFile(
                source.appendingPathComponent(file.path),
                target.appendingPathComponent(file.path))
            done += file.size
        }
        progress(total, total)
        return true
    }
}
