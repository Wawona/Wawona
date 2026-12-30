#if os(iOS)
  final class Adaptive013: XCTestCase {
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
        let search = wide ? app.searchFields.firstMatch : button("tab-search")
        _ = search.waitForExistence(timeout: 12)
        try capture(name)
        XCTAssertTrue(search.wait(for: \.isHittable, toEqual: true, timeout: 6))
        XCTAssertTrue(button("wwn.machines.row.north").isHittable)
        if wide {
          XCTAssertLessThan(search.frame.maxX, app.windows.firstMatch.frame.width * 0.55)
        }
      }
      app.terminate()
      device.orientation = .landscapeLeft
      let add = button("machine-add")
      app.launch()
      _ = add.waitForExistence(timeout: 25)
      try library("cold", true)
      XCTAssertTrue(button("client-tab-north-client").exists)
      XCTAssertTrue(button("client-tab-test-client").exists)
      let tabs = app.tabBars.firstMatch
      let machineList = app.scrollViews["wawona-machines"].firstMatch
      let testMachine = button("wwn.machines.row.test")
      if testMachine.frame.maxY > tabs.frame.minY || !testMachine.isHittable {
        machineList.swipeUp()
      }
      try capture("machines-end")
      XCTAssertTrue(testMachine.isHittable)
      XCTAssertLessThanOrEqual(testMachine.frame.maxY, tabs.frame.minY + 0.5)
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
      continueAfterFailure = true
      let bar = app.tabBars.firstMatch
      XCTAssertTrue(bar.exists)
      let floor = bar.frame.minY
      let settingsField = app.searchFields["settings-search"].firstMatch
      XCTAssertTrue(settingsField.isHittable)
      XCTAssertTrue(section.isSelected)
      let last = app.switches["switch-multipleClients"].firstMatch
      let nested = app.switches["switch-nestedCompositors"].firstMatch
      let end = button("settings-section-dependencies")
      let sidebar = app.scrollViews["wawona-settings"].firstMatch
      func reveal(_ row: XCUIElement, in scroll: XCUIElement) {
        for _ in 0..<3 {
          if row.frame.maxY <= floor && row.isHittable { break }
          scroll.swipeUp()
        }
        print("edge", row.identifier, row.frame, "tab top", floor)
        XCTAssertLessThanOrEqual(row.frame.maxY, floor)
        XCTAssertTrue(row.isHittable)
      }
      print("scroll frames", sidebar.frame, display.frame, "bar", bar.frame)
      for scroll in [sidebar, display] {
        XCTAssertEqual(scroll.frame.maxY, floor, accuracy: 1)
      }
      reveal(last, in: display)
      XCTAssertTrue(nested.isHittable)
      XCTAssertLessThanOrEqual(nested.frame.maxY, floor)
      reveal(end, in: sidebar)
      try capture("scrolled")
      continueAfterFailure = false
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
      continueAfterFailure = true
      try library("portrait-back", false)
      button("tab-search").tap()
      XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 6))
      try capture("reopened")
      XCTAssertTrue(button("Close").wait(for: \.isHittable, toEqual: true, timeout: 6))
      button("Close").tap()
      XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 6))
      XCTAssertTrue(button("tab-machines").isSelected)
      try capture("closed")
    }
  }
#endif
