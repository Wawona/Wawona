#if os(iOS)
  final class Interaction021: XCTestCase {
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
      func button(_ id: String) -> XCUIElement { app.descendants(matching:.any).matching(identifier:id).firstMatch }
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
      func exercise(_ key:String, _ query:String, _ row:String, _ detail:XCUIElement) throws {
        let field = app.searchFields[key + "-search"].firstMatch
        XCTAssertTrue(field.wait(for: \.isHittable, toEqual:true, timeout:15))
        XCTAssertTrue(detail.waitForExistence(timeout:10))
        try capture(key + "-rest")
        XCTAssertTrue(button(row).isSelected)
        XCTAssertGreaterThan(field.frame.minY, app.windows.firstMatch.frame.midY)
        XCTAssertEqual(app.searchFields.count, 1)
        XCTAssertEqual(app.tabBars.count, 0)
        let destination = key == "machines" ? "tab-settings" : "tab-machines"
        XCTAssertTrue(button(destination).isHittable)
        XCTAssertEqual(button(destination).label, key == "machines" ? "Settings" : "Done")
        let window = app.windows.firstMatch.frame
        let toggle = button(key == "machines" ? "sidebar-collapse" : "Hide Sidebar")
        XCTAssertTrue(toggle.isHittable)
        XCTAssertLessThan(toggle.frame.maxX,window.midX)
        XCTAssertGreaterThan(button(destination).frame.minX,window.maxX - 110)
        XCTAssertTrue(app.navigationBars[key == "machines" ? "Machines" : "Settings"].buttons[destination].exists == false)
        XCTAssertGreaterThan(field.frame.midY, 338)
        if key == "machines" {
          let add = button("machine-add")
          XCTAssertTrue(add.isHittable)
          XCTAssertLessThan(add.frame.minX, window.midX)
          XCTAssertLessThan(add.frame.maxX,toggle.frame.minX)
          XCTAssertGreaterThan(button("inspector-pin").frame.minX,window.midX)
          XCTAssertTrue(app.navigationBars["Machines"].buttons["machine-add"].exists)
          XCTAssertEqual(app.buttons.matching(identifier:"machine-add").count,1)
          XCTAssertLessThan(add.frame.maxX,button("tab-settings").frame.midX)
          XCTAssertLessThan(add.frame.maxY,field.frame.minY)
          XCTAssertEqual(add.frame.midY,button("tab-settings").frame.midY,accuracy: 3)
        }
        tap(field)
        let keyboard = app.keyboards.firstMatch
        let presented = keyboard.waitForExistence(timeout:6)
        try capture(key + "-active")
        XCTAssertTrue(presented)
        field.typeText(query)
        let absent = key == "machines" ? "wwn.machines.row.test" : "settings-section-input"
        let filtered = button(absent).waitForNonExistence(timeout: 4)
        print("Filtered", key, filtered)
        XCTAssertTrue(filtered)
        let minimum = app.windows.firstMatch.frame.width / 2
        let expanded = NSPredicate { obj,_ in
          guard let element = obj as? XCUIElement else { return false }
          return element.exists && element.frame.width > minimum
        }
        let result = XCTWaiter.wait(for:[XCTNSPredicateExpectation(predicate: expanded, object: field)], timeout: 8)
        try capture(key + "-typed")
        XCTAssertEqual(result, .completed)
        XCTAssertLessThan(field.frame.maxY,keyboard.frame.minY)
        XCTAssertTrue(button(row).waitForExistence(timeout:6))
        XCTAssertTrue(button(row).isSelected)
        XCTAssertTrue(detail.exists)
        XCTAssertTrue(field.buttons["Clear text"].firstMatch.isHittable)
        let close = app.buttons.matching(NSPredicate(format: "label IN %@", ["Cancel", "close", "Close"])).firstMatch
        if key == "machines" {
          field.typeText("zzz")
          let empty = button(row).waitForNonExistence(timeout: 6)
          try capture("empty")
          XCTAssertTrue(empty)
          XCTAssertEqual(app.buttons.matching(identifier: "machine-add").count,1)
          XCTAssertTrue(button("tab-settings").exists)
          XCTAssertTrue(detail.exists)
        }
        tap(close)
        XCTAssertTrue(keyboard.waitForNonExistence(timeout:8))
        if key == "machines" {
          try capture("dismissed")
          XCTAssertEqual(app.buttons.matching(identifier:"machine-add").count,1)
          XCTAssertTrue(button("machine-add").isHittable)
        }
        XCTAssertTrue(button(row).isSelected)
        XCTAssertTrue(detail.exists)
        try capture(key + "-closed")
        XCTAssertTrue(button(absent).waitForExistence(timeout:5))
      }
      app.terminate()
      device.orientation = .landscapeLeft
      app.launch()
      let north = "wwn.machines.row.north"
      XCTAssertTrue(button(north).waitForExistence(timeout:35))
      if !button(north).isSelected { tap(button(north)) }
      try exercise("machines","North",north,button("inspector-edit"))
      XCTAssertTrue(button("machine-add").isHittable)
      tap(button("machine-add"))
      XCTAssertTrue(button("add-cancel").waitForExistence(timeout: 8))
      try capture("landscape-add")
      tap(button("add-cancel"))
      XCTAssertTrue(button("inspector-edit").wait(for: \.isHittable, toEqual: true, timeout: 8))
      XCTAssertTrue(button(north).isSelected)
      let pin = button("inspector-pin")
      if pin.label == "Unpin machine" {
        tap(pin)
        XCTAssertTrue(pin.wait(for: \.label, toEqual: "Pin machine", timeout: 8))
      }
      tap(pin)
      XCTAssertTrue(pin.wait(for: \.label, toEqual: "Unpin machine", timeout: 8))
      tap(button("scope-pinned"))
      try capture("pinned")
      XCTAssertTrue(button(north).isSelected)
      XCTAssertTrue(button("wwn.machines.row.test").waitForNonExistence(timeout:5))
      tap(button("scope-all"))
      XCTAssertTrue(button("wwn.machines.row.test").waitForExistence(timeout:5))
      tap(button("tab-settings"))
      tap(button("settings-section-display"))
      try exercise("settings","Disp","settings-section-display",app.scrollViews["wawona-settings-display"].firstMatch)
      tap(button("tab-machines"))
      XCTAssertTrue(pin.wait(for: \.label, toEqual: "Unpin machine", timeout: 8))
      XCTAssertTrue(button(north).isSelected)
      tap(pin)
      XCTAssertTrue(pin.wait(for: \.label, toEqual: "Pin machine", timeout: 8))
      rotate(false)
      try capture("portrait")
      XCTAssertEqual(app.tabBars.count,1)
      XCTAssertTrue(button("tab-settings").isHittable)
      rotate(true)
      XCTAssertTrue(button(north).waitForExistence(timeout:8))
      XCTAssertTrue(button(north).isSelected)
      try capture("rotated")
      let search = app.searchFields["machines-search"].firstMatch
      XCTAssertTrue(search.isHittable)
      XCTAssertGreaterThan(search.frame.minY, app.windows.firstMatch.frame.midY)
      XCTAssertEqual(button("machine-add").frame.midY,button("tab-settings").frame.midY,accuracy: 3)
      rotate(false)
      try capture("before-back")
      tap(button("BackButton"))
      let restored = button(north).waitForExistence(timeout: 8)
      try capture("back")
      XCTAssertTrue(restored)
      XCTAssertTrue(button("machine-add").wait(for: \.isHittable, toEqual: true, timeout: 8))
      XCTAssertTrue(button("tab-search").isHittable)
      try capture("library")
      XCTAssertTrue(button(north).isHittable)
      tap(button("machine-add"))
      XCTAssertTrue(button("add-cancel").waitForExistence(timeout: 8))
      try capture("add")
      func verifyEditor(_ title: String, _ cancel: String, _ save: String) {
        let bar = app.navigationBars[title].firstMatch
        XCTAssertTrue(bar.waitForExistence(timeout: 5))
        XCTAssertTrue(bar.buttons[cancel].isHittable)
        XCTAssertTrue(bar.buttons[save].exists)
        XCTAssertEqual(app.buttons.matching(identifier: cancel).count, 1)
        XCTAssertEqual(app.buttons.matching(NSPredicate(format: "label == 'Cancel'")).count, 1)
        XCTAssertLessThan(bar.buttons[cancel].frame.midX,bar.buttons[save].frame.midX)
        XCTAssertFalse(app.buttons["BackButton"].exists)
        tap(bar.buttons[cancel])
      }
      verifyEditor("Add Machine","add-cancel","add-save")
      XCTAssertTrue(button(north).wait(for: \.isHittable, toEqual: true, timeout: 8))
      tap(button(north))
      tap(button("inspector-edit"))
      XCTAssertTrue(button("edit-cancel").waitForExistence(timeout: 8))
      try capture("edit")
      verifyEditor("Edit Machine","edit-cancel","add-save-body")
      XCTAssertTrue(button("inspector-edit").wait(for: \.isHittable, toEqual: true, timeout: 8))
    }
  }
#endif
