#if os(iOS)
  final class Sidebar013: XCTestCase {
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
      app.terminate()
      device.orientation = .landscapeLeft
      app.launch()
      let north = button("wwn.machines.row.north")
      _ = north.waitForExistence(timeout: 20)
      try capture("catalog")
      XCTAssertTrue(north.isHittable)
      north.tap()
      let edit = button("inspector-edit")
      _ = edit.waitForExistence(timeout: 8)
      try capture("selected")
      XCTAssertTrue(edit.isHittable)
      XCTAssertTrue(north.isSelected)
      button("tab-settings").tap()
      let field = app.searchFields["settings-search"].firstMatch
      _ = field.waitForExistence(timeout: 8)
      try capture("settings-initial")
      XCTAssertTrue(field.isHittable)
      field.tap()
      field.typeText("Bri")
      let bridge = button("settings-section-bridge")
      XCTAssertTrue(button("settings-section-display").waitForNonExistence(timeout: 8))
      try capture("filtered-settings")
      XCTAssertTrue(bridge.isHittable)
      bridge.tap()
      _ = app.scrollViews["wawona-settings-bridge"].firstMatch.waitForExistence(timeout: 6)
      try capture("bridge")
      XCTAssertTrue(bridge.isSelected)
      XCTAssertTrue(app.scrollViews["wawona-settings-bridge"].firstMatch.exists)
      let clear = field.buttons["Clear text"].firstMatch
      XCTAssertTrue(clear.isHittable)
      clear.tap()
      XCTAssertTrue(button("settings-section-display").waitForExistence(timeout: 6))
      XCTAssertTrue(bridge.isSelected)
      XCTAssertTrue(app.keyboards.firstMatch.exists)
      field.typeText("Bri")
      XCTAssertTrue(button("settings-section-display").waitForNonExistence(timeout: 6))
      let cancel = app.buttons["Cancel"].firstMatch
      let primary = app.navigationBars["Settings"].firstMatch
      XCTAssertTrue(primary.exists && cancel.exists)
      print("primary", primary.frame, "cancel", cancel.frame)
      XCTAssertLessThanOrEqual(cancel.frame.maxX, primary.frame.maxX + 1)
      XCTAssertTrue(cancel.wait(for: \.isHittable, toEqual: true, timeout: 6))
      cancel.tap()
      XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 6))
      try capture("bridge-closed")
      let socket = app.textFields["input-bridgeControlSock"].firstMatch
      let label = app.staticTexts["Control Socket"].firstMatch
      XCTAssertTrue(label.exists && socket.exists)
      do {
        XCTAssertEqual(socket.frame.midY, label.frame.midY, accuracy: 1)
      }
      XCTAssertTrue(button("settings-section-display").waitForExistence(timeout: 6))
      button("settings-section-display").tap()
      try capture("display")
      button("tab-machines").tap()
      XCTAssertTrue(north.waitForExistence(timeout: 6))
      try capture("return")
      XCTAssertTrue(north.isSelected)
      XCTAssertTrue(edit.isHittable)
    }
  }
#endif
