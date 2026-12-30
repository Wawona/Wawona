#if os(iOS)
  final class ProductColumns012: XCTestCase {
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
      pinned.tap()
      try shot("pinned")
      XCTAssertTrue(pinned.isSelected)
      all.tap()
      XCTAssertTrue(all.isSelected)
      rotate(true)
      try shot("wide")
      if !row.isHittable { all.swipeUp() }
      try shot("scrolled")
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
    }
  }
#endif
