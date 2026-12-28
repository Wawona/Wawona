#if os(iOS)
final class Files012: XCTestCase {
    @MainActor func testStock() throws {
        let device = XCUIDevice.shared
        let prev = device.orientation
        defer { device.orientation = prev }
        let dir = URL(fileURLWithPath: ProcessInfo.processInfo.environment["WWN_RUN_DIR"]!)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        for (name, bundle) in [("browse","com.apple.DocumentsApp")] {
            let app = XCUIApplication(bundleIdentifier: bundle)
            app.activate()
            guard app.wait(for: .runningForeground, timeout: 55) else { XCTFail(name); continue }
            for wide in [false,true] {
                device.orientation = wide ? .landscapeLeft : .portrait
                let axis = NSPredicate { element, _ in
                    guard let frame = (element as? XCUIElement)?.frame else { return false }
                    return !frame.isEmpty && (frame.width > frame.height) == wide
                }
                let layout = XCTNSPredicateExpectation(predicate: axis, object: app.windows.firstMatch)
                XCTAssertEqual(XCTWaiter.wait(for: [layout], timeout: 20), .completed)
                if !wide { app.buttons["Browse"].firstMatch.tap() }
                let key = name + (wide ? "-wide" : "-tall")
                try app.debugDescription.write(to: dir.appendingPathComponent(key+".txt"), atomically: true, encoding: .utf8)
                try XCUIScreen.main.screenshot().pngRepresentation.write(to: dir.appendingPathComponent(key+".png"))
            }
        }
    }
}
#endif
