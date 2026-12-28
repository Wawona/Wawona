#if os(iOS)
  final class Split014: XCTestCase {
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
      func tap(_ id: String) {
        let target = button(id)
        XCTAssertTrue(target.wait(for: \.isHittable, toEqual: true, timeout: 8), id)
        target.tap()
      }
      func inspector(_ name: String, _ expected: String? = nil) throws {
        let edit = button("inspector-edit")
        let ready = edit.wait(for: \.isHittable, toEqual: true, timeout: 9)
        try capture(name)
        XCTAssertTrue(ready)
        XCTAssertFalse(app.scrollViews["wwn.client.tabs"].firstMatch.exists)
        XCTAssertFalse(button("client-tab-library").exists)
        let rows = ["north","test"].filter { button("wwn.machines.row." + $0).isSelected }
        XCTAssertEqual(rows.count, 1)
        if let expected { XCTAssertEqual(rows.first, expected) }
        XCTAssertTrue(button("inspector-stop").exists)
        XCTAssertEqual(button("inspector-start").label, "Focus")
        XCTAssertFalse(button("session-close-active").exists)
      }
      app.terminate()
      device.orientation = .portrait
      app.launch()
      XCTAssertTrue(button("machine-add").waitForExistence(timeout: 25))
      try capture("portrait")
      XCTAssertFalse(button("inspector-edit").exists)
      rotate(true)
      try inspector("rotated")
      tap("wwn.machines.row.test")
      try inspector("selected-test", "test")
      rotate(false)
      let back = app.navigationBars.buttons.firstMatch
      XCTAssertTrue(back.wait(for: \.isHittable, toEqual: true, timeout: 6))
      back.tap()
      tap("tab-settings")
      XCTAssertTrue(button("settings-section-display").waitForExistence(timeout: 8))
      rotate(true)
      let active = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'settings-section-' AND selected == YES")).firstMatch
      let selected = active.waitForExistence(timeout: 8)
      try capture("settings-rotated")
      XCTAssertTrue(selected)
      let section = String(active.identifier.dropFirst("settings-section-".count))
      XCTAssertTrue(app.scrollViews["wawona-settings-" + section].firstMatch.exists)
      tap("tab-machines")
      try inspector("restored", "test")
      for key in ["north","test"] {
        tap("wwn.machines.row." + key)
        tap("inspector-start")
        let library = button("session-library")
        let ready = library.wait(for: \.isHittable, toEqual: true, timeout: 8)
        try capture("focus-" + key)
        XCTAssertTrue(ready)
        XCTAssertTrue(button("session-close-active").isHittable)
        XCTAssertTrue(app.staticTexts[key.capitalized].firstMatch.exists)
        library.tap()
        try inspector("after-" + key, key)
      }
    }
  }
#endif
