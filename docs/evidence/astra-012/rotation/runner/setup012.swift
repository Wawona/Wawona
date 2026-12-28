final class CatalogSetup: XCTestCase {
  @MainActor func testCreateRemote() throws {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "com.aspauldingcode.wawona.exact")
    let dir = URL(fileURLWithPath: ProcessInfo.processInfo.environment["WWN_RUN_DIR"]!)
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    func shot(_ name: String) throws {
      try app.debugDescription.write(
        to: dir.appendingPathComponent(name + ".txt"), atomically: true, encoding: .utf8)
      try XCUIScreen.main.screenshot().pngRepresentation.write(
        to: dir.appendingPathComponent(name + ".png"))
    }
    XCUIDevice.shared.orientation = .portrait
    app.launch()
    let add = app.buttons["machine-add"].firstMatch
    _ = add.waitForExistence(timeout: 45)
    try shot("machines")
    XCTAssertTrue(add.isHittable)
    add.tap()
    let input = app.textFields["input-pair-name"].firstMatch
    _ = input.waitForExistence(timeout: 6)
    try shot("add")
    input.tap()
    input.typeText("North")
    let tag = app.textFields["input-pair-tag"].firstMatch
    tag.tap()
    tag.typeText("Work")
    try shot("named")
    app.buttons["add-save"].firstMatch.tap()
    _ = app.buttons["machine-add"].firstMatch.waitForExistence(timeout: 8)
    try shot("saved")
  }
}
