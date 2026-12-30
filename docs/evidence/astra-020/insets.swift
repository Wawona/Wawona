#if os(iOS)
  final class Insets019: XCTestCase {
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
      func tap(_ element: XCUIElement) {
        XCTAssertTrue(element.wait(for: \.isHittable, toEqual:true, timeout:8))
        element.tap()
      }
      app.terminate()
      device.orientation = .landscapeLeft
      app.launch()
      let gear = button("tab-settings")
      XCTAssertTrue(gear.waitForExistence(timeout:35))
      tap(gear)
      let field = app.searchFields["settings-search"].firstMatch
      let last = button("settings-section-dependencies")
      let list = app.scrollViews["wawona-settings"].firstMatch
      XCTAssertTrue(field.wait(for: \.isHittable,toEqual:true,timeout:12))
      XCTAssertTrue(last.waitForExistence(timeout:6))
      func scrollToEnd() {
        let start = list.coordinate(withNormalizedOffset: CGVector(dx:0.55,dy:0.68))
        let end = list.coordinate(withNormalizedOffset: CGVector(dx:0.55,dy:0.09))
        for _ in 0..<3 {
          if last.frame.maxY <= field.frame.minY - 4 { break }
          start.press(forDuration:0.08,thenDragTo:end)
        }
      }
      try capture("top")
      scrollToEnd()
      try capture("end")
      let gap = field.frame.minY - last.frame.maxY
      let target = last.isHittable
      tap(field)
      XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout:8))
      field.typeText("Dependen")
      XCTAssertTrue(last.waitForExistence(timeout:6))
      try capture("active")
      let visible = last.frame.maxY <= field.frame.minY
      tap(field.buttons["Clear text"].firstMatch)
      tap(app.buttons.matching(NSPredicate(format:"label IN %@",["Cancel","close","Close"])).firstMatch)
      XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout:8))
      scrollToEnd()
      try capture("closed")
      let after = field.frame.minY - last.frame.maxY
      if last.isHittable {
        tap(last)
        try capture("selected")
        XCTAssertTrue(last.isSelected)
      }
      XCTAssertGreaterThanOrEqual(gap,4)
      XCTAssertTrue(target)
      XCTAssertTrue(visible)
      XCTAssertGreaterThanOrEqual(after,4)
    }
  }
#endif
