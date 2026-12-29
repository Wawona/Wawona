#if os(iOS)
  final class Stock014: XCTestCase {
    @MainActor func testLibrary() throws {
      for (key,bundle) in [("settings","com.apple.Preferences"),("files","com.apple.DocumentsApp")] {
      let app = XCUIApplication(bundleIdentifier: bundle)
      let device = XCUIDevice.shared
      let out = URL(fileURLWithPath: ProcessInfo.processInfo.environment["WWN_RUN_DIR"]!)
      try FileManager.default.createDirectory(at: out, withIntermediateDirectories: true)
      func capture(_ name: String) throws {
        try app.debugDescription.write(
          to: out.appendingPathComponent(name + ".txt"), atomically: true, encoding: .utf8)
        try XCUIScreen.main.screenshot().pngRepresentation.write(
          to: out.appendingPathComponent(name + ".png"))
      }
      func button(_ id: String) -> XCUIElement { app.buttons[id].firstMatch }
      func rotate(_ wide: Bool) {
        device.orientation = wide ? .landscapeLeft : .portrait
        let match = NSPredicate { element, _ in
          guard let f = (element as? XCUIElement)?.frame else { return false }
          return !f.isEmpty && (f.width > f.height) == wide
        }
        XCTAssertEqual(
          XCTWaiter.wait(
            for: [XCTNSPredicateExpectation(predicate: match, object: app.windows.firstMatch)],
            timeout: 20), .completed)
      }
      app.launch()
      XCTAssertTrue(app.navigationBars.firstMatch.waitForExistence(timeout: 20))
      for wide in [true,false] {
        rotate(wide)
        try capture(key + (wide ? "-wide" : "-portrait"))
      }
      app.terminate()
      }
    }
  }
#endif
