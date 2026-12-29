#if os(iOS)
  final class Clearance020: XCTestCase {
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
      func settledRail(_ selection: XCUIElement) {
        let ready = NSPredicate { obj,_ in
          guard let action = obj as? XCUIElement, action.exists,
            selection.exists, selection.isHittable, selection.isSelected else { return false }
          return action.frame.minX < 284 && selection.frame.maxX <= action.frame.minX
        }
        XCTAssertEqual(XCTWaiter.wait(for:[XCTNSPredicateExpectation(
          predicate: ready, object: button("inspector-start"))], timeout:10),.completed)
      }
      func checkGlobal() {
        XCTAssertEqual(app.buttons.matching(identifier:"machine-add").count,1)
        XCTAssertEqual(app.buttons.matching(identifier:"tab-settings").count,1)
        XCTAssertFalse(app.buttons["Hide Sidebar"].exists)
        XCTAssertTrue(add.isHittable && gear.isHittable)
        XCTAssertGreaterThanOrEqual(add.frame.minX,62)
        XCTAssertLessThan(add.frame.maxX,button("inspector-start").frame.minX)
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
      try capture("initial")
      checkGlobal()
      XCTAssertTrue(collapse.isHittable)
      let origin = button("inspector-start").frame.minX
      XCTAssertTrue(field.isHittable)
      tap(other)
      setPin(false)
      tap(north)
      setPin(false)
      try capture("full")
      tap(collapse)
      _ = expand.waitForExistence(timeout:6)
      settledRail(north)
      try capture("zero")
      XCTAssertTrue(expand.isHittable)
      XCTAssertLessThan(button("inspector-start").frame.minX, origin-100)
      checkGlobal()
      selected(north,"North")
      XCTAssertFalse(other.exists)
      XCTAssertFalse(field.exists && field.frame.width > 100)
      XCTAssertGreaterThanOrEqual(north.frame.height,44)
      XCTAssertGreaterThanOrEqual(north.frame.width,44)
      setPin(true)
      settledRail(north)
      try capture("one")
      tap(expand)
      XCTAssertTrue(field.wait(for: \.isHittable, toEqual:true,timeout:8))
      tap(other)
      tap(collapse)
      settledRail(other)
      try capture("unpinned")
      selected(other,"Test")
      XCTAssertTrue(north.isHittable)
      setPin(true)
      settledRail(other)
      try capture("two")
      tap(north)
      selected(north,"North")
      settledRail(north)
      try capture("selected")
      checkGlobal()
      tap(gear)
      XCTAssertTrue(button("tab-machines").waitForExistence(timeout:8))
      XCTAssertEqual(button("tab-machines").label,"Done")
      try capture("settings")
      tap(button("tab-machines"))
      settledRail(north)
      try capture("returned")
      selected(north,"North")
      let magnifier = app.buttons.matching(NSPredicate(
        format:"label IN %@",["Search","Search machines"])).firstMatch
      let trigger = magnifier.exists ? magnifier : field
      XCTAssertTrue(trigger.wait(for: \.isHittable, toEqual:true,timeout:8))
      XCTAssertGreaterThan(trigger.frame.midY,app.windows.firstMatch.frame.midY)
      XCTAssertLessThan(trigger.frame.midX,button("inspector-start").frame.minX)
      tap(trigger)
      let keyboard = app.keyboards.firstMatch.waitForExistence(timeout:8)
      try capture("autofocus")
      XCTAssertTrue(keyboard)
      XCTAssertTrue(field.wait(for: \.isHittable, toEqual:true,timeout:8))
      field.typeText("North")
      try capture("search")
      XCTAssertLessThan(field.frame.maxY, app.keyboards.firstMatch.frame.minY)
      tap(field.buttons["Clear text"].firstMatch)
      tap(app.buttons.matching(NSPredicate(format:"label IN %@",["Cancel","close","Close"])).firstMatch)
      XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout:8))
      tap(collapse)
      rotate(false)
      try capture("portrait")
      XCTAssertEqual(app.tabBars.count,1)
      XCTAssertTrue(button("tab-search").exists)
      XCTAssertFalse(expand.exists)
      rotate(true)
      XCTAssertTrue(expand.waitForExistence(timeout:8))
      settledRail(north)
      try capture("rotated")
      selected(north,"North")
      setPin(false)
      tap(other)
      setPin(false)
      tap(expand)
      tap(north)
      try capture("restored")
      selected(north,"North")
      rotate(false)
      tap(button("BackButton"))
      XCTAssertTrue(north.waitForExistence(timeout:8))
      XCTAssertEqual(app.tabBars.count,1)
      XCTAssertTrue(add.isHittable)
      try capture("back")
    }
  }
#endif
