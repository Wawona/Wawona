#if os(iOS)
  final class Bounds017: XCTestCase {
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
      device.orientation = .landscapeLeft
      app.launch()
      let row = button("wwn.machines.row.north")
      XCTAssertTrue(row.waitForExistence(timeout:35))
      if !row.isSelected { row.tap() }
      let toggle = button("Hide Sidebar")
      for element in [toggle,button("machine-add"),button("tab-settings")] {
        XCTAssertTrue(element.wait(for: \.isHittable, toEqual: true, timeout: 8))
      }
      try capture("bounds")
      let done = NSPredicate { _,_ in FileManager.default.fileExists(atPath: out.appendingPathComponent("done").path) }
      XCTAssertEqual(XCTWaiter.wait(for:[XCTNSPredicateExpectation(predicate: done, object: nil)], timeout: 90),.completed)
    }
  }
#endif
