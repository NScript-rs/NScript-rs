// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI
import UniformTypeIdentifiers

struct SharedFile: Identifiable {
    let url: URL
    var id: String { url.path }
}

/// The save slots of a game, and moving them to and from other devices.
struct SavesScreen: View {
    let id: String
    @EnvironmentObject private var app: AppModel
    @State private var slots: [Slot] = []
    @State private var deleting: Slot?
    @State private var shared: SharedFile?
    @State private var showsPicker = false
    @State private var message: String?

    var body: some View {
        List {
            slotSection
            moveSection
        }
        .scrollContentBackground(.hidden)
        .background(Theme.background.ignoresSafeArea())
        .navigationTitle(Text("Saves"))
        .navigationBarTitleDisplayMode(.inline)
        .task { await load() }
        .sheet(item: $shared) { file in
            ShareSheet(url: file.url)
        }
        .fileImporter(isPresented: $showsPicker, allowedContentTypes: [UTType.zip, UTType.data]) { result in
            if case .success(let url) = result {
                Task { await bringIn(url) }
            }
        }
        .confirmationDialog(
            "Delete this save?", isPresented: asksDelete, titleVisibility: .visible,
            presenting: deleting
        ) { slot in
            Button("Delete", role: .destructive) {
                Task { await delete(slot) }
            }
        } message: { slot in
            Text("Slot \(slot.number) cannot be brought back.")
        }
        .alert("Saves", isPresented: showsMessage) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(message ?? "")
        }
    }

    private var slotSection: some View {
        Section {
            if let game = app.game(id), let at = game.continuedAt {
                LastPlaceRow(game: game, at: at)
            }
            if slots.isEmpty {
                Text("No save slots yet.").foregroundStyle(Theme.sub)
            }
            ForEach(slots) { slot in
                SlotRow(slot: slot, delete: { deleting = slot })
            }
        }
        .listRowBackground(Theme.card)
    }

    private var moveSection: some View {
        Section {
            Button {
                Task { await share() }
            } label: {
                Label("Share all", systemImage: "square.and.arrow.up")
            }
            Button {
                showsPicker = true
            } label: {
                Label("Bring in saves", systemImage: "square.and.arrow.down")
            }
        } footer: {
            Text("Saves have the format of NScripter and ONScripter, so you can go on with the same game on a computer.")
        }
        .listRowBackground(Theme.card)
    }

    private var asksDelete: Binding<Bool> {
        Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } })
    }

    private var showsMessage: Binding<Bool> {
        Binding(get: { message != nil }, set: { if !$0 { message = nil } })
    }

    private func request(_ call: String) -> [String: Any] {
        ["call": call, "folders": Paths.folders, "id": id]
    }

    private func load() async {
        do {
            slots = try await Engine.value(request("saves"))
        } catch {
            message = error.localizedDescription
        }
    }

    private func delete(_ slot: Slot) async {
        var request = self.request("deleteSave")
        request["number"] = slot.number
        do {
            try await Engine.run(request)
        } catch {
            message = error.localizedDescription
        }
        await load()
    }

    private func share() async {
        // The id is the name of a folder, so it is also safe in the name of a file.
        let name = String(localized: "\(id) saves") + ".zip"
        let url = FileManager.default.temporaryDirectory.appendingPathComponent(name)
        var request = self.request("exportSaves")
        request["path"] = url.path
        do {
            let count: Int = try await Engine.value(request)
            if count == 0 {
                message = String(localized: "There are no saves yet.")
            } else {
                shared = SharedFile(url: url)
            }
        } catch {
            message = error.localizedDescription
        }
    }

    private func bringIn(_ url: URL) async {
        var request = self.request("importSaves")
        request["name"] = url.lastPathComponent
        let complete = request
        do {
            let count = try await inBackground { () -> Int in
                let hasAccess = url.startAccessingSecurityScopedResource()
                defer {
                    if hasAccess { url.stopAccessingSecurityScopedResource() }
                }
                var count = 0
                try coordinatedRead(url) { actual in
                    var withPath = complete
                    withPath["path"] = actual.path
                    count = try Engine.callNow(withPath)
                }
                return count
            }
            message = String(localized: "Files brought in: \(count)")
        } catch {
            message = error.localizedDescription
        }
        await load()
    }
}
