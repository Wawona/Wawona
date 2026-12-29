#if os(iOS)
  final class Fit017: XCTestCase {
    @MainActor func testLibrary() throws {
      continueAfterFailure = false
      let app = XCUIApplication(bundleIdentifier: "com.aspauldingcode.wawona.exact")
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
      app.terminate()
      device.orientation = .portrait
      app.launch()
      let add = button("machine-add")
      XCTAssertTrue(add.wait(for: \.isHittable, toEqual: true, timeout: 35))
      add.tap()
      XCTAssertTrue(button("add-cancel").waitForExistence(timeout: 10))
      try capture("fit")
      let done = NSPredicate { _,_ in FileManager.default.fileExists(atPath: out.appendingPathComponent("done").path) }
      _ = XCTWaiter.wait(for:[XCTNSPredicateExpectation(predicate: done, object: nil)], timeout: 60)
      button("add-cancel").tap()
    }
  }
#endif
