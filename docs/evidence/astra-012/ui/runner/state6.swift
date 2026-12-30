#if os(iOS)
  final class LibraryReturn012: XCTestCase {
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
      func library(_ name: String, _ wide: Bool) throws {
        let search = app.searchFields.firstMatch
        _ = search.waitForExistence(timeout: 12)
        try capture(name)
        XCTAssertTrue(search.isHittable)
        XCTAssertTrue(button("wwn.machines.row.north").isHittable)
        if wide {
          XCTAssertLessThan(search.frame.maxX, app.windows.firstMatch.frame.width * 0.55)
        }
      }
      app.activate()
      let add = button("machine-add")
      let back = button("client-tab-library")
      if back.waitForExistence(timeout: 3) && !add.exists { back.tap() }
      let dismiss = app.buttons["Dismiss"].firstMatch
      if dismiss.exists && dismiss.isHittable { dismiss.tap() }
      _ = add.waitForExistence(timeout: 15)
      try capture("initial")
      if !add.isHittable && app.navigationBars.buttons.firstMatch.isHittable {
        app.navigationBars.buttons.firstMatch.tap()
      }
      XCTAssertTrue(add.waitForExistence(timeout: 8))
      if !button("wwn.machines.row.test").exists {
        add.tap()
        let input = app.textFields["input-pair-name"].firstMatch
        XCTAssertTrue(input.waitForExistence(timeout: 8))
        input.tap()
        input.typeText("Test")
        button("add-save").tap()
        XCTAssertTrue(button("wwn.machines.row.test").waitForExistence(timeout: 12))
      }
      rotate(true)
      try library("two-machines", true)
      for key in ["north", "test"] {
        if button("client-tab-" + key + "-client").exists { continue }
        let row = button("wwn.machines.row." + key)
        if !row.isHittable || row.frame.maxY > app.windows.firstMatch.frame.height - 40 {
          let list = app.scrollViews["wawona-machines"].firstMatch
          list.coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.65)).press(
            forDuration: 0.06,
            thenDragTo: list.coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.26)))
          try capture("scrolled-" + key)
        }
        row.tap()
        let action = button("inspector-start")
        _ = action.waitForExistence(timeout: 12)
        try capture("tap-" + key)
        XCTAssertTrue(action.exists)
        try capture("detail-" + key)
        let tab = button("client-tab-" + key + "-client")
        if !tab.exists {
          action.tap()
          XCTAssertTrue(back.waitForExistence(timeout: 12))
          try capture("active-" + key)
          back.tap()
        }
        try library("return-" + key, true)
      }
      rotate(false)
      try library("portrait", false)
      rotate(true)
      try library("rotated", true)
      app.terminate()
      app.launch()
      _ = add.waitForExistence(timeout: 25)
      try library("cold", true)
      XCTAssertTrue(button("client-tab-north-client").exists)
      XCTAssertTrue(button("client-tab-test-client").exists)
      button("tab-settings").tap()
      XCTAssertTrue(button("settings-section-display").waitForExistence(timeout: 10))
      try capture("settings")
      button("settings-section-display").tap()
      let display = app.scrollViews["wawona-settings-display"].firstMatch
      _ = display.waitForExistence(timeout: 12)
      try capture("display")
      let section = button("settings-section-display")
      XCTAssertTrue(section.isHittable)
      XCTAssertTrue(display.exists)
      XCTAssertLessThanOrEqual(section.frame.maxX, display.frame.minX + 1)
      button("tab-machines").tap()
      try library("returned-from-settings", true)
      let north = button("wwn.machines.row.north")
      north.tap()
      let edit = button("inspector-edit")
      _ = edit.waitForExistence(timeout: 12)
      try capture("north-selected")
      XCTAssertTrue(north.isSelected)
      XCTAssertTrue(
        app.navigationBars.containing(.button, identifier: "inspector-edit").firstMatch.exists)
      XCTAssertTrue(edit.isHittable)
      rotate(false)
      try capture("detail-portrait")
      let systemBack = app.navigationBars.buttons.firstMatch
      XCTAssertTrue(systemBack.isHittable)
      systemBack.tap()
      try library("portrait-back", false)
    }
  }
#endif
