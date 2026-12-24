// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI

/// Older text or the log, with the newest at the bottom.
struct LinesSheet: View {
    let model: PlayModel
    let which: PlaySheet
    @Environment(\.dismiss) private var dismiss
    @State private var lines: [String] = []

    var body: some View {
        NavigationStack {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 14) {
                    if lines.isEmpty {
                        Text("Nothing yet.").foregroundStyle(Theme.sub)
                    }
                    ForEach(lines.indices, id: \.self) { index in
                        Text(lines[index])
                            .font(which == .log ? .footnote.monospaced() : .body)
                            .textSelection(.enabled)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(20)
            }
            .defaultScrollAnchor(.bottom)
            // A new identity, so that the anchor applies to the loaded lines.
            .id(lines.count)
            .background(Theme.background.ignoresSafeArea())
            .navigationTitle(which == .log ? Text("Log") : Text("Older text"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
        .task { lines = await model.lines(which.rawValue) }
    }
}
