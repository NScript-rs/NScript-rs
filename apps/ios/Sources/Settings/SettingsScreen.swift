// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI

/// The settings for all games, and for one game if it was opened from that game.
struct SettingsScreen: View {
    let id: String?
    @EnvironmentObject private var app: AppModel

    var body: some View {
        Form {
            if let id {
                EncodingSection(id: id)
            }
            TextSection()
            PictureSection()
            SkipSection()
            SideSection()
            Section {
                NavigationLink(value: Route.help) {
                    Label("Help with touches", systemImage: "hand.tap")
                }
                NavigationLink(value: Route.about) {
                    Label("About", systemImage: "info.circle")
                }
            }
            .listRowBackground(Theme.card)
        }
        .scrollContentBackground(.hidden)
        .background(Theme.background.ignoresSafeArea())
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
    }

    private var title: Text {
        if let id {
            return Text("Settings for \(app.game(id)?.name ?? id)")
        }
        return Text("Settings")
    }
}

private struct EncodingSection: View {
    @AppStorage private var encoding: String

    init(id: String) {
        _encoding = AppStorage(wrappedValue: "", SettingsKey.encoding(id))
    }

    var body: some View {
        Section {
            Picker("Text encoding", selection: $encoding) {
                Text("Automatic").tag("")
                Text(verbatim: "Shift-JIS").tag("Shift-JIS")
                Text(verbatim: "GBK").tag("GBK")
                Text(verbatim: "UTF-8").tag("UTF-8")
            }
        } header: {
            Text("This game")
        } footer: {
            Text("Change this only if the text looks wrong.")
        }
        .listRowBackground(Theme.card)
    }
}

private struct TextSection: View {
    @AppStorage(SettingsKey.showsText) private var showsText = true
    @AppStorage(SettingsKey.textSize) private var textSize = 20.0

    var body: some View {
        Section {
            Toggle("Show text under the picture when upright", isOn: $showsText)
            HStack(spacing: 14) {
                Text(verbatim: "あ").font(.footnote).accessibilityHidden(true)
                Slider(value: $textSize, in: 15...30, step: 1)
                    .accessibilityLabel(Text("Size of the text under the picture"))
                Text(verbatim: "あ").font(.title).accessibilityHidden(true)
            }
            .disabled(!showsText)
        } header: {
            Text("Text")
        }
        .listRowBackground(Theme.card)
    }
}

private struct PictureSection: View {
    @AppStorage(SettingsKey.smooth) private var smooth = true

    var body: some View {
        Section {
            Picker("Picture", selection: $smooth) {
                Text("Smooth").tag(true)
                Text("Sharp pixels").tag(false)
            }
            .pickerStyle(.segmented)
        } header: {
            Text("Picture")
        }
        .listRowBackground(Theme.card)
    }
}

private struct SkipSection: View {
    @AppStorage(SettingsKey.skip) private var skip = SkipChoice.asGame.rawValue

    var body: some View {
        Section {
            Picker("Skip", selection: $skip) {
                Text("As the game says").tag(SkipChoice.asGame.rawValue)
                Text("Also new text").tag(SkipChoice.newText.rawValue)
                Text("Only text I have read").tag(SkipChoice.readText.rawValue)
            }
            .pickerStyle(.inline)
            .labelsHidden()
        } header: {
            Text("Skip")
        }
        .listRowBackground(Theme.card)
    }
}

private struct SideSection: View {
    @AppStorage(SettingsKey.side) private var side = ButtonsSide.both.rawValue

    var body: some View {
        Section {
            Picker("Buttons side", selection: $side) {
                Text("Both sides").tag(ButtonsSide.both.rawValue)
                Text("Left").tag(ButtonsSide.left.rawValue)
                Text("Right").tag(ButtonsSide.right.rawValue)
            }
            .pickerStyle(.segmented)
        } header: {
            Text("Buttons side")
        } footer: {
            Text("Where the buttons are when the device is sideways.")
        }
        .listRowBackground(Theme.card)
    }
}
