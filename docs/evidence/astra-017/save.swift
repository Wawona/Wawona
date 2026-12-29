#if os(iOS)
  final class Save017: XCTestCase {
    @MainActor func testPersistence() throws {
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
      func tap(_ element: XCUIElement) {
        XCTAssertTrue(element.wait(for: \.isHittable, toEqual: true, timeout: 10))
        element.tap()
      }
      let row = button("wwn.machines.row.north")
      let edit = button("inspector-edit")
      let field = app.textFields["input-pair-name"].firstMatch
      let save = button("add-save-body")
      func launch(_ expected: String) {
        app.terminate()
        device.orientation = .landscapeLeft
        app.launch()
        XCTAssertTrue(row.waitForExistence(timeout: 35))
        XCTAssertTrue(row.label.hasPrefix(expected + ","))
        tap(row)
        tap(edit)
        XCTAssertTrue(field.waitForExistence(timeout: 8))
        XCTAssertEqual(field.value as? String, expected)
      }
      launch("North")
      tap(field)
      field.typeText("|")
      XCTAssertTrue(save.wait(for: \.isEnabled, toEqual: false, timeout: 6))
      try capture("invalid")
      tap(button("edit-cancel"))
      XCTAssertTrue(row.wait(for: \.isHittable, toEqual: true, timeout: 8))
      launch("North")
      tap(field)
      field.typeText("17")
      XCTAssertEqual(field.value as? String, "North17")
      tap(save)
      XCTAssertTrue(edit.wait(for: \.isHittable, toEqual: true, timeout: 10))
      try capture("saved")
      launch("North17")
      try capture("reopened")
      tap(field)
      field.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: 2))
      XCTAssertEqual(field.value as? String, "North")
      tap(save)
      XCTAssertTrue(edit.wait(for: \.isHittable, toEqual: true, timeout: 10))
      launch("North")
      tap(button("edit-cancel"))
      XCTAssertTrue(row.wait(for: \.isHittable, toEqual: true, timeout: 10))
      try capture("restored")
    }
  }
#endif
