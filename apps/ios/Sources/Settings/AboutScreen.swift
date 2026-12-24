// SPDX-License-Identifier: GPL-2.0-or-later

import SwiftUI

struct AboutScreen: View {
    private let source = "https://github.com/NScript-rs/NScript-rs"

    private var version: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? ""
    }

    var body: some View {
        List {
            Section {
                LabeledContent("Version", value: version)
                LabeledContent("License", value: "GPL-2.0-or-later")
                if let url = URL(string: source) {
                    Link("Source code", destination: url)
                        .accessibilityHint(Text(verbatim: source))
                }
            }
            .listRowBackground(Theme.card)
            Section {
                NavigationLink("BIZ UDGothic (SIL OFL 1.1)") {
                    LicenseScreen(file: "BIZUDGothic-OFL")
                }
                NavigationLink("Noto Sans SC (SIL OFL 1.1)") {
                    LicenseScreen(file: "NotoSansSC-OFL")
                }
                Text("TimGM6mb (GPL-2)")
            } header: {
                Text("Fonts and instruments")
            }
            .listRowBackground(Theme.card)
        }
        .scrollContentBackground(.hidden)
        .background(Theme.background.ignoresSafeArea())
        .navigationTitle(Text("About"))
        .navigationBarTitleDisplayMode(.inline)
    }
}

private struct LicenseScreen: View {
    let file: String

    private var text: String {
        guard let path = Paths.resource(file, "txt") else { return "" }
        return (try? String(contentsOfFile: path, encoding: .utf8)) ?? ""
    }

    var body: some View {
        ScrollView {
            Text(text)
                .font(.footnote)
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(20)
        }
        .background(Theme.background.ignoresSafeArea())
        .navigationTitle(Text("License"))
        .navigationBarTitleDisplayMode(.inline)
    }
}
