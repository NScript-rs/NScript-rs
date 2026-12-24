// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI

/// Over the picture: the spinner, the failure, and messages of the game.
struct PlayNotices: View {
    @ObservedObject var model: PlayModel
    let showLog: () -> Void

    var body: some View {
        ZStack(alignment: .bottom) {
            if model.stage == .failed {
                FailureView(model: model, showLog: showLog)
            } else if model.stage == .loading || model.isClosing {
                LoadingView(model: model)
            } else if let message = model.state?.message {
                Banner(message: message, dismiss: { model.clearMessage() })
                    .id(message)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
    }
}

private struct LoadingView: View {
    @ObservedObject var model: PlayModel

    var body: some View {
        VStack(spacing: 16) {
            ProgressView().tint(Color.white)
            if !model.isClosing {
                Button("Back to games") { Task { await model.leave() } }
                    .frame(minHeight: 44)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

private struct FailureView: View {
    @ObservedObject var model: PlayModel
    let showLog: () -> Void

    var body: some View {
        ScrollView {
            VStack(spacing: 12) {
                Text(model.failure)
                    .multilineTextAlignment(.center)
                    .foregroundStyle(Color.white)
                Button("Log", action: showLog).frame(minWidth: 88, minHeight: 44)
                Button("Back to games") { Task { await model.leave() } }
                    .frame(minHeight: 44)
            }
            .frame(maxWidth: .infinity)
            .padding(20)
        }
        .background(Color.black.opacity(0.85))
    }
}

/// A message of the game that goes away by itself.
private struct Banner: View {
    let message: String
    let dismiss: () -> Void

    var body: some View {
        Button(action: dismiss) {
            Text(message)
                .font(.subheadline)
                .lineLimit(4)
                .foregroundStyle(Color.white)
                .padding(12)
                .background(Theme.color(0x1B2420), in: RoundedRectangle(cornerRadius: 12))
        }
        .buttonStyle(.plain)
        .padding(10)
        .task {
            try? await Task.sleep(nanoseconds: 5_000_000_000)
            if !Task.isCancelled { dismiss() }
        }
    }
}
