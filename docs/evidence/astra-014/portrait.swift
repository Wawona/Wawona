#if os(iOS)
  final class Portrait014: XCTestCase {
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
      let edit = button("inspector-edit")
      XCTAssertTrue(edit.wait(for: \.isHittable, toEqual: true, timeout: 25))
      try capture("machines")
      button("tab-settings").tap()
      let bridge = button("settings-section-bridge")
      XCTAssertTrue(bridge.wait(for: \.isHittable, toEqual: true, timeout: 12))
      bridge.tap()
      XCTAssertTrue(button("select-guestRuntime").wait(for: \.isHittable, toEqual: true, timeout: 10))
      XCTAssertTrue(bridge.isSelected)
      try capture("bridge")
    }
  }
#endif
