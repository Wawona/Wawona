import CoreGraphics
import UIKit
import XCTest

final class WawonaProductUITests: XCTestCase {
    private let bundleId = "com.aspauldingcode.wawona.exact"
    private var outDir = ""
    private var syncDir = ""

    private func waitForMarker(_ name: String, timeout: TimeInterval = 15) -> Bool {
        let path = "\(syncDir)/\(name)"
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            if FileManager.default.fileExists(atPath: path) { return true }
            usleep(100_000)
        }
        return false
    }

    private func writeMarker(_ name: String, text: String = "ok") throws {
        try text.write(toFile: "\(syncDir)/\(name)", atomically: true, encoding: .utf8)
    }

    private func captureAndSampleCenterRGB(_ name: String) throws -> (r: Int, g: Int, b: Int) {
        let shot = XCUIScreen.main.screenshot()
        let url = URL(fileURLWithPath: "\(outDir)/\(name)")
        try shot.pngRepresentation.write(to: url)
        guard let cg = shot.image.cgImage else {
            XCTFail("Missing CGImage for \(name)")
            return (0, 0, 0)
        }
        let cx = cg.width / 2
        let cy = cg.height / 2
        var px: [UInt8] = [0, 0, 0, 0]
        let cs = CGColorSpaceCreateDeviceRGB()
        guard let ctx = CGContext(
            data: &px, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
            space: cs, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else { return (0, 0, 0) }
        ctx.draw(cg, in: CGRect(x: -cx, y: -(cg.height - 1 - cy), width: cg.width, height: cg.height))
        let rgb = (Int(px[0]), Int(px[1]), Int(px[2]))
        print("WWN_PIXEL \(name) center=(\(cx),\(cy)) rgb=\(rgb)")
        return rgb
    }

    func testHandshakeFullProductLifecycle() throws {
        continueAfterFailure = false
        XCUIDevice.shared.orientation = .portrait
        let env = ProcessInfo.processInfo.environment
        outDir = try XCTUnwrap(env["WWN_SHOT_DIR"], "proof runner must supply output directory")
        syncDir = try XCTUnwrap(env["WWN_SYNC_DIR"], "proof runner must supply sync directory")
        let prefix = try XCTUnwrap(env["WWN_SHOT_PREFIX"], "proof runner must supply prefix")
        XCTAssertTrue(FileManager.default.fileExists(atPath: outDir))
        XCTAssertTrue(FileManager.default.fileExists(atPath: syncDir))
        let app = XCUIApplication(bundleIdentifier: bundleId)
        app.launch()

        // iPhone compact lands on list; tap Apple Container if Start Bridge isn't visible yet
        var startBtn = app.buttons["inspector-start"].firstMatch
        if !startBtn.waitForExistence(timeout: 6) {
            let row = app.staticTexts["Apple Container"].firstMatch
            if row.waitForExistence(timeout: 8) { row.tap() }
            startBtn = app.buttons["inspector-start"].firstMatch
        }
        XCTAssertTrue(startBtn.waitForExistence(timeout: 12), "Expected inspector-start on \(prefix)")
        _ = try captureAndSampleCenterRGB("\(prefix)_1_machines.png")

        // Cycle 1: Start Bridge
        startBtn.tap()
        let surface = app.otherElements["wwn.compositor.surface"].firstMatch
        XCTAssertTrue(surface.waitForExistence(timeout: 10), "Expected wwn.compositor.surface on \(prefix)")

        // Wait for RED frame handshake
        XCTAssertTrue(waitForMarker("red_ready", timeout: 15), "Timed out waiting for red_ready")
        usleep(300_000)
        let red = try captureAndSampleCenterRGB("\(prefix)_2_red.png")
        XCTAssertTrue(red.r == 235 && red.g == 52 && red.b == 52, "Expected RED pixels, got \(red)")
        try writeMarker("red_captured")

        XCTAssertTrue(waitForMarker("touch_ready"), "client did not acknowledge red capture")

        // Real native touch drag (down -> motion -> up) inside active surface
        let p0 = surface.coordinate(withNormalizedOffset: CGVector(dx: 0.45, dy: 0.45))
        let p1 = surface.coordinate(withNormalizedOffset: CGVector(dx: 0.55, dy: 0.55))
        p0.press(forDuration: 0.08, thenDragTo: p1)

        // Outer letterbox corner tap (should be rejected)
        surface.coordinate(withNormalizedOffset: CGVector(dx: 0.02, dy: 0.02)).tap()

        // Wait for GREEN causal frame after touch
        XCTAssertTrue(waitForMarker("green_ready", timeout: 15), "Timed out waiting for green_ready")
        usleep(300_000)
        let green = try captureAndSampleCenterRGB("\(prefix)_3_green_touch.png")
        XCTAssertTrue(green.r == 40 && green.g == 200 && green.b == 90, "Expected GREEN pixels, got \(green)")
        try writeMarker("green_captured")

        // Synchronize the baseline before requesting actual device rotation.
        try writeMarker("rotate_request")
        XCTAssertTrue(waitForMarker("rotate_ready"), "client did not acknowledge rotation baseline")
        // Real host rotation -> nonzero xdg_toplevel.configure -> BLUE
        XCUIDevice.shared.orientation = .landscapeLeft
        usleep(600_000)
        try writeMarker("rotated")
        XCTAssertTrue(waitForMarker("blue_ready", timeout: 15), "Timed out waiting for blue_ready")
        usleep(300_000)
        let blue = try captureAndSampleCenterRGB("\(prefix)_4_blue_rotated.png")
        XCTAssertTrue(blue.r == 45 && blue.g == 110 && blue.b == 245, "Expected BLUE pixels, got \(blue)")
        try writeMarker("blue_captured")

        // Restore portrait & Stop through product UI
        XCUIDevice.shared.orientation = .portrait
        usleep(400_000)
        let libBtn = app.buttons["client-tab-library"].firstMatch
        if libBtn.waitForExistence(timeout: 5) {
            libBtn.tap()
        } else {
            let backBtn = app.navigationBars.buttons.firstMatch
            if backBtn.exists { backBtn.tap() }
        }
        var stopBtn = app.buttons["inspector-stop"].firstMatch
        if !stopBtn.waitForExistence(timeout: 4) {
            let row = app.staticTexts["Apple Container"].firstMatch
            if row.waitForExistence(timeout: 6) { row.tap() }
            stopBtn = app.buttons["inspector-stop"].firstMatch
        }
        XCTAssertTrue(stopBtn.waitForExistence(timeout: 8), "Expected inspector-stop on \(prefix)")
        stopBtn.tap()
        try writeMarker("stopped_1")
        usleep(400_000)
        _ = try captureAndSampleCenterRGB("\(prefix)_5_stopped.png")

        // Cycle 2: Repeat Start Bridge and prove restarted session connects & renders PURPLE
        XCTAssertTrue(startBtn.waitForExistence(timeout: 8), "Expected inspector-start for restart on \(prefix)")
        startBtn.tap()
        XCTAssertTrue(surface.waitForExistence(timeout: 10), "Expected wwn.compositor.surface on restart")
        try writeMarker("restarted")
        XCTAssertTrue(waitForMarker("purple_ready", timeout: 15), "Timed out waiting for purple_ready on restart")
        usleep(300_000)
        let purple = try captureAndSampleCenterRGB("\(prefix)_6_purple_restart.png")
        XCTAssertTrue(purple.r == 165 && purple.g == 75 && purple.b == 225, "Expected PURPLE pixels on restart, got \(purple)")
        try writeMarker("purple_captured")
    }
}
