#if os(iOS)
  final class ProductNative012: XCTestCase {
    @MainActor func testColumns() throws {
      continueAfterFailure = false
      let app = XCUIApplication(bundleIdentifier: "com.aspauldingcode.wawona.exact")
      let device = XCUIDevice.shared
      let dir = URL(fileURLWithPath: ProcessInfo.processInfo.environment["WWN_RUN_DIR"]!)
      try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
      func shot(_ name: String) throws {
        try app.debugDescription.write(
          to: dir.appendingPathComponent(name + ".txt"), atomically: true, encoding: .utf8)
        try XCUIScreen.main.screenshot().pngRepresentation.write(
          to: dir.appendingPathComponent(name + ".png"))
      }
      func rotate(_ wide: Bool) {
        device.orientation = wide ? .landscapeLeft : .portrait
        let axis = NSPredicate { element, _ in
          guard let frame = (element as? XCUIElement)?.frame else { return false }
          return !frame.isEmpty && (frame.width > frame.height) == wide
        }
        let layout = XCTNSPredicateExpectation(predicate: axis, object: app.windows.firstMatch)
        XCTAssertEqual(XCTWaiter.wait(for: [layout], timeout: 18), .completed)
      }
      defer { device.orientation = .portrait }
      device.orientation = .portrait
      app.launch()
      let row = app.buttons["wwn.machines.row.north"].firstMatch
      let edit = app.buttons["inspector-edit"].firstMatch
      let search = app.searchFields.firstMatch
      let pinned = app.buttons["scope-pinned"].firstMatch
      let all = app.buttons["scope-all"].firstMatch
      _ = row.waitForExistence(timeout: 45)
      try shot("portrait")
      XCTAssertTrue(row.exists)
      let menu = app.buttons["machine-options"].firstMatch
      XCTAssertTrue(menu.isHittable)
      XCTAssertGreaterThanOrEqual(menu.frame.height, 44)
      XCTAssertLessThanOrEqual(pinned.frame.maxX, menu.frame.minX + 1)
      pinned.tap()
      try shot("pinned")
      XCTAssertTrue(pinned.isSelected)
      all.tap()
      XCTAssertTrue(all.isSelected)
      rotate(true)
      try shot("wide")
      XCTAssertGreaterThanOrEqual(row.frame.height, 44)
      XCTAssertLessThanOrEqual(row.frame.maxY, app.windows.firstMatch.frame.maxY)
      XCTAssertLessThanOrEqual(pinned.frame.maxX, menu.frame.minX + 1)
      XCTAssertTrue(row.isHittable)
      row.tap()
      _ = edit.waitForExistence(timeout: 12)
      try shot("selected")
      XCTAssertTrue(edit.isHittable)
      XCTAssertTrue(row.isHittable)
      XCTAssertLessThanOrEqual(row.frame.maxX, edit.frame.minX)
      XCTAssertTrue(search.exists)
      XCTAssertLessThanOrEqual(search.frame.maxX, edit.frame.minX)
      rotate(false)
      try shot("restored")
      XCTAssertTrue(edit.isHittable)
      rotate(true)
      try shot("roundtrip")
      XCTAssertTrue(row.isHittable && edit.isHittable)
      let nav = app.navigationBars.containing(.button, identifier: "inspector-edit").firstMatch
      XCTAssertTrue(nav.exists)
      XCTAssertTrue(row.isSelected)
      let pin = nav.buttons["inspector-pin"].firstMatch
      XCTAssertTrue(pin.isHittable)
      pin.tap()
      let unpin = app.buttons["Unpin machine"].firstMatch
      _ = unpin.waitForExistence(timeout: 6)
      try shot("pin-selected")
      XCTAssertTrue(unpin.isHittable)
      unpin.tap()
      XCTAssertTrue(pin.waitForExistence(timeout: 8))
      edit.tap()
      _ = app.textFields["input-pair-name"].firstMatch.waitForExistence(timeout: 8)
      try shot("edit")
      XCTAssertTrue(app.textFields["input-pair-name"].firstMatch.exists)
    }
    @MainActor func testMenu() throws {
      continueAfterFailure = false
      let app = XCUIApplication(bundleIdentifier: "com.aspauldingcode.wawona.exact")
      let device = XCUIDevice.shared
      let dir = URL(fileURLWithPath: ProcessInfo.processInfo.environment["WWN_RUN_DIR"]!)
      try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
      func shot(_ name: String) throws {
        try app.debugDescription.write(
          to: dir.appendingPathComponent(name + ".txt"), atomically: true, encoding: .utf8)
        try XCUIScreen.main.screenshot().pngRepresentation.write(
          to: dir.appendingPathComponent(name + ".png"))
      }

      device.orientation = .portrait
      app.launch()
      let menu = app.buttons["machine-options"].firstMatch
      XCTAssertTrue(menu.waitForExistence(timeout: 45))
      menu.tap()
      let descending = app.descendants(matching: .any).matching(
        NSPredicate(format: "label == %@", "Descending")
      ).firstMatch
      _ = descending.waitForExistence(timeout: 8)
      try shot("options")
      XCTAssertTrue(descending.isHittable)
      descending.tap()
      XCTAssertTrue(descending.waitForNonExistence(timeout: 8))
      menu.tap()
      let ascending = app.descendants(matching: .any).matching(
        NSPredicate(format: "label == %@", "Ascending")
      ).firstMatch
      XCTAssertTrue(ascending.waitForExistence(timeout: 8))
      try shot("descending")
      ascending.tap()
      XCTAssertTrue(ascending.waitForNonExistence(timeout: 8))
    }
    @MainActor func testSettings() throws {
      continueAfterFailure = false
      let app = XCUIApplication(bundleIdentifier: "com.aspauldingcode.wawona.exact")
      let device = XCUIDevice.shared
      let dir = URL(fileURLWithPath: ProcessInfo.processInfo.environment["WWN_RUN_DIR"]!)
      try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
      func shot(_ name: String) throws {
        try app.debugDescription.write(
          to: dir.appendingPathComponent(name + ".txt"), atomically: true, encoding: .utf8)
        try XCUIScreen.main.screenshot().pngRepresentation.write(
          to: dir.appendingPathComponent(name + ".png"))
      }

      device.orientation = .portrait
      defer { device.orientation = .portrait }
      app.launch()
      let settings = app.buttons["tab-settings"].firstMatch
      XCTAssertTrue(settings.waitForExistence(timeout: 45))
      settings.tap()
      let bridge = app.buttons["settings-section-bridge"].firstMatch
      XCTAssertTrue(bridge.waitForExistence(timeout: 12))
      try shot("settings")
      let width = bridge.frame.width
      let screen = app.windows.firstMatch.frame.width
      device.orientation = .landscapeLeft
      XCTAssertTrue(bridge.waitForExistence(timeout: 12))
      try shot("settings-wide")
      let viewport = app.scrollViews["wawona-settings"].firstMatch
      for _ in 0..<3 where !bridge.isHittable {
        viewport.coordinate(withNormalizedOffset: CGVector(dx: 0.36, dy: 0.7))
          .press(
            forDuration: 0.05,
            thenDragTo:
              viewport.coordinate(withNormalizedOffset: CGVector(dx: 0.36, dy: 0.18)))
      }
      try shot("settings-scrolled")
      XCTAssertTrue(bridge.isHittable)
      bridge.tap()
      _ = app.navigationBars["Bridge"].firstMatch.waitForExistence(timeout: 6)
      try shot("bridge")
      XCTAssertGreaterThan(width, screen * 0.7)
    }
  }
#endif
