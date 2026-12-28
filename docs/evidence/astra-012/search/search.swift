#if os(iOS)
  final class Search9: XCTestCase {
    @MainActor func testSearch() throws {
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
      device.orientation = .portrait
      app.activate()
      rotate(false)
      let add = button("machine-add")
      XCTAssertTrue(add.waitForExistence(timeout: 10))
      let search = button("tab-search")
      XCTAssertTrue(button("wwn.machines.row.test").waitForExistence(timeout: 8))
      XCTAssertTrue(app.navigationBars["Machines"].staticTexts["Machines"].waitForExistence(timeout: 5))
      try capture("portrait")
      XCTAssertTrue(search.waitForExistence(timeout: 5))
      search.tap()
      let keyboard = app.keyboards.firstMatch
      let open = keyboard.waitForExistence(timeout: 6)
      try capture("open")
      XCTAssertTrue(open)
      let field = app.searchFields.firstMatch
      XCTAssertTrue(field.exists)
      field.typeText("Test")
      let second = button("wwn.machines.row.north")
      let filtered = second.waitForNonExistence(timeout: 5)
      try capture("filtered")
      XCTAssertTrue(filtered)
      XCTAssertTrue(button("wwn.machines.row.test").isHittable)
      let cancel = app.buttons.matching(NSPredicate(format: "label IN %@", ["Cancel", "Close", "Dismiss Search"])).firstMatch
      XCTAssertTrue(cancel.waitForExistence(timeout: 4))
      cancel.tap()
      XCTAssertTrue(keyboard.waitForNonExistence(timeout: 6))
      try capture("cancelled")
      XCTAssertTrue(second.waitForExistence(timeout: 6))
      XCTAssertTrue(button("tab-machines").isSelected)
      rotate(true)
      let sidebar = app.searchFields.firstMatch.waitForExistence(timeout: 6)
      try capture("landscape")
      XCTAssertTrue(sidebar)
      XCTAssertTrue(app.searchFields.firstMatch.isHittable)
      button("wwn.machines.row.test").tap()
      XCTAssertTrue(button("inspector-edit").waitForExistence(timeout: 6))
      try capture("selected")
      rotate(false)
      try capture("detail")
      app.navigationBars.buttons.firstMatch.tap()
      try capture("back")
      XCTAssertTrue(add.isHittable)
    }
  }
#endif
