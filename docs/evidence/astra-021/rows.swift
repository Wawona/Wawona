#if os(iOS)
final class Rows021: XCTestCase {
  @MainActor func testRows() throws {
    continueAfterFailure = false
    let out = URL(fileURLWithPath: ProcessInfo.processInfo.environment["WWN_RUN_DIR"]!)
    try FileManager.default.createDirectory(at: out, withIntermediateDirectories: true)
    let app = XCUIApplication(bundleIdentifier:"com.aspauldingcode.wawona.exact")
    let stock = XCUIApplication(bundleIdentifier:"com.apple.Preferences")
    let device = XCUIDevice.shared
    func capture(_ name:String, _ target:XCUIApplication, wide:Bool) throws {
      let window = target.windows.firstMatch
      let size = NSPredicate { obj,_ in
        guard let f = (obj as? XCUIElement)?.frame else {return false}
        return !f.isEmpty && (f.width > f.height) == wide
      }
      XCTAssertEqual(XCTWaiter.wait(for:[XCTNSPredicateExpectation(predicate:size,object:window)],timeout:20),.completed)
      try target.debugDescription.write(to:out.appendingPathComponent(name+".txt"),atomically:true,encoding:.utf8)
      try XCUIScreen.main.screenshot().pngRepresentation.write(to:out.appendingPathComponent(name+".png"))
      if target === app {
        let done = NSPredicate { _,_ in FileManager.default.fileExists(atPath:out.appendingPathComponent(name+".done").path) }
        XCTAssertEqual(XCTWaiter.wait(for:[XCTNSPredicateExpectation(predicate:done,object:nil)],timeout:70),.completed)
      }
    }
    device.orientation = .portrait
    stock.activate()
    XCTAssertTrue(stock.cells.firstMatch.waitForExistence(timeout:30))
    try capture("stock",stock,wide:false)
    app.terminate()
    device.orientation = .landscapeLeft
    app.launch()
    func tap(_ key:String) {
      let e=app.descendants(matching:.any).matching(identifier:key).firstMatch
      XCTAssertTrue(e.wait(for: \.isHittable,toEqual:true,timeout:20))
      e.tap()
    }
    tap("wwn.machines.row.test")
    tap("wwn.machines.row.north")
    try capture("machines",app,wide:true)
    tap("tab-settings")
    tap("settings-section-display")
    try capture("settings",app,wide:true)
    tap("tab-machines")
    device.orientation = .portrait
    tap("BackButton")
    try capture("portrait",app,wide:false)
  }
}
#endif
