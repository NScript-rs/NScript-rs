// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI

/// The three ways to add a game.
struct AddChoices: View {
    let folder: () -> Void
    let archive: () -> Void
    let computer: () -> Void

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                VStack(spacing: 0) {
                    AddRow(
                        symbol: "folder", title: "Choose a folder",
                        detail: "A game folder in the Files app", action: folder)
                    Divider().padding(.leading, 58)
                    AddRow(
                        symbol: "doc.zipper", title: "Open an archive",
                        detail: "zip, 7z or rar", action: archive)
                    Divider().padding(.leading, 58)
                    AddRow(
                        symbol: "desktopcomputer", title: "Send from a computer",
                        detail: "Open a page in its browser and drop the game there",
                        action: computer)
                }
                .background(Theme.card, in: RoundedRectangle(cornerRadius: 16))
                Text("The game is copied into this app. You can also put folders in \"NScript\" in the Files app.")
                    .font(.subheadline)
                    .foregroundStyle(Theme.sub)
                    .padding(.horizontal, 8)
            }
            .padding(16)
        }
    }
}

private struct AddRow: View {
    let symbol: String
    let title: LocalizedStringKey
    let detail: LocalizedStringKey
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 16) {
                Image(systemName: symbol)
                    .font(.title2)
                    .foregroundStyle(Theme.accent)
                    .frame(width: 28)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.body.weight(.bold)).foregroundStyle(Theme.ink)
                    Text(detail).font(.subheadline).foregroundStyle(Theme.sub)
                }
                .multilineTextAlignment(.leading)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 8)
            .frame(minHeight: 72)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

/// How far a copy or an archive is.
struct AddProgress: View {
    @ObservedObject var model: AddModel
    let title: String

    var body: some View {
        VStack(spacing: 16) {
            Text(title).font(.headline)
            ProgressBar(done: model.done, total: model.total)
            Button("Cancel") { model.cancel() }
                .frame(minWidth: 88, minHeight: 44)
            Spacer()
        }
        .padding(24)
    }
}

/// A bar with the bytes under it. Without a total it only shows that something happens.
struct ProgressBar: View {
    let done: Int64
    let total: Int64

    var body: some View {
        if total > 0 {
            VStack(spacing: 6) {
                ProgressView(value: Double(min(done, total)), total: Double(total))
                Text("\(sizeText(done)) of \(sizeText(total))")
                    .font(.footnote)
                    .foregroundStyle(Theme.sub)
            }
        } else {
            ProgressView()
        }
    }
}

func sizeText(_ bytes: Int64) -> String {
    ByteCountFormatter.string(fromByteCount: bytes, countStyle: .file)
}

struct AddFailed: View {
    let message: String
    let back: () -> Void

    var body: some View {
        ScrollView {
            VStack(spacing: 16) {
                Image(systemName: "exclamationmark.triangle")
                    .font(.largeTitle)
                    .foregroundStyle(Theme.warning)
                    .accessibilityHidden(true)
                Text(message).multilineTextAlignment(.center).textSelection(.enabled)
                Button("Back", action: back).frame(minWidth: 88, minHeight: 44)
            }
            .frame(maxWidth: .infinity)
            .padding(24)
        }
    }
}
