
final class StopProbe: XCTestCase {
 @MainActor func testStop() throws {
   continueAfterFailure = false
   let app=XCUIApplication(bundleIdentifier:"com.aspauldingcode.wawona.exact")
   app.activate()
   let library=app.buttons["client-tab-library"].firstMatch
   print(app.debugDescription)
   if library.waitForExistence(timeout:6) { library.tap() }
   else if app.buttons["session-close-active"].firstMatch.exists {
     app.buttons["session-close-active"].firstMatch.tap()
     return
   }
   let stop=app.buttons["inspector-stop"].firstMatch
   if !stop.waitForExistence(timeout:4) { app.buttons["wwn.machines.row.north"].firstMatch.tap() }
   XCTAssertTrue(stop.waitForExistence(timeout:10))
   stop.tap()
   XCTAssertTrue(app.buttons["inspector-start"].firstMatch.waitForExistence(timeout:10))
 }
}
