#if os(iOS)
  final class Accent014: XCTestCase {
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
      let wide = ProcessInfo.processInfo.environment["WWN_PROFILE"] != "compact"
      app.terminate()
      device.orientation = wide ? .landscapeLeft : .portrait
      app.launch()
      let settings = button("tab-settings")
      XCTAssertTrue(settings.wait(for: \.isHittable, toEqual: true, timeout: 25))
      settings.tap()
      for key in ["display", "input", "graphics", "bridge", "about", "display"] {
        let entry = button("settings-section-" + key)
        let list = app.scrollViews["wawona-settings"].firstMatch
        XCTAssertTrue(entry.waitForExistence(timeout: 10))
        for _ in 0..<4 {
          if entry.isHittable && entry.frame.midY < list.frame.maxY { break }
          if key == "display" { list.swipeDown() } else { list.swipeUp() }
        }
        XCTAssertTrue(entry.isHittable)
        entry.tap()
        let pane = app.scrollViews["wawona-settings-" + key].firstMatch
        XCTAssertTrue(pane.waitForExistence(timeout: 10))
        if wide { XCTAssertTrue(entry.isSelected) }
        let name = key == "display" && FileManager.default.fileExists(atPath: out.appendingPathComponent("display.png").path) ? "return" : key
        try capture(name)
        if key == "about" {
          let picker = button("select-logLevel")
          XCTAssertTrue(picker.isHittable)
          picker.tap()
          try capture("menu")
          let info = app.buttons["Info"].firstMatch
          XCTAssertTrue(info.wait(for: \.isHittable, toEqual: true, timeout: 5))
          info.tap()
          XCTAssertTrue(picker.wait(for: \.isHittable, toEqual: true, timeout: 6))
        }
        if !wide {
          let back = app.navigationBars.buttons.firstMatch
          XCTAssertTrue(back.isHittable)
          back.tap()
        }
      }
      button("tab-machines").tap()
      XCTAssertTrue(button("machine-add").waitForExistence(timeout: 10))
      try capture("machines")
    }
  }
#endif
