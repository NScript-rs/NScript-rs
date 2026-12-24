// SPDX-License-Identifier: GPL-2.0-or-later

import XCTest

/// Plays apps/demo as a player does. scripts/ios-try.sh puts it on the simulator.
final class DemoTests: XCTestCase {
    private let app = XCUIApplication()

    override func setUp() {
        continueAfterFailure = false
        XCUIDevice.shared.orientation = .portrait
    }

    /// Keeps a picture of the screen in the folder of the script.
    private func picture(_ name: String) throws {
        guard let folder = ProcessInfo.processInfo.environment["PICTURES"] else { return }
        let file = URL(fileURLWithPath: folder).appendingPathComponent(name + ".png")
        try XCUIScreen.main.screenshot().pngRepresentation.write(to: file)
    }

    private func wait(_ element: XCUIElement, _ seconds: TimeInterval = 15) {
        XCTAssertTrue(element.waitForExistence(timeout: seconds), "\(element)")
    }

    /// Taps the picture of the game at a place in its pixels.
    private func tap(_ x: CGFloat, _ y: CGFloat) {
        let place = CGVector(dx: x / 640, dy: y / 480)
        app.descendants(matching: .any)["Game picture"].firstMatch
            .coordinate(withNormalizedOffset: place).tap()
    }

    private func text(_ part: String) -> XCUIElement {
        let holds = NSPredicate(format: "label CONTAINS %@ OR value CONTAINS %@", part, part)
        return app.descendants(matching: .any).matching(holds).firstMatch
    }

    func testPlay() throws {
        app.launch()
        let tile = app.staticTexts["NScript demo"].firstMatch
        wait(tile)
        try picture("1-library")
        tile.tap()
        let start = app.buttons["Start playing"]
        wait(start)
        try picture("2-help")
        start.tap()

        wait(app.descendants(matching: .any)["Game picture"].firstMatch)
        sleep(2)
        try picture("3-title")
        tap(300, 262)
        wait(text("短いゲームです。"))
        sleep(1)
        try picture("4-text")
        tap(320, 400)
        wait(text("次へ進みます。"))
        // The text under the picture also goes on.
        text("次へ進みます。").tap()
        wait(text("早送りになります。"))

        app.buttons["Older text"].tap()
        sleep(1)
        try picture("5-older")
        app.buttons["Done"].tap()

        XCUIDevice.shared.orientation = .landscapeLeft
        sleep(2)
        try picture("6-sideways")
        app.buttons["Game menu"].tap()
        sleep(1)
        try picture("7-menu")
        app.buttons["Game menu"].tap()
        XCUIDevice.shared.orientation = .portrait
        sleep(1)

        // To the background and back, and then to the list and back.
        XCUIDevice.shared.press(.home)
        sleep(2)
        app.activate()
        wait(text("早送りになります。"))
        app.buttons["Games"].tap()
        let goOn = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Continue'")).firstMatch
        wait(goOn)
        try picture("8-continue")
        goOn.tap()
        wait(text("早送りになります。"))
        sleep(1)
        try picture("9-back")
    }

    func testScreens() throws {
        for language in ["en", "zh-Hans", "ja"] {
            for screen in ["settings", "saves", "add", "about"] {
                app.launchArguments = ["-AppleLanguages", "(\(language))", "-screen", screen]
                app.launch()
                sleep(3)
                XCTAssertEqual(app.state, .runningForeground)
                try picture("screen-\(screen)-\(language)")
                app.terminate()
            }
        }
    }
}
