#if os(iOS)
  final class Probe019: XCTestCase {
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
      let north = button("wwn.machines.row.north")
      let other = button("wwn.machines.row.test")
      let pin = button("inspector-pin")
      let add = button("machine-add")
      let gear = button("tab-settings")
      let collapse = button("sidebar-collapse")
      let expand = button("sidebar-expand")
      let field = app.searchFields["machines-search"].firstMatch
      func checkGlobal() {
        XCTAssertEqual(app.buttons.matching(identifier:"machine-add").count,1)
        XCTAssertEqual(app.buttons.matching(identifier:"tab-settings").count,1)
        XCTAssertFalse(app.buttons["Hide Sidebar"].exists)
        XCTAssertTrue(add.isHittable && gear.isHittable)
        XCTAssertGreaterThan(add.frame.minX,app.windows.firstMatch.frame.midX)
        XCTAssertLessThan(add.frame.maxX, gear.frame.minX)
        XCTAssertEqual(app.tabBars.count,0)
      }
      func selected(_ row:XCUIElement,_ name:String) {
        XCTAssertTrue(row.wait(for: \.isSelected, toEqual:true,timeout:8))
        XCTAssertTrue(row.label.hasPrefix(name))
        XCTAssertTrue(app.navigationBars[name].waitForExistence(timeout:6))
        XCTAssertTrue(button("inspector-edit").isHittable)
      }
      func setPin(_ value:Bool) {
        let target = value ? "Unpin machine" : "Pin machine"
        XCTAssertTrue(pin.wait(for: \.isHittable, toEqual:true,timeout:8))
        if pin.label != target { tap(pin) }
        XCTAssertTrue(pin.wait(for: \.label, toEqual: target, timeout: 10))
      }
      app.terminate()
      device.orientation = .landscapeLeft
      app.launch()
      XCTAssertTrue(north.waitForExistence(timeout:35))
      if !north.isSelected { tap(north) }
      tap(collapse)
      XCTAssertTrue(expand.waitForExistence(timeout:8))
      try capture("probe")
      let done = NSPredicate { _,_ in FileManager.default.fileExists(atPath: out.appendingPathComponent("done").path) }
      XCTAssertEqual(XCTWaiter.wait(for:[XCTNSPredicateExpectation(predicate: done, object:nil)],timeout:100),.completed)
      try capture("settled")
      tap(expand)
    }
  }
#endif
